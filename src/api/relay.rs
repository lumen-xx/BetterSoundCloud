//! Sign-in and music through the servers of SoundCloud Desktop
//! (<https://github.com/zxcloli666/SoundCloud-Desktop>), for people without their own API key.
//!
//! The user signs in on soundcloud.com itself; the server keeps the resulting access and hands
//! this app a session. The app introduces itself by its own name, and stops when refused.

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use reqwest::header::{LOCATION, RANGE};
use reqwest::{Method, Response, StatusCode, redirect};
use sc_audio::Stream;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::Mutex;
use url::Url;

use super::model::{Comment, Details, Page, Playlist, Track, User, Waiting};
use super::{Audio, Error, USER_AGENT, retry_after};

const API: &str = "https://api.scnative.space";
const ZONE: &str = "scnative.space";
const SESSION: &str = "x-session-id";
const PAGE: usize = 100;
const SIGN_IN_FOR: Duration = Duration::from_secs(15 * 60);
const MAX_BYTES: usize = 450 * 1024 * 1024;
const ATTEMPTS: u32 = 5;
/// The store answers at once or not at all.
const READY_WITHIN: Duration = Duration::from_secs(3);

type SaveSession = Arc<dyn Fn(Option<&str>) + Send + Sync>;

/// Where a song comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    /// The server's store of songs it has had before.
    Ready,
    /// Made for this request.
    Made,
}

struct Inner {
    http: reqwest::Client,
    api: String,
    store: String,
    session: Mutex<Option<String>>,
    save: SaveSession,
    /// How long to wait between questions to the server.
    pause: Duration,
}

#[derive(Clone)]
pub struct Relay {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Relay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Relay")
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Begun {
    url: String,
    login_request_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Polled {
    status: String,
    session_id: Option<String>,
    error: Option<String>,
    redirect_url: Option<String>,
}

fn segment(urn: &str) -> String {
    url::form_urlencoded::byte_serialize(urn.as_bytes()).collect()
}

/// The sign-in page comes from the server, so only SoundCloud's own may be opened.
fn is_soundcloud(link: &str) -> bool {
    Url::parse(link).is_ok_and(|url| {
        url.scheme() == "https"
            && url
                .host_str()
                .is_some_and(|host| host == "soundcloud.com" || host.ends_with(".soundcloud.com"))
    })
}

/// Reads the entries of any list the server sends and skips those it can't make sense of.
fn entries<T: DeserializeOwned>(value: &mut Value) -> Vec<T> {
    let list = match value {
        Value::Array(list) => std::mem::take(list),
        Value::Object(map) => ["collection", "items"]
            .iter()
            .find_map(|key| match map.get_mut(*key) {
                Some(Value::Array(list)) => Some(std::mem::take(list)),
                _ => None,
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    list.into_iter()
        .filter_map(|mut entry| {
            let entry = match entry.get_mut("track") {
                Some(track @ Value::Object(_)) => track.take(),
                _ => entry,
            };
            entry.get("urn")?.as_str().filter(|urn| !urn.is_empty())?;
            serde_json::from_value(entry).ok()
        })
        .collect()
}

/// Right after the first sign-in the server is still copying the library from SoundCloud.
fn still_copying(value: &Value) -> bool {
    let sync = &value["sync"];
    let done = |name: &str| !sync[name].is_null();
    match sync["status"].as_str() {
        _ if done("error_code") || done("errorCode") => false,
        Some("unhydrated" | "legacy_review" | "retry_wait") => true,
        Some("refreshing") => !done("last_completed_at") && !done("lastCompletedAt"),
        _ => false,
    }
}

impl Relay {
    pub fn new(
        session: Option<String>,
        save: impl Fn(Option<&str>) + Send + Sync + 'static,
    ) -> Self {
        Self::with_host(API, Duration::from_millis(1500), session, save)
    }

    pub(super) fn with_host(
        api: &str,
        pause: Duration,
        session: Option<String>,
        save: impl Fn(Option<&str>) + Send + Sync + 'static,
    ) -> Self {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(30))
            // Followed by hand, so the session never travels to another host.
            .redirect(redirect::Policy::none())
            .build()
            .expect("the TLS setup is fixed at build time");
        Self {
            inner: Arc::new(Inner {
                http,
                api: api.into(),
                store: match api {
                    API => format!("https://storage.{ZONE}"),
                    other => format!("{other}/store"),
                },
                session: Mutex::new(session),
                save: Arc::new(save),
                pause,
            }),
        }
    }

    // Account

    /// Opens SoundCloud's sign-in page and waits until the user is done there.
    pub async fn sign_in(&self) -> Result<User, Error> {
        self.sign_in_with(|link| {
            open::that_detached(link)
                .map_err(|_| Error::SignIn("Couldn't open your browser".into()))
        })
        .await
    }

    pub(super) async fn sign_in_with(
        &self,
        browse: impl Fn(&str) -> Result<(), Error>,
    ) -> Result<User, Error> {
        let show = |link: &str| match is_soundcloud(link) {
            true => browse(link),
            false => Err(Error::SignIn(
                "The server sent a sign-in page that isn't SoundCloud's, so it was not opened"
                    .into(),
            )),
        };
        let begun: Begun = self.plain("/auth/login", &[]).await?;
        show(&begun.url)?;
        let started = std::time::Instant::now();
        let mut shown = begun.url;
        while started.elapsed() < SIGN_IN_FOR {
            tokio::time::sleep(self.inner.pause).await;
            let polled: Polled = match self
                .plain("/auth/login/status", &[("id", &begun.login_request_id)])
                .await
            {
                Ok(polled) => polled,
                Err(Error::Network(_) | Error::Status(500..)) => continue,
                Err(Error::RateLimited(wait)) => {
                    tokio::time::sleep(Duration::from_secs(wait.unwrap_or(5).min(60))).await;
                    continue;
                }
                Err(error) => return Err(error),
            };
            match (polled.status.as_str(), polled.session_id) {
                ("completed", Some(session)) => {
                    (self.inner.save)(Some(&session));
                    *self.inner.session.lock().await = Some(session);
                    return self.me().await;
                }
                ("pending", _) => {
                    if let Some(next) = polled.redirect_url.filter(|next| *next != shown) {
                        show(&next)?;
                        shown = next;
                    }
                }
                ("expired", _) => break,
                _ => {
                    return Err(Error::SignIn(match polled.error {
                        Some(reason) if !reason.is_empty() => format!("Sign-in failed: {reason}"),
                        _ => "SoundCloud didn't complete the sign-in. Please try again".into(),
                    }));
                }
            }
        }
        Err(Error::SignIn(
            "The sign-in took too long. Please try again".into(),
        ))
    }

    /// Ends the session on the server and forgets it here.
    pub async fn disconnect(&self) {
        self.send(Method::POST, "/auth/logout", &[], None)
            .await
            .ok();
        *self.inner.session.lock().await = None;
        (self.inner.save)(None);
    }

    /// A request before there is a session.
    async fn plain<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T, Error> {
        let request = self
            .inner
            .http
            .get(format!("{}{path}", self.inner.api))
            .query(query);
        let response = request.timeout(Duration::from_secs(20)).send().await?;
        match response.status().as_u16() {
            200..=299 => Ok(response.json().await?),
            429 => Err(Error::RateLimited(retry_after(&response))),
            code => Err(Error::Status(code)),
        }
    }

    // Requests

    async fn once(
        &self,
        method: &Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<Response, Error> {
        let session = self.inner.session.lock().await.clone();
        let mut request = self
            .inner
            .http
            .request(method.clone(), format!("{}{path}", self.inner.api))
            .query(query)
            .timeout(Duration::from_secs(45))
            .header(SESSION, session.ok_or(Error::SignedOut)?);
        if let Some(body) = body {
            request = request.json(body);
        }
        Ok(request.send().await?)
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<Response, Error> {
        let mut renewed = false;
        let mut attempt = 0;
        loop {
            // Only reads are repeated: a write may have gone through before the connection broke.
            let retry = method == Method::GET && attempt < 2;
            let response = match self.once(&method, path, query, body).await {
                Err(Error::Network(_)) if retry => {
                    attempt += 1;
                    tokio::time::sleep(Duration::from_millis(400 * attempt)).await;
                    continue;
                }
                response => response?,
            };
            match response.status().as_u16() {
                200..=399 => return Ok(response),
                401 if !renewed && path != "/auth/logout" => {
                    renewed = true;
                    let path = "/auth/soundcloud/refresh";
                    let answer = self.once(&Method::POST, path, &[], None).await?;
                    if matches!(answer.status().as_u16(), 400..=499) {
                        return self.forget().await;
                    }
                }
                401 => return self.forget().await,
                429 => return Err(Error::RateLimited(retry_after(&response))),
                500.. if retry => {
                    attempt += 1;
                    tokio::time::sleep(Duration::from_millis(400 * attempt)).await;
                }
                code => return Err(Error::Status(code)),
            }
        }
    }

    async fn forget<T>(&self) -> Result<T, Error> {
        *self.inner.session.lock().await = None;
        (self.inner.save)(None);
        Err(Error::SignedOut)
    }

    async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T, Error> {
        let response = self.send(Method::GET, path, query, None).await?;
        Ok(response.json().await?)
    }

    /// One page of a list. The next page is described by its path, for [`Self::more`].
    async fn page<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
        number: usize,
        limit: usize,
    ) -> Result<Page<T>, Error> {
        let (size, at) = (limit.to_string(), number.to_string());
        let mut asked = query.to_vec();
        asked.extend([("limit", size.as_str()), ("page", at.as_str())]);
        let mut value: Value = self.get(path, &asked).await?;
        for _ in 0..12 {
            if number > 0 || !still_copying(&value) {
                break;
            }
            tokio::time::sleep(self.inner.pause * 2).await;
            value = self.get(path, &asked).await?;
        }
        let sync = &value["sync"];
        if number == 0 && sync.is_object() {
            // Tells why a list differs from soundcloud.com.
            tracing::info!(
                "{path}: {} (last complete {}, waiting changes {}, error {})",
                sync["status"],
                sync["last_completed_at"],
                sync["pending_operations"],
                sync["error_code"]
            );
        }
        let refreshing = sync["status"] == "refreshing";
        let next = value["has_more"].as_bool().unwrap_or(false).then(|| {
            let query = url::form_urlencoded::Serializer::new(String::new())
                .extend_pairs(query)
                .finish();
            format!("{path}?{query}#{}", number + 1)
        });
        Ok(Page {
            collection: entries(&mut value),
            next_href: next,
            refreshing,
        })
    }

    async fn all<T: DeserializeOwned>(&self, path: &str, limit: usize) -> Result<Vec<T>, Error> {
        let mut all = Vec::new();
        for number in 0..100 {
            let mut page = self.page(path, &[], number, limit).await?;
            all.append(&mut page.collection);
            if page.next_href.is_none() {
                break;
            }
        }
        Ok(all)
    }

    // Reading

    pub async fn me(&self) -> Result<User, Error> {
        self.get("/me", &[]).await
    }

    pub async fn likes(&self) -> Result<Page<Track>, Error> {
        self.page("/me/likes/tracks", &[], 0, PAGE).await
    }

    pub async fn more<T: DeserializeOwned>(&self, next: &str) -> Result<Page<T>, Error> {
        let unexpected = || Error::Unexpected("a page link".into());
        let (link, number) = next.rsplit_once('#').ok_or_else(unexpected)?;
        let (path, query) = link.split_once('?').ok_or_else(unexpected)?;
        let number = number.parse().map_err(|_| unexpected())?;
        let query: Vec<_> = url::form_urlencoded::parse(query.as_bytes()).collect();
        let query: Vec<_> = query.iter().map(|(k, v)| (&**k, &**v)).collect();
        self.page(path, &query, number, PAGE).await
    }

    pub async fn search(&self, query: &str) -> Result<Page<Track>, Error> {
        self.page("/tracks", &[("q", query)], 0, PAGE).await
    }

    pub async fn search_playlists(&self, query: &str) -> Result<Vec<Playlist>, Error> {
        let mut all = Vec::new();
        // Albums are rare among them, so it takes a few pages to find some.
        for number in 0..3 {
            let page = self.page("/playlists", &[("q", query)], number, 50).await;
            let mut page = match page {
                Err(_) if number > 0 => break,
                page => page?,
            };
            all.append(&mut page.collection);
            if page.next_href.is_none() {
                break;
            }
        }
        Ok(all)
    }

    pub async fn genre(&self, genre: &str) -> Result<Vec<Track>, Error> {
        Ok(self
            .page("/tracks", &[("q", genre)], 0, 20)
            .await?
            .collection)
    }

    pub async fn related(&self, urn: &str) -> Result<Vec<Track>, Error> {
        let path = format!("/tracks/{}/related", segment(urn));
        let mut value: Value = self.get(&path, &[("limit", "20")]).await?;
        Ok(entries(&mut value))
    }

    pub async fn song(&self, urn: &str) -> Result<(Track, Details), Error> {
        let value: Value = self.get(&format!("/tracks/{}", segment(urn)), &[]).await?;
        super::song(value)
    }

    pub async fn comments(&self, urn: &str) -> Result<Page<Comment>, Error> {
        let path = format!("/tracks/{}/comments", segment(urn));
        self.page(&path, &[], 0, PAGE).await
    }

    /// New tracks from the people the user follows.
    pub async fn feed(&self) -> Result<Vec<Track>, Error> {
        Ok(self
            .page("/me/followings/tracks", &[], 0, 20)
            .await?
            .collection)
    }

    pub async fn playlists(&self) -> Result<Vec<Playlist>, Error> {
        self.all("/me/playlists", 30).await
    }

    pub async fn playlist_tracks(&self, urn: &str) -> Result<Vec<Track>, Error> {
        self.all(&format!("/playlists/{}/tracks", segment(urn)), 200)
            .await
    }

    pub async fn my_tracks(&self) -> Result<Vec<Track>, Error> {
        let path = format!("/users/{}/tracks", segment(&self.me().await?.urn));
        Ok(self.page(&path, &[], 0, 30).await?.collection)
    }

    /// Turns a soundcloud.com track link into a track.
    pub async fn resolve(&self, link: &str) -> Result<Track, Error> {
        let found: Value = self.get("/resolve", &[("url", link)]).await?;
        match found["urn"].as_str() {
            Some(urn) if urn.contains(":tracks:") => {
                self.get(&format!("/tracks/{}", segment(urn)), &[]).await
            }
            _ => Err(Error::Status(404)),
        }
    }

    // Writing

    /// Which changes haven't reached SoundCloud yet.
    pub async fn sync(&self) -> Result<Waiting, Error> {
        match self.get("/me/sync", &[]).await {
            Err(Error::Status(404)) => Ok(Waiting::default()),
            sync => sync,
        }
    }

    /// Asks the server to send the waiting changes now.
    pub async fn sync_again(&self) -> Result<(), Error> {
        self.send(Method::POST, "/me/sync/retry", &[], Some(&json!({})))
            .await?;
        Ok(())
    }

    pub async fn set_liked(&self, urn: &str, liked: bool) -> Result<(), Error> {
        let method = if liked { Method::POST } else { Method::DELETE };
        let path = format!("/likes/tracks/{}", segment(urn));
        self.send(method, &path, &[], None).await?;
        Ok(())
    }

    pub async fn create_playlist(&self, title: &str) -> Result<Playlist, Error> {
        let before: Vec<Playlist> = self.playlists().await?;
        let body = json!({"playlist": {"title": title, "sharing": "private"}});
        let response = self
            .send(Method::POST, "/playlists", &[], Some(&body))
            .await?;
        if let Ok(playlist) = response.json::<Playlist>().await
            && !playlist.urn.is_empty()
        {
            return Ok(playlist);
        }
        // The server may only queue the request; the playlist then shows up a little later.
        for _ in 0..6 {
            tokio::time::sleep(self.inner.pause).await;
            let new = self.playlists().await?.into_iter().find(|playlist| {
                playlist.title == title && before.iter().all(|old| old.urn != playlist.urn)
            });
            if let Some(playlist) = new {
                return Ok(playlist);
            }
        }
        Err(Error::Other(
            "The playlist is being created and will show up soon".into(),
        ))
    }

    pub async fn rename_playlist(&self, urn: &str, title: &str) -> Result<(), Error> {
        let path = format!("/playlists/{}", segment(urn));
        // The server replaces both, so the description has to be sent along to survive.
        let current: Playlist = self.get(&path, &[]).await?;
        let description = current.description.unwrap_or_default();
        let body = json!({"playlist": {"title": title, "description": description}});
        self.send(Method::PUT, &path, &[], Some(&body)).await?;
        Ok(())
    }

    pub async fn edit_playlist(&self, urn: &str, track: &str, add: bool) -> Result<(), Error> {
        let path = format!("/playlists/{}/tracks", segment(urn));
        let body = json!({ if add { "add" } else { "remove" }: track });
        self.send(Method::POST, &path, &[], Some(&body)).await?;
        Ok(())
    }

    pub async fn edit_profile(&self, name: &str, handle: &str) -> Result<(), Error> {
        let body = json!({"username": name, "handle": handle});
        self.send(Method::PATCH, "/me/profile", &[], Some(&body))
            .await?;
        Ok(())
    }

    pub async fn set_picture(&self, picture: &[u8]) -> Result<(), Error> {
        use base64::Engine as _;
        let data = base64::engine::general_purpose::STANDARD.encode(picture);
        let body = json!({ "dataBase64": data });
        self.send(Method::PUT, "/me/avatar", &[], Some(&body))
            .await?;
        Ok(())
    }

    // Playing

    /// Downloads a song into `stream`, where it can be listened to meanwhile.
    pub async fn audio(&self, urn: &str, stream: &Stream) -> Result<Audio, Error> {
        // Most songs are kept ready. For the others the server first gets them from SoundCloud,
        // which takes it several seconds.
        let mut result = Err(Error::BadStream);
        for source in [Source::Ready, Source::Made] {
            result = self.download(urn, source, stream).await;
            match &result {
                Ok(()) => return Ok(stream.finish()),
                Err(error) => tracing::debug!("{source:?}: {error}"),
            }
            if !stream.restart() {
                break;
            }
        }
        result.map(|()| stream.finish())
    }

    /// The first of these songs that can start at once.
    pub async fn first_ready(&self, urns: &[String]) -> Option<usize> {
        let mut asked = futures::stream::FuturesOrdered::new();
        for urn in urns {
            asked.push_back(self.open(urn, Source::Ready, 0));
        }
        let mut at = 0;
        while let Some(answer) = asked.next().await {
            if answer.is_ok_and(|answer| answer.status().is_success()) {
                return Some(at);
            }
            at += 1;
        }
        None
    }

    async fn download(&self, urn: &str, source: Source, stream: &Stream) -> Result<(), Error> {
        for attempt in 1.. {
            match self.receive(urn, source, stream).await {
                Ok(()) => break,
                // Without a beginning, the other source is the better idea.
                Err(error) if source == Source::Ready && stream.is_empty() => return Err(error),
                Err(Error::Network(_)) if attempt < ATTEMPTS => {
                    tracing::debug!("stream broke after {} bytes, going on", stream.len());
                    tokio::time::sleep(Duration::from_millis(250 << attempt)).await;
                }
                Err(error) => return Err(error),
            }
        }
        match stream.is_empty() || stream.begins_with(b"#EXTM3U") {
            true => Err(Error::BadStream),
            false => Ok(()),
        }
    }

    async fn open(&self, urn: &str, source: Source, from: usize) -> Result<Response, Error> {
        if source == Source::Ready {
            let file = format!("{}/{}.m4a", self.inner.store, urn.replace(':', "_"));
            let url = Url::parse(&file).map_err(|_| Error::BadStream)?;
            return tokio::time::timeout(READY_WITHIN, self.follow(url, from))
                .await
                .map_err(|_| Error::Network("no answer".into()))?;
        }
        let path = format!("/tracks/{}/stream", segment(urn));
        let mut response = self
            .send(Method::GET, &path, &[("quality", "sq")], None)
            .await?;
        for _ in 0..4 {
            if !response.status().is_redirection() {
                break;
            }
            let next = response
                .headers()
                .get(LOCATION)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| response.url().join(value).ok())
                .ok_or(Error::BadStream)?;
            response = self.follow(next, from).await?;
        }
        Ok(response)
    }

    /// Appends the rest of a song, wherever an earlier attempt broke off.
    async fn receive(&self, urn: &str, source: Source, stream: &Stream) -> Result<(), Error> {
        let here = stream.len();
        let response = self.open(urn, source, here).await?;
        // A server that starts over sends what is already here once more.
        let mut known = match response.status() {
            StatusCode::PARTIAL_CONTENT => 0,
            status if status.is_success() => here,
            StatusCode::RANGE_NOT_SATISFIABLE if here > 0 => return Ok(()),
            status if status.is_server_error() => {
                return Err(Error::Network(format!("HTTP {status}")));
            }
            status => return Err(Error::Status(status.as_u16())),
        };
        let total = response
            .content_length()
            .map(|length| here - known + length as usize)
            .filter(|total| *total > 0);
        if total.is_some_and(|total| total > MAX_BYTES) {
            return Err(Error::TooLong);
        }
        stream.expect(total.unwrap_or_default());
        let mut size = here;
        let mut body = response.bytes_stream();
        while let Some(chunk) = body.next().await {
            let chunk = chunk?;
            let skip = known.min(chunk.len());
            known -= skip;
            size += chunk.len() - skip;
            if size > MAX_BYTES {
                return Err(Error::TooLong);
            }
            stream.push(&chunk[skip..]);
            if let Some(total) = total {
                stream.set_progress(size as f32 / total as f32);
            }
        }
        match total {
            Some(total) if size < total => Err(Error::Network("cut off".into())),
            _ => Ok(()),
        }
    }

    async fn follow(&self, url: Url, from: usize) -> Result<Response, Error> {
        let ours = url.scheme() == "https"
            && url
                .host_str()
                .and_then(|host| host.strip_suffix(ZONE))
                .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'));
        let mut request = self.inner.http.get(url);
        if from > 0 {
            request = request.header(RANGE, format!("bytes={from}-"));
        }
        if ours && let Some(session) = self.inner.session.lock().await.clone() {
            request = request.header(SESSION, session);
        }
        Ok(request.send().await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_soundclouds_own_sign_in_page_is_opened() {
        assert!(is_soundcloud("https://secure.soundcloud.com/authorize?x=1"));
        for link in [
            "http://secure.soundcloud.com/authorize",
            "https://soundcloud.com.evil.test/authorize",
            "https://evilsoundcloud.com/",
            "file:///etc/passwd",
        ] {
            assert!(!is_soundcloud(link), "{link}");
        }
    }

    #[test]
    fn lists_are_read_in_every_shape_and_bad_entries_are_skipped() {
        let mut value = json!({"collection": [
            {"urn": "soundcloud:tracks:1", "title": "A", "user": {"id": 5, "username": "u"}},
            {"track": {"urn": "soundcloud:tracks:2", "title": "B"}},
            {"title": "no urn"}, null
        ]});
        let tracks: Vec<Track> = entries(&mut value);
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[1].title, "B");
        assert_eq!(entries::<Track>(&mut json!([{"urn": "x"}])).len(), 1);
        assert!(entries::<Track>(&mut json!(null)).is_empty());
    }

    #[test]
    fn a_library_that_is_still_being_copied_is_waited_for() {
        assert!(still_copying(&json!({"sync": {"status": "unhydrated"}})));
        assert!(still_copying(
            &json!({"sync": {"status": "refreshing", "last_completed_at": null}})
        ));
        assert!(!still_copying(
            &json!({"sync": {"status": "refreshing", "last_completed_at": "2026"}})
        ));
        assert!(!still_copying(&json!({"collection": []})));
    }
}
