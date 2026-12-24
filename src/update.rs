//! Getting new versions from the public download page. The running program is renamed, the new one
//! takes its place, and the next start uses it.
use std::{fs, os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command, sync::Mutex};
use windows::Win32::Security::Cryptography::*;

const PAGE: &str = "https://github.com/Dolev24/aqualite/releases";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What a check found out.
#[derive(Clone, PartialEq, Debug)]
pub enum Found {
    Newest,
    /// This version is in place and runs from the next start on.
    Ready(String),
    Failed(&'static str),
}

/// Filled by the checking thread. One check at a time, so two never write the same file.
pub static RESULT: Mutex<Option<Found>> = Mutex::new(None);
static BUSY: Mutex<()> = Mutex::new(());

fn parse(v: &str) -> Option<[u32; 3]> {
    let mut n = v.trim().split('.').map(|p| p.bytes().all(|b| b.is_ascii_digit()).then(|| p.parse().ok()).flatten());
    let out = [n.next()??, n.next()??, n.next()??];
    n.next().is_none().then_some(out)
}

fn beside(exe: &Path, end: &str) -> PathBuf {
    exe.with_extension(end)
}

/// Fetch one file over HTTPS only, redirects included.
pub fn curl(url: &str, to: &Path) -> bool {
    let curl = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32\\curl.exe");
    Command::new(curl).args(["-sfL", "--proto", "=https", "--connect-timeout", "20", "-m", "600", "-o"]).arg(to).arg(url)
        .creation_flags(0x0800_0000).status().is_ok_and(|s| s.success())
}

/// The same for something small, which isn't kept. `secs` is how long it may take.
pub fn fetch(url: &str, secs: u32) -> Option<Vec<u8>> {
    let curl = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32\\curl.exe");
    // only for testing, a page on this PC has no certificate
    let kinds = if url.starts_with("http://127.0.0.1:") { "=http" } else { "=https" };
    let out = Command::new(curl).args(["-qsfLg", "--compressed", "--proto", kinds, "--max-filesize", "8000000", "-m", &secs.to_string(), "--", url]).creation_flags(0x0800_0000).output().ok()?;
    out.status.success().then_some(out.stdout)
}

/// Whether these are the program and the version that `release.ps1` signed. The private key is not on GitHub,
/// so somebody who gets into the download page still can't send out a program of their own.
fn signed(version: &str, program: &[u8], signature: &[u8]) -> bool {
    let (mut hash, mut key) = ([0; 32], BCRYPT_KEY_HANDLE::default());
    unsafe {
        BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, &[version.as_bytes(), program].concat(), &mut hash).is_ok()
            && BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, None, BCRYPT_ECCPUBLIC_BLOB, &mut key, include_bytes!("../assets/release.pub"), 0).is_ok()
            && {
                let good = BCryptVerifySignature(key, None, &hash, signature, BCRYPT_FLAGS(0)).is_ok();
                let _ = BCryptDestroyKey(key);
                good
            }
    }
}

/// Slow, so not for the window's own thread.
pub fn run() -> Found {
    let Ok(_one) = BUSY.try_lock() else { return Found::Failed("Aqualite is already looking for a new version.") };
    let text = fetch(&format!("{PAGE}/latest/download/version.txt"), 60).unwrap_or_default();
    let Some(new) = parse(&String::from_utf8_lossy(&text)) else { return Found::Failed("The download page could not be reached. Try again later.") };
    if parse(VERSION).is_some_and(|v| v >= new) {
        return Found::Newest;
    }
    let version = new.map(|n| n.to_string()).join(".");
    let Ok(exe) = std::env::current_exe() else { return Found::Failed("Aqualite could not find its own program file.") };
    let page = format!("{PAGE}/download/v{version}");
    let Some(signature) = fetch(&format!("{page}/Aqualite.sig"), 60) else { return Found::Failed("The new version could not be downloaded.") };
    let good = |file: &Path| fs::read(file).is_ok_and(|b| signed(&version, &b, &signature));
    if good(&exe) {
        return Found::Ready(version); // an earlier check put it in place
    }
    // a name of its own: a second profile is another process, and could change the file after it was checked
    let fresh = beside(&exe, &format!("new{}", std::process::id()));
    let failed = if !curl(&format!("{page}/Aqualite.exe"), &fresh) {
        "The new version could not be downloaded."
    } else if !good(&fresh) {
        "The new version was not installed, because it isn't signed by Aqualite."
    } else if swap(&exe, &fresh).is_err() {
        "The new version could not replace this one. Is Aqualite in a folder you can change?"
    } else {
        return Found::Ready(version);
    };
    let _ = fs::remove_file(&fresh);
    Found::Failed(failed)
}

/// Windows lets a running program be renamed, but not overwritten.
fn swap(exe: &Path, fresh: &Path) -> std::io::Result<()> {
    // after a second update in one run, the first one's file still belongs to a running program
    let old = (0..).map(|i| beside(exe, &format!("old{i}"))).find(|p| !p.exists()).unwrap();
    fs::rename(exe, &old)?;
    fs::rename(fresh, exe).inspect_err(|_| drop(fs::rename(&old, exe)))
}

/// Downloads that were cut off. Those of another process that is still at it are among them, but Windows keeps an open file.
fn unfinished(exe: &Path) -> Vec<PathBuf> {
    let ours = |f: &PathBuf| f.file_stem() == exe.file_stem() && f.extension().and_then(|e| e.to_str()?.strip_prefix("new")).is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()));
    exe.parent().and_then(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|f| f.path()).filter(ours).collect()
}

/// Delete what earlier updates left behind. A file that is still running stays until next time.
pub fn tidy() {
    if let Ok(exe) = std::env::current_exe() {
        (0..5).for_each(|i| drop(fs::remove_file(beside(&exe, &format!("old{i}")))));
        unfinished(&exe).iter().for_each(|f| drop(fs::remove_file(f)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse("1.12.3\r\n"), Some([1, 12, 3]));
        assert!(parse("0.10.0") > parse("0.9.9"));
        for bad in ["", "1.2", "1.2.3.4", "1.2.x", "+1.2.3", "<html>", "1..3"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert!(parse(VERSION).is_some());
    }

    #[test]
    fn signatures() {
        // made with the real key, by the same call as in release.ps1
        let mut s = [97, 204, 50, 136, 120, 113, 51, 203, 248, 42, 192, 170, 151, 56, 131, 67, 57, 255, 159, 231, 171, 83, 219, 95, 193, 198, 252, 143, 119, 127, 194, 184, 220, 197, 216, 197, 65, 2, 170, 219, 45, 249, 171, 141, 15, 62, 219, 30, 183, 98, 47, 211, 25, 126, 27, 30, 217, 212, 220, 84, 14, 201, 200, 13];
        assert!(signed("0.0.0", b"MZ", &s));
        assert!(!signed("0.0.1", b"MZ", &s));
        assert!(!signed("0.0.0", b"MY", &s));
        assert!(!signed("0.0.0", b"MZ", b""));
        s[40] ^= 1;
        assert!(!signed("0.0.0", b"MZ", &s));
    }

    #[test]
    fn swapping() {
        let dir = std::env::temp_dir().join(format!("aqualite-update-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (exe, fresh) = (dir.join("a.exe"), dir.join("a.new"));
        fs::write(&exe, "one").unwrap();
        assert!(swap(&exe, &fresh).is_err()); // nothing downloaded: the program must still be there
        assert_eq!(fs::read_to_string(&exe).unwrap(), "one");
        for v in ["two", "three"] {
            fs::write(&fresh, v).unwrap();
            swap(&exe, &fresh).unwrap();
            assert_eq!(fs::read_to_string(&exe).unwrap(), v);
        }
        ["a.new", "a.new12", "a.news", "a.new1x", "b.new12"].iter().for_each(|f| fs::write(dir.join(f), "").unwrap());
        let mut left = unfinished(&exe);
        left.sort();
        assert_eq!(left, [dir.join("a.new"), dir.join("a.new12")]);
        fs::remove_dir_all(dir).unwrap();
    }
}
