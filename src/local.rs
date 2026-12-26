//! Audio files on this computer: the Downloads tab.

use std::path::{Path, PathBuf};

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::Accessor;

use crate::api::model::{Track, User};

pub const EXTENSIONS: [&str; 6] = ["mp3", "m4a", "aac", "flac", "ogg", "wav"];

fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| EXTENSIONS.contains(&extension.to_lowercase().as_str()))
}

pub fn scan(folder: &Path) -> Vec<Track> {
    let mut tracks: Vec<Track> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let hidden = path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with('.'));
            !hidden && is_audio(path) && path.is_file()
        })
        .map(|path| read(&path))
        .collect();
    tracks.sort_by_key(|track| track.title.to_lowercase());
    tracks
}

fn read(path: &Path) -> Track {
    let name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut track = Track {
        urn: format!("file:{}", path.display()),
        title: name,
        local: Some(path.to_owned()),
        user: User {
            username: "Unknown artist".into(),
            ..User::default()
        },
        ..Track::default()
    };
    let Ok(file) = lofty::read_from_path(path) else {
        return track;
    };
    track.duration = file.properties().duration().as_millis() as u64;
    if let Some(tag) = file.primary_tag().or(file.first_tag()) {
        if let Some(title) = tag.title().filter(|title| !title.trim().is_empty()) {
            track.title = title.into_owned();
        }
        if let Some(artist) = tag.artist().filter(|artist| !artist.trim().is_empty()) {
            track.user.username = artist.into_owned();
        }
        if !tag.pictures().is_empty() {
            track.artwork_url = Some(track.urn.clone());
        }
    }
    track
}

pub fn cover(path: &Path) -> Option<Vec<u8>> {
    let file = lofty::read_from_path(path).ok()?;
    let tag = file.primary_tag().or(file.first_tag())?;
    Some(tag.pictures().first()?.data().to_vec())
}

/// Copies files into the music folder. An existing file is never replaced.
pub fn import(folder: &Path, files: &[PathBuf]) -> std::io::Result<usize> {
    std::fs::create_dir_all(folder)?;
    let mut copied = 0;
    for file in files.iter().filter(|file| is_audio(file)) {
        if file.parent() == Some(folder) {
            continue;
        }
        let mut source = std::fs::File::open(file)?;
        let (mut target, path) = create_free(folder, file)?;
        if let Err(error) = std::io::copy(&mut source, &mut target) {
            std::fs::remove_file(path).ok();
            return Err(error);
        }
        copied += 1;
    }
    Ok(copied)
}

fn create_free(folder: &Path, file: &Path) -> std::io::Result<(std::fs::File, PathBuf)> {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let extension = file.extension().unwrap_or_default().to_string_lossy();
    for number in 1.. {
        let name = match number {
            1 => format!("{stem}.{extension}"),
            number => format!("{stem} {number}.{extension}"),
        };
        let path = folder.join(name);
        match std::fs::File::create_new(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            result => return result.map(|file| (file, path)),
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn importing_twice_keeps_both_and_skips_other_files() {
        let base = std::env::temp_dir().join(format!("bsc-import-{}", std::process::id()));
        let (from, to) = (base.join("from"), base.join("to"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(from.join("a.mp3"), b"one").unwrap();
        std::fs::write(from.join("a.txt"), b"no").unwrap();
        let files = [from.join("a.mp3"), from.join("a.txt")];
        assert_eq!(import(&to, &files).unwrap(), 1);
        std::fs::write(from.join("a.mp3"), b"two").unwrap();
        assert_eq!(import(&to, &files).unwrap(), 1);
        assert_eq!(std::fs::read(to.join("a.mp3")).unwrap(), b"one");
        assert_eq!(std::fs::read(to.join("a 2.mp3")).unwrap(), b"two");
        assert_eq!(scan(&to).len(), 2);
        std::fs::remove_dir_all(base).unwrap();
    }
}
