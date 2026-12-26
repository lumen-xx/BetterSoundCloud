//! Updates from this project's GitHub releases.

use std::path::{Path, PathBuf};

use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};

pub const REPO_URL: &str = "https://github.com/lumen-xx/BetterSoundCloud";
const LATEST: &str = "https://api.github.com/repos/lumen-xx/BetterSoundCloud/releases/latest";

const ASSET: &str = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    "BetterSoundCloud-macos-arm64.zip"
} else if cfg!(target_os = "macos") {
    "BetterSoundCloud-macos-x64.zip"
} else if cfg!(target_os = "windows") {
    "BetterSoundCloud-windows-x64.exe"
} else {
    "BetterSoundCloud-linux-x64"
};

#[derive(Debug, Clone, Default)]
pub enum State {
    #[default]
    Unknown,
    Checking,
    Current,
    Available(Update),
    Installing,
    /// Installed; starts on the next launch.
    Restart(PathBuf),
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct Update {
    pub version: String,
    url: String,
    sha256: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

pub async fn check(http: reqwest::Client) -> Result<Option<Update>, String> {
    let response = http
        .get(LATEST)
        .send()
        .await
        .map_err(|_| "Can't reach GitHub".to_owned())?;
    if response.status() == 404 {
        return Ok(None);
    }
    let release: Release = async { response.error_for_status()?.json().await }
        .await
        .map_err(|_| "GitHub didn't answer as expected".to_owned())?;
    newer(release, env!("CARGO_PKG_VERSION"))
}

fn newer(release: Release, current: &str) -> Result<Option<Update>, String> {
    let parse = |text: &str| Version::parse(text.trim_start_matches('v'));
    let (Ok(latest), Ok(current)) = (parse(&release.tag_name), parse(current)) else {
        return Err("The release has no valid version".into());
    };
    if latest <= current {
        return Ok(None);
    }
    let asset = release
        .assets
        .into_iter()
        .find(|asset| asset.name == ASSET)
        .ok_or("The new version has no build for this computer yet")?;
    let sha256 = asset
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .ok_or("The new version has no checksum")?
        .to_owned();
    Ok(Some(Update {
        version: latest.to_string(),
        url: asset.browser_download_url,
        sha256,
    }))
}

/// Downloads, verifies and swaps in the new version. Returns what to launch afterwards.
pub async fn install(http: reqwest::Client, update: Update) -> Result<PathBuf, String> {
    let bytes = async {
        http.get(&update.url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await
    }
    .await
    .map_err(|_| "The download failed. Please try again".to_owned())?;
    if hex(&Sha256::digest(&bytes)) != update.sha256.to_lowercase() {
        return Err("The download was damaged and was not installed".into());
    }
    tokio::task::spawn_blocking(move || {
        let exe = std::env::current_exe().map_err(|error| error.to_string())?;
        swap(&exe, &bytes).map_err(|error| format!("Couldn't replace the app: {error}"))
    })
    .await
    .map_err(|error| error.to_string())?
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Moves `new` over `current`, putting the old version back if that fails.
fn exchange(new: &Path, current: &Path) -> std::io::Result<()> {
    let old = current.with_extension("old");
    remove(&old);
    std::fs::rename(current, &old)?;
    if let Err(error) = std::fs::rename(new, current) {
        std::fs::rename(&old, current).ok();
        return Err(error);
    }
    // Windows can't delete a running program; `clean_up` does it on the next start.
    remove(&old);
    Ok(())
}

fn remove(path: &Path) {
    if path.is_dir() {
        std::fs::remove_dir_all(path).ok();
    } else {
        std::fs::remove_file(path).ok();
    }
}

#[cfg(target_os = "macos")]
fn bundle(exe: &Path) -> Option<&Path> {
    exe.ancestors()
        .nth(3)
        .filter(|path| path.extension().is_some_and(|kind| kind == "app"))
}

#[cfg(target_os = "macos")]
fn swap(exe: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::{Error, ErrorKind};
    let app = bundle(exe)
        .ok_or_else(|| Error::new(ErrorKind::Unsupported, "not running from an app bundle"))?;
    let staging = app.with_extension("update");
    remove(&staging);
    std::fs::create_dir(&staging)?;
    let unpack = || -> std::io::Result<()> {
        let archive = staging.join("app.zip");
        std::fs::write(&archive, bytes)?;
        let status = std::process::Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .args([&archive, &staging])
            .status()?;
        let new = staging.join("BetterSoundCloud.app");
        if !status.success() || !new.join("Contents/MacOS").is_dir() {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "the archive has no app in it",
            ));
        }
        exchange(&new, app)
    };
    let result = unpack();
    remove(&staging);
    result.map(|()| app.to_owned())
}

#[cfg(not(target_os = "macos"))]
fn swap(exe: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let new = exe.with_extension("new");
    std::fs::write(&new, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))?;
    }
    exchange(&new, exe)?;
    Ok(exe.to_owned())
}

pub fn relaunch(app: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = std::process::Command::new("/usr/bin/open");
        command.arg("-n");
        command.arg(app);
        command
    };
    #[cfg(not(target_os = "macos"))]
    let mut command = std::process::Command::new(app);
    command.spawn().map(drop)
}

/// Removes what a Windows update could not delete while the old version was running.
pub fn clean_up() {
    #[cfg(target_os = "windows")]
    if let Ok(exe) = std::env::current_exe() {
        remove(&exe.with_extension("old"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, digest: Option<&str>) -> Release {
        Release {
            tag_name: tag.into(),
            assets: vec![Asset {
                name: ASSET.into(),
                browser_download_url: "https://example.test/a".into(),
                digest: digest.map(Into::into),
            }],
        }
    }

    #[test]
    fn only_a_higher_version_with_a_checksum_is_offered() {
        let digest = Some("sha256:ab");
        assert!(newer(release("v0.1.0", digest), "0.1.0").unwrap().is_none());
        assert!(newer(release("v0.0.9", digest), "0.1.0").unwrap().is_none());
        assert_eq!(
            newer(release("v0.10.0", digest), "0.9.0")
                .unwrap()
                .unwrap()
                .version,
            "0.10.0"
        );
        assert!(newer(release("v0.2.0", None), "0.1.0").is_err());
        assert!(newer(release("nightly", digest), "0.1.0").is_err());
    }

    #[test]
    fn a_failed_exchange_keeps_the_old_version() {
        let base = std::env::temp_dir().join(format!("bsc-swap-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let app = base.join("app.bin");
        std::fs::write(&app, b"old").unwrap();
        assert!(exchange(&base.join("missing"), &app).is_err());
        assert_eq!(std::fs::read(&app).unwrap(), b"old");
        std::fs::write(base.join("new"), b"new").unwrap();
        exchange(&base.join("new"), &app).unwrap();
        assert_eq!(std::fs::read(&app).unwrap(), b"new");
        std::fs::remove_dir_all(base).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    #[ignore = "downloads the latest release from GitHub"]
    async fn the_latest_release_installs_over_an_older_app() {
        let http = crate::api::http_client();
        let release: Release = http.get(LATEST).send().await.unwrap().json().await.unwrap();
        let update = newer(release, "0.0.1").unwrap().unwrap();
        let base = std::env::temp_dir().join(format!("bsc-update-{}", std::process::id()));
        let exe = base.join("BetterSoundCloud.app/Contents/MacOS/BetterSoundCloud");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, b"old").unwrap();
        let bytes = http
            .get(&update.url)
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap();
        assert_eq!(hex(&Sha256::digest(&bytes)), update.sha256);
        let app = swap(&exe, &bytes).unwrap();
        let signed = std::process::Command::new("codesign")
            .arg("--verify")
            .arg(&app)
            .status()
            .unwrap();
        assert!(signed.success());
        assert!(std::fs::metadata(&exe).unwrap().len() > 1_000_000);
        assert_eq!(
            std::fs::read_dir(&base).unwrap().count(),
            1,
            "nothing is left behind"
        );
        std::fs::remove_dir_all(base).unwrap();
    }
}
