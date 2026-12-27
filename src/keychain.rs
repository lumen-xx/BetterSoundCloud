//! One secret text in the system's keychain.

#[cfg(target_os = "macos")]
pub use mac::{clear, load, save};
#[cfg(not(target_os = "macos"))]
pub use other::{clear, load, save};

#[cfg(not(target_os = "macos"))]
mod other {
    fn entry(name: &str) -> Result<keyring::Entry, keyring::Error> {
        keyring::Entry::new(name, "account")
    }

    pub fn load(name: &str) -> Option<String> {
        entry(name).and_then(|entry| entry.get_password()).ok()
    }

    pub fn save(name: &str, secret: &str) -> Result<(), String> {
        entry(name)
            .and_then(|entry| entry.set_password(secret))
            .map_err(|error| error.to_string())
    }

    pub fn clear(name: &str) {
        if let Ok(entry) = entry(name) {
            entry.delete_credential().ok();
        }
    }
}

/// macOS ties a keychain item to the exact build that made it, unless the app is signed with a
/// paid certificate, and asks for the password again after every update. Items made by macOS's own
/// `security` tool belong to that tool, which stays the same.
#[cfg(target_os = "macos")]
mod mac {
    use std::io::Write;
    use std::process::{Command, Stdio};

    const TOOL: &str = "/usr/bin/security";
    /// The tool reads lines of up to 4096 bytes, so long secrets take several items.
    const PIECE: usize = 3000;

    fn service(name: &str) -> String {
        format!("{name} sign-in")
    }

    fn read(name: &str, piece: usize) -> Option<String> {
        let output = Command::new(TOOL)
            .args(["find-generic-password", "-w", "-s", &service(name)])
            .args(["-a", &piece.to_string()])
            .output()
            .ok()?;
        let text = output.status.success().then_some(output.stdout)?;
        Some(String::from_utf8(text).ok()?.trim().to_owned())
    }

    fn delete(service: &str, account: &str) -> bool {
        Command::new(TOOL)
            .args(["delete-generic-password", "-s", service, "-a", account])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    /// The first piece starts with the number of pieces.
    fn pieces(secret: &str) -> Vec<String> {
        let hex: String = secret.bytes().map(|byte| format!("{byte:02x}")).collect();
        let count = hex.len().div_ceil(PIECE).max(1);
        let text = format!("{count}-{hex}");
        let (first, mut rest) = text.split_at(text.len().min(PIECE));
        let mut pieces = vec![first.to_owned()];
        while !rest.is_empty() {
            let (piece, more) = rest.split_at(rest.len().min(PIECE));
            pieces.push(piece.to_owned());
            rest = more;
        }
        // The count in front can push the end into one more piece.
        if pieces.len() != count {
            pieces[0] = pieces[0].replacen(&count.to_string(), &pieces.len().to_string(), 1);
        }
        pieces
    }

    fn joined(first: String, read: impl Fn(usize) -> Option<String>) -> Option<String> {
        let (count, hex) = first.split_once('-')?;
        let mut hex = hex.to_owned();
        for piece in 1..count.parse().ok()? {
            hex.push_str(&read(piece)?);
        }
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok())
            .collect::<Option<Vec<u8>>>()?;
        String::from_utf8(bytes).ok()
    }

    pub fn load(name: &str) -> Option<String> {
        joined(read(name, 0)?, |piece| read(name, piece))
    }

    pub fn save(name: &str, secret: &str) -> Result<(), String> {
        let failed = |error: std::io::Error| error.to_string();
        // Through its input: other programs can see the arguments of a running one.
        let mut tool = Command::new(TOOL)
            .arg("-i")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(failed)?;
        let pieces = pieces(secret);
        if let Some(mut input) = tool.stdin.take() {
            let service = service(name);
            for (at, piece) in pieces.iter().enumerate() {
                writeln!(
                    input,
                    "add-generic-password -U -s \"{service}\" -a {at} -w {piece}"
                )
                .map_err(failed)?;
            }
        }
        tool.wait().map_err(failed)?;
        // Up to 0.2.2 the app kept it in an item of its own.
        delete(name, "account");
        match load(name).as_deref() == Some(secret) {
            true => Ok(()),
            false => Err("the sign-in could not be stored".into()),
        }
    }

    pub fn clear(name: &str) {
        delete(name, "account");
        let service = service(name);
        for piece in 0..100 {
            if !delete(&service, &piece.to_string()) {
                break;
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn long_secrets_are_cut_and_joined() {
            for length in [0, 1, 1498, 1499, 1500, 1501, 2999, 3000, 9000] {
                let secret = "ä\"$ '\n x".repeat(length / 9 + 1);
                let secret = &secret[..secret.floor_char_boundary(length)];
                let pieces = pieces(secret);
                assert!(pieces.iter().all(|piece| piece.len() <= PIECE));
                let read = |at: usize| pieces.get(at).cloned();
                assert_eq!(joined(pieces[0].clone(), read).as_deref(), Some(secret));
            }
            assert_eq!(joined("2-7b".into(), |_| None), None);
            assert_eq!(joined("nonsense".into(), |_| None), None);
        }

        /// Needs an unlocked keychain: `cargo test -- --ignored keychain`.
        #[test]
        #[ignore = "uses the real keychain"]
        fn the_real_keychain_keeps_replaces_and_forgets() {
            let name = format!("BetterSoundCloud test {}", std::process::id());
            assert_eq!(load(&name), None);
            let long = "token \"1\" ".repeat(900);
            for secret in [long.as_str(), "short"] {
                save(&name, secret).unwrap();
                assert_eq!(load(&name).as_deref(), Some(secret));
            }
            clear(&name);
            assert_eq!(load(&name), None);
        }
    }
}
