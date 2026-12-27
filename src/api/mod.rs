//! SoundCloud's official API (<https://developers.soundcloud.com>), called directly, and
//! [`relay`] for people who have no API key of their own.

pub mod auth;
pub mod model;
pub mod relay;
mod stream;
#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::Duration;

use reqwest::Method;
use reqwest::header::{ACCEPT, AUTHORIZATION, RETRY_AFTER};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::Mutex;
use url::Url;

use auth::{Credentials, REDIRECT_URI, SignIn, TokenResponse, Tokens};
use model::{Activity, Comment, Details, Page, Playlist, Track, User};
pub use stream::Audio;

pub const USER_AGENT: &str = concat!("BetterSoundCloud/", env!("CARGO_PKG_VERSION"));
const ALL_ACCESS: (&str, &str) = ("access", "playable,preview,blocked");
const PAGED: (&str, &str) = ("linked_partitioning", "true");

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// No sign-in, or SoundCloud no longer accepts it.
    SignedOut,
    SignIn(String),
    /// Something with its own explanation.
    Other(String),
    Network(String),
    Status(u16),
    /// Seconds until SoundCloud accepts requests again.
    RateLimited(Option<u64>),
    BadStream,
    Protected,
    TooLong,
    Unexpected(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SignedOut => f.write_str("Connect your SoundCloud account first"),
            Self::SignIn(message) | Self::Other(message) => f.write_str(message),
            Self::Network(_) => f.write_str("Can't reach SoundCloud. Check your connection"),
            Self::Status(403) => f.write_str("SoundCloud does not allow this"),
            Self::Status(404) => f.write_str("Not found on SoundCloud"),
            Self::Status(code) => write!(f, "SoundCloud answered with an error ({code})"),
            Self::RateLimited(Some(seconds)) if *seconds > 90 => {
                write!(
                    f,
                    "SoundCloud's request limit is reached. Try again in {} min",
                    seconds.div_ceil(60)
                )
            }
            Self::RateLimited(Some(seconds)) => {
                write!(
                    f,
                    "SoundCloud's request limit is reached. Try again in {seconds} s"
                )
            }
            Self::RateLimited(None) => {
                f.write_str("SoundCloud's request limit is reached. Try again later")
            }
            Self::BadStream => f.write_str("This track has no stream the app can play"),
            Self::Protected => {
                f.write_str("This track is copy-protected and only plays on SoundCloud")
            }
            Self::TooLong => f.write_str("This track is too long to load"),
            Self::Unexpected(_) => {
                f.write_str("SoundCloud sent something the app doesn't understand")
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        let error = error.without_url();
        match error.is_decode() {
            true => Self::Unexpected(error.to_string()),
            false => Self::Network(error.to_string()),
        }
    }
}

type SaveTokens = Arc<dyn Fn(Option<&Tokens>) + Send + Sync>;

struct Inner {
    http: reqwest::Client,
    api: String,
    auth: String,
    credentials: Credentials,
    /// Held across a refresh: refresh tokens are single-use, so two at once would sign the user out.
    tokens: Mutex<Option<Tokens>>,
    save: SaveTokens,
}

#[derive(Clone)]
pub struct Client {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Client")
    }
}

impl Client {
    pub fn new(
        credentials: Credentials,
        tokens: Option<Tokens>,
        save: impl Fn(Option<&Tokens>) + Send + Sync + 'static,
    ) -> Self {
        Self::with_hosts(
            "https://api.soundcloud.com",
            "https://secure.soundcloud.com",
            credentials,
            tokens,
            save,
        )
    }

    fn with_hosts(
        api: &str,
        auth: &str,
        credentials: Credentials,
        tokens: Option<Tokens>,
        save: impl Fn(Option<&Tokens>) + Send + Sync + 'static,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                http: http_client(),
                api: api.into(),
                auth: auth.into(),
                credentials,
                tokens: Mutex::new(tokens),
                save: Arc::new(save),
            }),
        }
    }

    pub(crate) fn http(&self) -> &reqwest::Client {
        &self.inner.http
    }

    fn is_api(&self, url: &Url) -> bool {
        Url::parse(&self.inner.api).is_ok_and(|api| api.origin() == url.origin())
    }

    // Sign-in

    /// Opens the browser for sign-in and waits until the user is done there.
    pub async fn sign_in(&self) -> Result<User, Error> {
        let attempt = SignIn::start(&self.inner.auth, &self.inner.credentials).await?;
        open::that_detached(attempt.url.as_str())
            .map_err(|_| Error::SignIn("Couldn't open your browser".into()))?;
        let code = attempt.wait().await?;
        self.exchange(&code, &attempt.verifier).await?;
        self.me().await
    }

    async fn exchange(&self, code: &str, verifier: &str) -> Result<(), Error> {
        let tokens = self
            .token(&[
                ("grant_type", "authorization_code"),
                ("redirect_uri", REDIRECT_URI),
                ("code_verifier", verifier),
                ("code", code),
            ])
            .await?;
        (self.inner.save)(Some(&tokens));
        *self.inner.tokens.lock().await = Some(tokens);
        Ok(())
    }

    async fn token(&self, fields: &[(&str, &str)]) -> Result<Tokens, Error> {
        let credentials = &self.inner.credentials;
        let mut form = vec![
            ("client_id", credentials.client_id.as_str()),
            ("client_secret", credentials.client_secret.as_str()),
        ];
        form.extend_from_slice(fields);
        let response = self
            .inner
            .http
            .post(format!("{}/oauth/token", self.inner.auth))
            .header(ACCEPT, "application/json; charset=utf-8")
            .form(&form)
            .send()
            .await?;
        match response.status().as_u16() {
            200..=299 => Ok(response.json::<TokenResponse>().await?.into()),
            400 | 401 => Err(Error::SignIn(
                "SoundCloud rejected the sign-in. Check the client ID and secret".into(),
            )),
            429 => Err(Error::RateLimited(retry_after(&response))),
            500.. => Err(Error::Network("token server error".into())),
            code => Err(Error::Status(code)),
        }
    }

    async fn authorization(&self) -> Result<String, Error> {
        let mut slot = self.inner.tokens.lock().await;
        let tokens = slot.as_ref().ok_or(Error::SignedOut)?;
        if !tokens.is_stale() {
            return Ok(format!("OAuth {}", tokens.access));
        }
        let Some(refresh) = tokens.refresh.clone() else {
            *slot = None;
            (self.inner.save)(None);
            return Err(Error::SignedOut);
        };
        match self
            .token(&[("grant_type", "refresh_token"), ("refresh_token", &refresh)])
            .await
        {
            Ok(fresh) => {
                (self.inner.save)(Some(&fresh));
                let header = format!("OAuth {}", fresh.access);
                *slot = Some(fresh);
                Ok(header)
            }
            Err(Error::SignIn(_)) => {
                *slot = None;
                (self.inner.save)(None);
                Err(Error::SignedOut)
            }
            Err(error) => Err(error),
        }
    }

    /// Makes the next request refresh, but only if `used` is still the current token.
    async fn expire(&self, used: &str) {
        if let Some(tokens) = self.inner.tokens.lock().await.as_mut()
            && used.strip_prefix("OAuth ") == Some(tokens.access.as_str())
        {
            tokens.expires_at = 0;
        }
    }

    /// Revokes this app's access on SoundCloud and forgets the tokens.
    pub async fn disconnect(&self) {
        self.send(Method::POST, "/disconnect", &[], None).await.ok();
        *self.inner.tokens.lock().await = None;
        (self.inner.save)(None);
    }

    // Requests

    async fn send(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<reqwest::Response, Error> {
        let url = match path.starts_with('/') {
            true => format!("{}{path}", self.inner.api),
            false => path.to_owned(),
        };
        let url = Url::parse(&url).map_err(|error| Error::Unexpected(error.to_string()))?;
        if !self.is_api(&url) {
            return Err(Error::Unexpected(
                "a link that leaves SoundCloud's API".into(),
            ));
        }
        let mut renewed = false;
        let mut attempt = 0;
        loop {
            let authorization = self.authorization().await?;
            let mut request = self
                .inner
                .http
                .request(method.clone(), url.clone())
                .query(query)
                .timeout(Duration::from_secs(20))
                .header(ACCEPT, "application/json; charset=utf-8")
                .header(AUTHORIZATION, &authorization);
            if let Some(body) = body {
                request = request.json(body);
            }
            // Only reads are repeated: a write may have gone through before the connection broke.
            let retry = method == Method::GET && attempt < 2;
            let response = match request.send().await {
                Ok(response) => response,
                Err(_) if retry => {
                    attempt += 1;
                    tokio::time::sleep(Duration::from_millis(400 * attempt)).await;
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            match response.status().as_u16() {
                200..=399 => return Ok(response),
                401 if !renewed => {
                    renewed = true;
                    self.expire(&authorization).await;
                }
                401 => return Err(Error::SignedOut),
                429 => return Err(Error::RateLimited(retry_after(&response))),
                500.. if retry => {
                    attempt += 1;
                    tokio::time::sleep(Duration::from_millis(400 * attempt)).await;
                }
                code => return Err(Error::Status(code)),
            }
        }
    }

    async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T, Error> {
        Ok(self
            .send(Method::GET, path, query, None)
            .await?
            .json()
            .await?)
    }

    // Reading

    pub async fn me(&self) -> Result<User, Error> {
        self.get("/me", &[]).await
    }

    pub async fn likes(&self) -> Result<Page<Track>, Error> {
        self.get("/me/likes/tracks", &[PAGED, ALL_ACCESS, ("limit", "100")])
            .await
    }

    /// The next page of any track list, from the previous page's `next_href`.
    pub async fn more<T: DeserializeOwned>(&self, next_href: &str) -> Result<Page<T>, Error> {
        self.get(next_href, &[]).await
    }

    pub async fn search(&self, query: &str) -> Result<Page<Track>, Error> {
        self.get(
            "/tracks",
            &[("q", query), PAGED, ALL_ACCESS, ("limit", "50")],
        )
        .await
    }

    pub async fn search_playlists(&self, query: &str) -> Result<Vec<Playlist>, Error> {
        let page: Page<Playlist> = self
            .get("/playlists", &[("q", query), PAGED, ("limit", "100")])
            .await?;
        Ok(page.collection)
    }

    pub async fn genre(&self, genre: &str) -> Result<Vec<Track>, Error> {
        let page: Page<Track> = self
            .get(
                "/tracks",
                &[
                    ("genres", genre),
                    PAGED,
                    ("access", "playable"),
                    ("limit", "20"),
                ],
            )
            .await?;
        Ok(page.collection)
    }

    pub async fn related(&self, urn: &str) -> Result<Vec<Track>, Error> {
        let page: Page<Track> = self
            .get(
                &format!("/tracks/{urn}/related"),
                &[PAGED, ("access", "playable"), ("limit", "20")],
            )
            .await?;
        Ok(page.collection)
    }

    pub async fn song(&self, urn: &str) -> Result<(Track, Details), Error> {
        song(self.get(&format!("/tracks/{urn}"), &[]).await?)
    }

    pub async fn comments(&self, urn: &str) -> Result<Page<Comment>, Error> {
        self.get(
            &format!("/tracks/{urn}/comments"),
            &[PAGED, ("limit", "50")],
        )
        .await
    }

    pub async fn recent(&self) -> Result<Vec<Track>, Error> {
        let page: Page<Track> = self
            .get("/me/recently-played/tracks", &[ALL_ACCESS])
            .await?;
        Ok(page.collection)
    }

    /// New tracks and reposts from the people the user follows.
    pub async fn feed(&self) -> Result<Vec<Track>, Error> {
        let page: Page<Activity> = self
            .get(
                "/me/feed/tracks",
                &[("access", "playable"), ("limit", "30")],
            )
            .await?;
        let mut tracks: Vec<Track> = Vec::new();
        for activity in page.collection {
            if !activity.kind.starts_with("track") {
                continue;
            }
            let track = activity
                .origin
                .and_then(|origin| serde_json::from_value(origin).ok());
            if let Some(track) = track.filter(|new: &Track| tracks.iter().all(|t| t.urn != new.urn))
            {
                tracks.push(track);
            }
        }
        Ok(tracks)
    }

    pub async fn playlists(&self) -> Result<Vec<Playlist>, Error> {
        let mut all = Vec::new();
        let mut page: Page<Playlist> = self
            .get(
                "/me/playlists",
                &[("show_tracks", "false"), PAGED, ("limit", "100")],
            )
            .await?;
        loop {
            all.append(&mut page.collection);
            match page.next_href {
                Some(next) => page = self.get(&next, &[]).await?,
                None => return Ok(all),
            }
        }
    }

    /// Every track of a playlist, including ones that can't play here.
    pub async fn playlist_tracks(&self, urn: &str) -> Result<Vec<Track>, Error> {
        let mut all = Vec::new();
        let mut page: Page<Track> = self
            .get(
                &format!("/playlists/{urn}/tracks"),
                &[PAGED, ALL_ACCESS, ("limit", "200")],
            )
            .await?;
        loop {
            all.append(&mut page.collection);
            match page.next_href {
                Some(next) => page = self.more(&next).await?,
                None => return Ok(all),
            }
        }
    }

    pub async fn my_tracks(&self) -> Result<Vec<Track>, Error> {
        let page: Page<Track> = self.get("/me/tracks", &[PAGED, ("limit", "50")]).await?;
        Ok(page.collection)
    }

    /// Turns a soundcloud.com track link into a track.
    pub async fn resolve(&self, link: &str) -> Result<Track, Error> {
        let value: Value = self.get("/resolve", &[("url", link)]).await?;
        match value.get("kind").and_then(Value::as_str) {
            Some("track") => {
                serde_json::from_value(value).map_err(|error| Error::Unexpected(error.to_string()))
            }
            _ => Err(Error::Status(404)),
        }
    }

    // Writing

    pub async fn set_liked(&self, urn: &str, liked: bool) -> Result<(), Error> {
        let method = if liked { Method::POST } else { Method::DELETE };
        self.send(method, &format!("/likes/tracks/{urn}"), &[], None)
            .await?;
        Ok(())
    }

    pub async fn create_playlist(&self, title: &str) -> Result<Playlist, Error> {
        let body = json!({"playlist": {"title": title, "sharing": "private"}});
        Ok(self
            .send(Method::POST, "/playlists", &[], Some(&body))
            .await?
            .json()
            .await?)
    }

    pub async fn rename_playlist(&self, urn: &str, title: &str) -> Result<(), Error> {
        let body = json!({"playlist": {"title": title}});
        self.send(Method::PUT, &format!("/playlists/{urn}"), &[], Some(&body))
            .await?;
        Ok(())
    }

    /// Adds or removes one track. SoundCloud replaces the whole list on update, so the
    /// complete current list is read first; otherwise tracks would be lost.
    pub async fn edit_playlist(
        &self,
        playlist: &Playlist,
        track: &str,
        add: bool,
    ) -> Result<(), Error> {
        let urn = &playlist.urn;
        let current: Playlist = self
            .get(&format!("/playlists/{urn}"), &[("show_tracks", "false")])
            .await?;
        let tracks = self.playlist_tracks(urn).await?;
        if (tracks.len() as u64) < current.track_count {
            return Err(Error::Unexpected(
                "SoundCloud returned an incomplete playlist".into(),
            ));
        }
        let mut urns: Vec<String> = tracks.into_iter().map(|track| track.urn).collect();
        let had = urns.iter().any(|urn| urn == track);
        match (add, had) {
            (true, false) => urns.push(track.to_owned()),
            (false, true) => urns.retain(|urn| urn != track),
            _ => return Ok(()),
        }
        let list: Vec<Value> = urns.iter().map(|urn| json!({"urn": urn})).collect();
        let body = json!({"playlist": {"tracks": list}});
        self.send(Method::PUT, &format!("/playlists/{urn}"), &[], Some(&body))
            .await?;
        Ok(())
    }
}

fn retry_after(response: &reqwest::Response) -> Option<u64> {
    let header = |name: &str| {
        response
            .headers()
            .get(name)?
            .to_str()
            .ok()?
            .parse::<u64>()
            .ok()
    };
    header(RETRY_AFTER.as_str())
        .or_else(|| Some(header("x-ratelimit-reset")?.saturating_sub(auth::now())))
}

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(20))
        .build()
        .expect("the TLS setup is fixed at build time")
}

/// One answer holds the song and what only its own page shows.
fn song(value: serde_json::Value) -> Result<(Track, Details), Error> {
    let unexpected = |error: serde_json::Error| Error::Unexpected(error.to_string());
    let details = Details::deserialize(&value).map_err(unexpected)?;
    Ok((serde_json::from_value(value).map_err(unexpected)?, details))
}
