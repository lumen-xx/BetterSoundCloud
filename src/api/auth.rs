//! "Connect with SoundCloud": OAuth 2.1 with PKCE in the user's own browser.
//!
//! The browser comes back to a listener on this computer, so the app never sees a password.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

use super::Error;

pub const REDIRECT_PORT: u16 = 8976;
pub const REDIRECT_URI: &str = "http://localhost:8976/callback";
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);

/// The API key pair a user gets from soundcloud.com/you/apps.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credentials {
    pub client_id: String,
    pub client_secret: String,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Credentials(hidden)")
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tokens {
    pub access: String,
    pub refresh: Option<String>,
    /// Unix seconds.
    pub expires_at: u64,
}

impl std::fmt::Debug for Tokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tokens(hidden)")
    }
}

impl Tokens {
    pub fn is_stale(&self) -> bool {
        now() + 60 >= self.expires_at
    }
}

#[derive(Deserialize)]
pub(super) struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
}

impl From<TokenResponse> for Tokens {
    fn from(response: TokenResponse) -> Self {
        Self {
            access: response.access_token,
            refresh: response.refresh_token,
            expires_at: now() + response.expires_in.unwrap_or(3600),
        }
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn random() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// One sign-in attempt. The listener is bound first, so the browser always finds it.
pub struct SignIn {
    listener: TcpListener,
    state: String,
    pub verifier: String,
    pub url: Url,
}

impl SignIn {
    pub async fn start(auth_base: &str, credentials: &Credentials) -> Result<Self, Error> {
        let listener = TcpListener::bind(("127.0.0.1", REDIRECT_PORT))
            .await
            .map_err(|_| Error::SignIn(format!("Port {REDIRECT_PORT} is in use by another app")))?;
        let (state, verifier) = (random(), random());
        let url = Url::parse_with_params(
            &format!("{auth_base}/authorize"),
            [
                ("client_id", credentials.client_id.as_str()),
                ("redirect_uri", REDIRECT_URI),
                ("response_type", "code"),
                ("code_challenge", &challenge(&verifier)),
                ("code_challenge_method", "S256"),
                ("state", &state),
            ],
        )
        .map_err(|error| Error::SignIn(error.to_string()))?;
        Ok(Self {
            listener,
            state,
            verifier,
            url,
        })
    }

    /// Waits for SoundCloud to send the browser back, and returns the code it carries.
    pub async fn wait(&self) -> Result<String, Error> {
        tokio::time::timeout(SIGN_IN_TIMEOUT, self.accept())
            .await
            .map_err(|_| Error::SignIn("Sign-in timed out. Please try again".into()))?
    }

    async fn accept(&self) -> Result<String, Error> {
        loop {
            let Ok((mut stream, _)) = self.listener.accept().await else {
                continue;
            };
            let mut buffer = vec![0u8; 8192];
            let read = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buffer)).await;
            let Ok(Ok(length)) = read else { continue };
            let request = String::from_utf8_lossy(&buffer[..length]);
            let outcome = callback(&request, &self.state);
            let (status, text) = match &outcome {
                Some(Ok(_)) => ("200 OK", "You're signed in. You can close this tab."),
                Some(Err(_)) => (
                    "400 Bad Request",
                    "Sign-in did not finish. Please go back to the app.",
                ),
                None => ("404 Not Found", "Nothing here."),
            };
            let body = format!(
                "<!doctype html><meta charset=utf-8><title>BetterSoundCloud</title>\
                 <body style=\"font:16px system-ui;background:#121214;color:#eee;\
                 display:grid;place-items:center;height:100vh;margin:0\"><p>{text}</p>"
            );
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).await.ok();
            stream.shutdown().await.ok();
            if let Some(outcome) = outcome {
                return outcome;
            }
        }
    }
}

/// `None` means the request was not the OAuth callback (a favicon, for example).
fn callback(request: &str, state: &str) -> Option<Result<String, Error>> {
    let target = request
        .lines()
        .next()?
        .strip_prefix("GET ")?
        .split(' ')
        .next()?;
    let url = Url::parse("http://localhost").ok()?.join(target).ok()?;
    if url.path() != "/callback" {
        return None;
    }
    let find = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    if find("state").as_deref() != Some(state) {
        return Some(Err(Error::SignIn(
            "The sign-in reply did not match this request".into(),
        )));
    }
    Some(match (find("code"), find("error")) {
        (Some(code), _) => Ok(code),
        (None, Some(error)) if error == "access_denied" => {
            Err(Error::SignIn("Access was declined on SoundCloud".into()))
        }
        _ => Err(Error::SignIn(
            "SoundCloud did not return a sign-in code".into(),
        )),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_challenge_matches_the_rfc_7636_example() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn only_a_callback_with_our_state_gives_a_code() {
        let ok = callback("GET /callback?code=abc&state=s HTTP/1.1\r\n", "s");
        assert_eq!(ok.unwrap().unwrap(), "abc");
        assert!(
            callback("GET /callback?code=abc&state=other HTTP/1.1", "s")
                .unwrap()
                .is_err()
        );
        assert!(
            callback("GET /callback?code=abc HTTP/1.1", "s")
                .unwrap()
                .is_err()
        );
        assert!(
            callback("GET /callback?error=access_denied&state=s HTTP/1.1", "s")
                .unwrap()
                .is_err()
        );
        assert!(callback("GET /favicon.ico HTTP/1.1", "s").is_none());
    }

    #[test]
    fn secrets_stay_out_of_debug_output() {
        let credentials = Credentials {
            client_id: "id".into(),
            client_secret: "hush".into(),
        };
        assert!(!format!("{credentials:?}").contains("hush"));
    }
}
