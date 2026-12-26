//! The client against a small local stand-in for SoundCloud.

use std::sync::{Arc, Mutex as StdMutex};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::auth::{Credentials, Tokens, now};
use super::model::Playlist;
use super::*;

#[derive(Clone, Debug)]
struct Request {
    line: String,
    authorization: Option<String>,
    body: String,
}

type Log = Arc<StdMutex<Vec<Request>>>;
type Answer = (u16, Vec<u8>);

async fn serve(answer: impl Fn(&Request, &str) -> Answer + Send + Sync + 'static) -> (String, Log) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (log, answer, own) = (Log::default(), Arc::new(answer), base.clone());
    let seen = log.clone();
    tokio::spawn(async move {
        loop {
            let (mut stream, _) = listener.accept().await.unwrap();
            let (answer, log, own) = (answer.clone(), seen.clone(), own.clone());
            tokio::spawn(async move {
                let mut data = Vec::new();
                let mut buffer = [0u8; 4096];
                let request = loop {
                    let read = stream.read(&mut buffer).await.unwrap_or(0);
                    if read == 0 {
                        return;
                    }
                    data.extend_from_slice(&buffer[..read]);
                    let text = String::from_utf8_lossy(&data).into_owned();
                    let Some((head, body)) = text.split_once("\r\n\r\n") else {
                        continue;
                    };
                    let header = |name: &str| {
                        head.lines()
                            .find_map(|line| {
                                line.split_once(": ")
                                    .filter(|(key, _)| key.eq_ignore_ascii_case(name))
                            })
                            .map(|(_, value)| value.to_owned())
                    };
                    let length: usize =
                        header("content-length").map_or(0, |value| value.parse().unwrap());
                    if body.len() >= length {
                        break Request {
                            line: head
                                .lines()
                                .next()
                                .unwrap()
                                .trim_end_matches(" HTTP/1.1")
                                .into(),
                            authorization: header("authorization"),
                            body: body.into(),
                        };
                    }
                };
                log.lock().unwrap().push(request.clone());
                let (status, body) = answer(&request, &own);
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(head.as_bytes()).await.ok();
                stream.write_all(&body).await.ok();
            });
        }
    });
    (base, log)
}

fn json(value: Value) -> Answer {
    (200, value.to_string().into_bytes())
}

fn client(base: &str, expires_at: u64) -> (Client, Arc<StdMutex<Option<Tokens>>>) {
    let saved = Arc::new(StdMutex::new(None));
    let store = saved.clone();
    let credentials = Credentials {
        client_id: "id".into(),
        client_secret: "secret".into(),
    };
    let tokens = Tokens {
        access: "old".into(),
        refresh: Some("r1".into()),
        expires_at,
    };
    let client = Client::with_hosts(base, base, credentials, Some(tokens), move |tokens| {
        *store.lock().unwrap() = tokens.cloned();
    });
    (client, saved)
}

fn count(log: &Log, start: &str) -> usize {
    log.lock()
        .unwrap()
        .iter()
        .filter(|request| request.line.starts_with(start))
        .count()
}

fn account(request: &Request, _: &str) -> Answer {
    if request.line.starts_with("POST /oauth/token") {
        return json(json!({"access_token": "new", "refresh_token": "r2", "expires_in": 3600}));
    }
    match request.authorization.as_deref() {
        Some("OAuth new") => json(json!({"urn": "soundcloud:users:1", "username": "me"})),
        _ => (401, b"{}".to_vec()),
    }
}

#[tokio::test]
async fn parallel_requests_share_one_refresh() {
    let (base, log) = serve(account).await;
    let (client, saved) = client(&base, 0);
    let (a, b, c) = tokio::join!(client.me(), client.me(), client.me());
    assert!(a.is_ok() && b.is_ok() && c.is_ok());
    assert_eq!(count(&log, "POST /oauth/token"), 1);
    assert_eq!(
        saved.lock().unwrap().as_ref().unwrap().refresh.as_deref(),
        Some("r2")
    );
}

#[tokio::test]
async fn a_revoked_token_is_renewed_once_and_retried() {
    let (base, log) = serve(account).await;
    let (client, _) = client(&base, now() + 3000);
    assert_eq!(client.me().await.unwrap().username, "me");
    assert_eq!(count(&log, "GET /me"), 2);
    assert_eq!(count(&log, "POST /oauth/token"), 1);
}

#[tokio::test]
async fn a_rejected_refresh_signs_out() {
    let (base, _) = serve(|_, _| (400, b"{}".to_vec())).await;
    let (client, saved) = client(&base, 0);
    saved.lock().unwrap().replace(Tokens {
        access: String::new(),
        refresh: None,
        expires_at: 0,
    });
    assert_eq!(client.me().await, Err(Error::SignedOut));
    assert_eq!(*saved.lock().unwrap(), None);
}

#[tokio::test]
async fn the_token_never_follows_a_link_to_another_host() {
    let (base, log) = serve(|_, _| json(json!({"collection": []}))).await;
    let (client, _) = client("http://api.invalid", now() + 3000);
    assert!(client.more(&format!("{base}/tracks")).await.is_err());
    assert!(log.lock().unwrap().is_empty());
}

#[tokio::test]
async fn adding_to_a_playlist_keeps_every_track_on_every_page() {
    let (base, log) = serve(|request, base| match request.line.as_str() {
        "GET /playlists/p?show_tracks=false" => json(json!({"urn": "p", "track_count": 3})),
        line if line.contains("cursor=2") => json(json!({"collection": [{"urn": "c", "access": "blocked"}]})),
        line if line.starts_with("GET /playlists/p/tracks") => {
            assert!(line.contains("blocked"));
            json(json!({"collection": [{"urn": "a"}, {"urn": "b"}], "next_href": format!("{base}/playlists/p/tracks?cursor=2")}))
        }
        _ => json(json!({})),
    })
    .await;
    let (client, _) = client(&base, now() + 3000);
    let playlist = Playlist {
        urn: "p".into(),
        ..Playlist::default()
    };
    client.edit_playlist(&playlist, "d", true).await.unwrap();
    client.edit_playlist(&playlist, "b", false).await.unwrap();
    let log = log.lock().unwrap();
    let writes: Vec<&str> = log
        .iter()
        .filter(|r| r.line.starts_with("PUT"))
        .map(|r| r.body.as_str())
        .collect();
    assert_eq!(
        writes[0],
        r#"{"playlist":{"tracks":[{"urn":"a"},{"urn":"b"},{"urn":"c"},{"urn":"d"}]}}"#
    );
    assert_eq!(
        writes[1],
        r#"{"playlist":{"tracks":[{"urn":"a"},{"urn":"c"}]}}"#
    );
}

#[tokio::test]
async fn an_incomplete_playlist_is_never_written_back() {
    let (base, log) = serve(|request, _| match request.line.contains("/tracks") {
        true => json(json!({"collection": [{"urn": "a"}]})),
        false => json(json!({"urn": "p", "track_count": 5})),
    })
    .await;
    let (client, _) = client(&base, now() + 3000);
    let playlist = Playlist {
        urn: "p".into(),
        ..Playlist::default()
    };
    assert!(client.edit_playlist(&playlist, "d", true).await.is_err());
    assert_eq!(count(&log, "PUT"), 0);
}

#[tokio::test]
async fn an_hls_track_is_fetched_in_order_retried_and_decodes() {
    const M4A: &[u8] = include_bytes!("../../crates/sc-audio/src/decode/fixtures/fragmented.m4a");
    let failures = Arc::new(StdMutex::new(1));
    let (cdn, cdn_log) = serve(move |request, _| {
        let third = M4A.len() / 3;
        match request.line.as_str() {
            "GET /a/list.m3u8" => (
                200,
                b"#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:1,\n1.m4s\n#EXTINF:1,\n2.m4s\n#EXT-X-ENDLIST".to_vec(),
            ),
            "GET /a/init.mp4" => (200, M4A[..third].to_vec()),
            "GET /a/1.m4s" => {
                let mut left = failures.lock().unwrap();
                if *left > 0 {
                    *left -= 1;
                    return (503, Vec::new());
                }
                (200, M4A[third..2 * third].to_vec())
            }
            "GET /a/2.m4s" => (200, M4A[2 * third..].to_vec()),
            _ => (404, Vec::new()),
        }
    })
    .await;
    let manifest = format!("{cdn}/a/list.m3u8");
    let (base, _) = serve(move |_, _| json(json!({"hls_aac_160_url": manifest}))).await;
    let (client, _) = client(&base, now() + 3000);
    let progress = StdMutex::new(0.0);
    let audio = client
        .audio("soundcloud:tracks:1", |value| {
            *progress.lock().unwrap() = value
        })
        .await
        .unwrap();
    assert_eq!(&audio[..], M4A);
    assert_eq!(*progress.lock().unwrap(), 1.0);
    assert!(
        cdn_log
            .lock()
            .unwrap()
            .iter()
            .all(|request| request.authorization.is_none())
    );

    let engine = sc_audio::Engine::start(sc_audio::EngineConfig {
        cache_dir: None,
        silent: true,
    });
    let loaded = engine
        .load(sc_audio::Input::Bytes(audio), Default::default())
        .await
        .unwrap();
    assert!((loaded.duration.unwrap() - 3.0).abs() < 0.1);
}

#[tokio::test]
async fn limits_and_refusals_are_told_apart() {
    let (base, _) = serve(|request, _| match request.line.contains("likes") {
        true => (429, b"{}".to_vec()),
        false => (403, b"{}".to_vec()),
    })
    .await;
    let (client, _) = client(&base, now() + 3000);
    assert_eq!(
        client.set_liked("t", true).await,
        Err(Error::RateLimited(None))
    );
    assert_eq!(client.recent().await, Err(Error::Status(403)));
}
