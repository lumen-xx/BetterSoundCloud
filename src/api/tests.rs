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
    assert!(
        client
            .more::<model::Track>(&format!("{base}/tracks"))
            .await
            .is_err()
    );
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
    let stream = sc_audio::Stream::default();
    let audio = client.audio("soundcloud:tracks:1", &stream).await.unwrap();
    assert_eq!(&audio[..], M4A);
    assert_eq!(stream.progress(), 1.0);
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

// The way without an API key

use super::relay::Relay;

fn relay(base: &str, session: Option<&str>) -> (Relay, Arc<StdMutex<Option<String>>>) {
    let saved = Arc::new(StdMutex::new(session.map(str::to_owned)));
    let store = saved.clone();
    let relay = Relay::with_host(
        base,
        Duration::from_millis(5),
        session.map(str::to_owned),
        move |session| *store.lock().unwrap() = session.map(str::to_owned),
    );
    (relay, saved)
}

#[tokio::test]
async fn relay_sign_in_opens_soundcloud_and_keeps_the_session() {
    let polls = std::sync::atomic::AtomicU32::new(0);
    let (base, log) = serve(move |request, _| match request.line.as_str() {
        "GET /auth/login" => json(json!({
            "url": "https://secure.soundcloud.com/authorize?a=1", "loginRequestId": "req 1"
        })),
        line if line.starts_with("GET /auth/login/status?id=req") => {
            match polls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) {
                0 => json(json!({"status": "pending", "step": null})),
                1 => (503, Vec::new()),
                _ => json(json!({"status": "completed", "sessionId": "s1"})),
            }
        }
        "GET /me" => json(json!({"id": 1, "urn": "soundcloud:users:1", "username": "me"})),
        line => panic!("unexpected {line}"),
    })
    .await;
    let (relay, saved) = relay(&base, None);
    let opened = StdMutex::new(Vec::new());
    let user = relay
        .sign_in_with(|link| {
            opened.lock().unwrap().push(link.to_owned());
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(user.username, "me");
    assert_eq!(saved.lock().unwrap().as_deref(), Some("s1"));
    assert_eq!(opened.lock().unwrap().len(), 1);
    assert_eq!(count(&log, "GET /me"), 1);
}

#[tokio::test]
async fn relay_refuses_a_foreign_sign_in_page() {
    let (base, _) =
        serve(|_, _| json(json!({"url": "https://phishing.test/", "loginRequestId": "x"}))).await;
    let (relay, _) = relay(&base, None);
    let result = relay.sign_in_with(|_| panic!("must not open")).await;
    assert!(matches!(result, Err(Error::SignIn(_))));
}

#[tokio::test]
async fn relay_renews_once_and_signs_out_when_that_fails() {
    let (base, log) = serve(|request, _| match request.line.as_str() {
        "POST /auth/soundcloud/refresh" => (200, b"{}".to_vec()),
        _ => (401, b"{}".to_vec()),
    })
    .await;
    let (relay, saved) = relay(&base, Some("s"));
    assert_eq!(relay.me().await, Err(Error::SignedOut));
    assert_eq!(count(&log, "POST /auth/soundcloud/refresh"), 1);
    assert_eq!(*saved.lock().unwrap(), None);
}

#[tokio::test]
async fn relay_lists_wait_for_the_first_copy_and_go_on_page_by_page() {
    let asked = std::sync::atomic::AtomicU32::new(0);
    let (base, _) = serve(move |request, _| {
        let track =
            |n: u32| json!({"id": n, "urn": format!("soundcloud:tracks:{n}"), "title": "t"});
        if request.line.contains("page=1") {
            return json(json!({"collection": [track(2)], "has_more": false}));
        }
        match asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst) {
            0 => json(json!({"collection": [], "sync": {"status": "unhydrated"}})),
            _ => json(json!({"collection": [track(1)], "has_more": true})),
        }
    })
    .await;
    let (relay, _) = relay(&base, Some("s"));
    let first = relay.search("a b&c").await.unwrap();
    assert_eq!(first.collection[0].urn, "soundcloud:tracks:1");
    let second = relay
        .more::<model::Track>(&first.next_href.unwrap())
        .await
        .unwrap();
    assert_eq!(second.collection[0].urn, "soundcloud:tracks:2");
    assert!(second.next_href.is_none());
}

#[tokio::test]
async fn relay_audio_arrives_whole_and_reports_refusals() {
    let (base, _) = serve(|request, own| match request.line.as_str() {
        "GET /tracks/soundcloud%3Atracks%3A7/stream?quality=sq" => {
            // The test server can't send headers, so the audio is answered directly.
            assert!(own.starts_with("http"));
            (200, vec![7; 5000])
        }
        _ => (403, Vec::new()),
    })
    .await;
    let (relay, _) = relay(&base, Some("s"));
    let audio = relay
        .audio("soundcloud:tracks:7", &Default::default())
        .await
        .unwrap();
    assert_eq!(audio.len(), 5000);
    let refused = relay
        .audio("soundcloud:tracks:8", &Default::default())
        .await;
    assert_eq!(refused, Err(Error::Status(403)));
}

#[tokio::test]
async fn relay_prefers_songs_that_are_kept_ready() {
    let (base, log) = serve(|request, _| match request.line.as_str() {
        "GET /store/soundcloud_tracks_7.m4a" => (200, vec![9; 4000]),
        _ => (500, Vec::new()),
    })
    .await;
    let (relay, _) = relay(&base, Some("s"));
    let stream = sc_audio::Stream::default();
    let audio = relay.audio("soundcloud:tracks:7", &stream).await.unwrap();
    assert_eq!(audio.len(), 4000);
    assert_eq!(stream.progress(), 1.0);
    assert_eq!(log.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn relay_tells_what_has_not_reached_soundcloud() {
    let (base, _) = serve(|request, _| match request.line.as_str() {
        "GET /me/sync" => json(json!({
            "pendingCount": 2, "failedCount": 3, "deadCount": 1,
            "retryInSec": null, "needsRelogin": true, "actions": []
        })),
        "POST /me/sync/retry" => json(json!({})),
        _ => (404, Vec::new()),
    })
    .await;
    let (relay, _) = relay(&base, Some("s"));
    let sync = relay.sync().await.unwrap();
    assert!(sync.needs_relogin);
    assert_eq!((sync.waiting(), sync.stuck()), (5, 3));
    relay.sync_again().await.unwrap();
}

#[test]
fn albums_are_told_from_playlists() {
    let playlist = |value| serde_json::from_value::<model::Playlist>(value).unwrap();
    assert!(playlist(json!({"set_type": "ALBUM"})).is_album());
    assert!(playlist(json!({"playlist_type": "ep", "set_type": null})).is_album());
    assert!(!playlist(json!({"playlist_type": "", "title": "album"})).is_album());
}

#[tokio::test]
async fn relay_song_pages_have_numbers_and_comments() {
    let (base, _) = serve(|request, _| match request.line.as_str() {
        "GET /tracks/soundcloud%3Atracks%3A7" => json(json!({
            "urn": "soundcloud:tracks:7", "title": "Moss", "description": null,
            "created_at": "2026/05/14 18:30:00 +0000", "likes_count": 12, "comment_count": 2
        })),
        line if line.starts_with("GET /tracks/soundcloud%3Atracks%3A7/comments?") => json(json!({
            "collection": [
                {"urn": "soundcloud:comments:1", "body": "one", "timestamp": 1500, "user": null},
                {"urn": "soundcloud:comments:2", "body": "two", "timestamp": "74000",
                 "user": {"urn": "soundcloud:users:1", "username": "Mira"}},
                {"urn": "soundcloud:comments:3", "body": "three", "timestamp": null}
            ],
            "has_more": true
        })),
        _ => (404, Vec::new()),
    })
    .await;
    let (relay, _) = relay(&base, Some("s"));
    let (track, details) = relay.song("soundcloud:tracks:7").await.unwrap();
    assert_eq!(track.title, "Moss");
    assert_eq!((details.likes(), details.reposts_count), (Some(12), None));
    let page = relay.comments("soundcloud:tracks:7").await.unwrap();
    let moments: Vec<_> = page.collection.iter().map(|one| one.timestamp).collect();
    assert_eq!(moments, [Some(1500), Some(74000), None]);
    assert_eq!(page.collection[1].user.username, "Mira");
    assert!(page.next_href.is_some());
}
