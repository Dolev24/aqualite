//! Passwords from a CSV file that another browser made. WebView2 has no call to add them, so they go straight into its own
//! list, which it only leaves open to others while it isn't running. Until the next start they wait here, encrypted.
use base64::prelude::*;
use serde_json::Value;
use std::{ffi::{CString, c_char, c_int, c_void}, fs, path::Path, ptr::{null, null_mut}, slice::from_raw_parts};
use windows::{Win32::{Foundation::*, Security::Cryptography::*}, core::PCWSTR};

/// Page, site, user name, password.
type Login = [String; 4];

const WAITING: &str = "passwords-in.dat";
/// The newest list of the engine that this was tried with. It says itself from which version on it can be understood.
const VERSION: i64 = 43;

/// The passwords in the text of a CSV file, and how many rows are not for a website. `None` when it isn't such a file.
fn read(text: &str) -> Option<(Vec<Login>, usize)> {
    let mut rows = table(text.trim_start_matches('\u{feff}')).into_iter();
    let head: Vec<String> = rows.next()?.iter().map(|h| h.trim().to_lowercase()).collect();
    let find = |names: &[&str]| head.iter().position(|h| names.contains(&h.as_str()));
    let (url, user, word) = (find(&["url", "login_uri", "website"])?, find(&["username", "login_username"])?, find(&["password", "login_password"])?);
    let realm = find(&["httprealm"]); // Firefox: for the sign-in box of the browser, not for a page
    let (mut out, mut left) = (vec![], 0);
    for r in rows {
        let cell = |i: usize| r.get(i).map_or("", String::as_str);
        match site(cell(url)).filter(|_| !cell(word).is_empty() && realm.is_none_or(|i| cell(i).is_empty())) {
            Some((page, site)) => out.push([page, site, cell(user).into(), cell(word).into()]),
            None => left += 1,
        }
    }
    Some((out, left))
}

/// Rows and cells of a CSV file. Empty lines are left out.
fn table(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => cell.extend(chars.next()),
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            ',' if !quoted => row.push(std::mem::take(&mut cell)),
            '\r' if !quoted && chars.peek() == Some(&'\n') => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            c => cell.push(c),
        }
    }
    row.push(cell);
    rows.push(row);
    rows.retain(|r| r.iter().any(|c| !c.is_empty()));
    rows
}

/// The address of a page as the engine writes it, and of its site.
fn site(url: &str) -> Option<(String, String)> {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://").unwrap_or(("https", url));
    let scheme = scheme.to_ascii_lowercase();
    let usual = match scheme.as_str() {
        "https" => "443",
        "http" => "80",
        _ => return None,
    };
    let rest = &rest[..rest.find(['?', '#']).unwrap_or(rest.len())];
    let (auth, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let auth = auth.rsplit_once('@').map_or(auth, |a| a.1);
    let (host, port) = auth.rsplit_once(':').filter(|a| !a.1.ends_with(']')).unwrap_or((auth, ""));
    let host = if host.starts_with('[') { host.to_ascii_lowercase() } else { idna::domain_to_ascii(host).ok()? };
    if host.is_empty() || !host.chars().all(|c| c.is_ascii_alphanumeric() || "-._[]:".contains(c)) || !port.is_empty() && port.parse::<u16>().is_err() {
        return None;
    }
    let port = if port.is_empty() || port == usual { String::new() } else { format!(":{port}") };
    let site = format!("{scheme}://{host}{port}");
    Some((format!("{site}{}", if path.is_empty() { "/" } else { path }), site + "/"))
}

/// Read a file and keep what is in it for the next start. Returns how many passwords there are, and how many rows were left out.
pub fn import(dir: &Path, file: &Path) -> Result<(usize, usize), &'static str> {
    const NONE: &str = "No passwords found in this file. Choose a CSV file that a browser made with \"Export passwords\".";
    let text = String::from_utf8(fs::read(file).map_err(|_| "The file could not be read.")?).map_err(|_| "This file can't be used. Some letters in it would get lost. Export the passwords again, and don't save the file with another program.")?;
    let (new, left) = read(&text).filter(|r| !r.0.is_empty()).ok_or(NONE)?;
    let count = new.len();
    let mut all = waiting(dir).unwrap_or_default();
    all.extend(new);
    let keep = || {
        let data = protect(&serde_json::to_vec(&all).ok()?, true)?;
        let tmp = dir.join("passwords-in.tmp");
        fs::write(&tmp, data).and_then(|_| fs::rename(&tmp, dir.join(WAITING))).ok()
    };
    keep().ok_or("The passwords could not be kept. Nothing was added.")?;
    Ok((count, left))
}

fn waiting(dir: &Path) -> Option<Vec<Login>> {
    serde_json::from_slice(&protect(&fs::read(dir.join(WAITING)).ok()?, false)?).ok()
}

/// Also forget those that wait, when saved passwords are deleted.
pub fn forget(dir: &Path) {
    let _ = fs::remove_file(dir.join(WAITING));
}

/// Before the engine starts: give it the passwords that wait. Returns how many were new, and how many it had.
pub fn add_waiting(dir: &Path) -> Option<Result<(usize, usize), String>> {
    if !dir.join(WAITING).exists() {
        return None;
    }
    let engine = dir.join("web").join("EBWebView");
    let list = engine.join("Default").join("Login Data");
    if !list.exists() {
        return None; // the engine makes it at its first start
    }
    let done = waiting(dir).ok_or("the file with them is damaged".to_string()).and_then(|all| add(&list, &key(&engine).ok_or("the engine's key is missing")?, &all));
    if done.is_ok() {
        forget(dir);
    }
    Some(done)
}

fn add(list: &Path, key: &[u8], all: &[Login]) -> Result<(usize, usize), String> {
    let db = Db::open(list)?;
    db.run("BEGIN IMMEDIATE", &[])?; // dropping `db` before the end takes everything back
    let from = db.number("SELECT CAST(value AS INTEGER) FROM meta WHERE key='last_compatible_version'")?;
    let other = db.number("SELECT COUNT(*) FROM logins WHERE length(password_value)>0 AND substr(password_value,1,3)<>x'763130'")?;
    if !(1..=VERSION).contains(&from) || other > 0 {
        return Err("this version of the engine keeps them in a new way".into());
    }
    let now = ((crate::app::now() + 11_644_473_600) * 1_000_000).to_string(); // microseconds since 1601
    let mut new = 0;
    for [page, site, user, word] in all {
        let word = lock(key, word.as_bytes()).ok_or("they could not be encrypted")?;
        new += db.run("INSERT INTO logins (origin_url, action_url, username_element, username_value, password_element, password_value, submit_element, signon_realm,
                date_created, date_password_modified, blacklisted_by_user, scheme, password_type, times_used)
            SELECT ?1, '', '', ?2, '', ?3, '', ?4, CAST(?5 AS INTEGER), CAST(?5 AS INTEGER), 0, 0, 0, 0
            WHERE NOT EXISTS (SELECT 1 FROM logins WHERE signon_realm=?4 AND username_value=?2)",
            &[Is::Text(page), Is::Text(user), Is::Bytes(&word), Is::Text(site), Is::Text(&now)])?;
    }
    db.run("COMMIT", &[])?;
    Ok((new, all.len() - new))
}

// ---- encryption, as the engine does it ----

/// Encrypt for this Windows user, or the other way round.
fn protect(data: &[u8], on: bool) -> Option<Vec<u8>> {
    let data = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as _ };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if on {
            CryptProtectData(&data, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        } else {
            CryptUnprotectData(&data, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        }
        let got = from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(got)
    }
}

fn key(engine: &Path) -> Option<Vec<u8>> {
    let state: Value = serde_json::from_slice(&fs::read(engine.join("Local State")).ok()?).ok()?;
    let key = BASE64_STANDARD.decode(state["os_crypt"]["encrypted_key"].as_str()?).ok()?;
    protect(key.strip_prefix(b"DPAPI")?, false)
}

/// "v10", 12 random bytes, the text in AES-GCM and 16 bytes that prove it is whole.
fn lock(key: &[u8], text: &[u8]) -> Option<Vec<u8>> {
    let (mut nonce, mut tag, mut out, mut n) = ([0u8; 12], [0u8; 16], vec![0u8; text.len()], 0);
    unsafe {
        BCryptGenRandom(None, &mut nonce, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok().ok()?;
        let mut k = BCRYPT_KEY_HANDLE::default();
        BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut k, None, key, 0).ok().ok()?;
        let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
            pbNonce: nonce.as_mut_ptr(),
            cbNonce: 12,
            pbTag: tag.as_mut_ptr(),
            cbTag: 16,
            ..Default::default()
        };
        let done = BCryptEncrypt(k, Some(text), Some(&info as *const _ as _), None, Some(&mut out), &mut n, BCRYPT_FLAGS(0));
        let _ = BCryptDestroyKey(k);
        done.ok().ok()?;
    }
    Some([b"v10", &nonce[..], &out, &tag].concat())
}

// ---- the SQLite that comes with Windows ----

#[link(name = "winsqlite3", kind = "raw-dylib")]
unsafe extern "system" {
    fn sqlite3_open_v2(file: *const c_char, db: *mut *mut c_void, flags: c_int, vfs: *const c_char) -> c_int;
    fn sqlite3_busy_timeout(db: *mut c_void, ms: c_int) -> c_int;
    fn sqlite3_prepare_v2(db: *mut c_void, sql: *const c_char, len: c_int, out: *mut *mut c_void, tail: *mut *const c_char) -> c_int;
    fn sqlite3_bind_text(s: *mut c_void, at: c_int, text: *const c_char, len: c_int, free: isize) -> c_int;
    fn sqlite3_bind_blob(s: *mut c_void, at: c_int, data: *const c_void, len: c_int, free: isize) -> c_int;
    fn sqlite3_step(s: *mut c_void) -> c_int;
    fn sqlite3_column_int64(s: *mut c_void, at: c_int) -> i64;
    fn sqlite3_finalize(s: *mut c_void) -> c_int;
    fn sqlite3_changes(db: *mut c_void) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
}

enum Is<'a> {
    Text(&'a str),
    Bytes(&'a [u8]),
}

struct Db(*mut c_void);

impl Db {
    fn open(file: &Path) -> Result<Self, String> {
        let name = CString::new(file.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
        let mut db = Db(null_mut());
        let res = unsafe { sqlite3_open_v2(name.as_ptr(), &mut db.0, 2, null()) }; // to read and write, never to make a new one
        if res != 0 {
            return Err(format!("the engine's list can't be opened ({res})"));
        }
        // after a quick restart the engine of before may still be closing
        unsafe { sqlite3_busy_timeout(db.0, 3000) };
        Ok(db)
    }

    fn step<R>(&self, sql: &str, with: &[Is], read: impl FnOnce(*mut c_void) -> R) -> Result<R, String> {
        let mut s = null_mut();
        unsafe {
            let mut res = sqlite3_prepare_v2(self.0, sql.as_ptr() as _, sql.len() as c_int, &mut s, null_mut());
            for (i, w) in (1..).zip(with) {
                if res == 0 {
                    // -1: SQLite makes a copy
                    res = match w {
                        Is::Text(t) => sqlite3_bind_text(s, i, t.as_ptr() as _, t.len() as c_int, -1),
                        Is::Bytes(b) => sqlite3_bind_blob(s, i, b.as_ptr() as _, b.len() as c_int, -1),
                    };
                }
            }
            if res == 0 {
                res = sqlite3_step(s);
            }
            let out = read(s);
            sqlite3_finalize(s);
            match res {
                100 | 101 => Ok(out),
                5 | 6 => Err("another window still uses them. Close all windows, also private ones, and start again".into()),
                _ => Err(format!("the engine's list didn't take them ({res})")),
            }
        }
    }

    /// Returns how many rows it changed.
    fn run(&self, sql: &str, with: &[Is]) -> Result<usize, String> {
        self.step(sql, with, |_| unsafe { sqlite3_changes(self.0) } as usize)
    }

    fn number(&self, sql: &str) -> Result<i64, String> {
        self.step(sql, &[], |s| unsafe { sqlite3_column_int64(s, 0) })
    }
}

impl Drop for Db {
    fn drop(&mut self) {
        unsafe { sqlite3_close(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("aqualite-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn files_of_browsers() {
        let chrome = "\u{feff}name,url,username,password,note\r\nA,https://a.com/login?x=1,ann,\"p,\"\"1\"\"\nשלום \",\r\n\r\nApp,android://x@com.a/,ann,p,\r\nB,https://b.com,bob,,\r\n";
        assert_eq!(read(chrome), Some((vec![["https://a.com/login", "https://a.com/", "ann", "p,\"1\"\nשלום "].map(String::from)], 2)));
        let firefox = "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\"\n\"https://a.com\",\"ann\",\" p \",\"\",\"\"\n\"https://a.com\",\"ann\",\"p\",\"box\",\"\"";
        assert_eq!(read(firefox), Some((vec![["https://a.com/", "https://a.com/", "ann", " p "].map(String::from)], 1)));
        assert_eq!(read("Title,URL,Username,Password,Notes,OTPAuth\nA,https://a.com/,ann,p,,").unwrap().0.len(), 1);
        assert!(read("title,address\na,b").is_none() && read("").is_none());
    }

    #[test]
    fn sites() {
        let is = |u: &str| site(u).map(|s| s.1);
        assert_eq!(is("HTTPS://me:x@Shop.Example.com:443/a").as_deref(), Some("https://shop.example.com/"));
        assert_eq!(is("http://10.0.0.1:8080").as_deref(), Some("http://10.0.0.1:8080/"));
        assert_eq!(is("http://[::1]/a").as_deref(), Some("http://[::1]/"));
        assert_eq!(is("bücher.de").as_deref(), Some("https://xn--bcher-kva.de/"));
        assert!(is("").is_none() && is("ftp://a.com").is_none() && is("https://a b.com").is_none() && is("https://a.com:x").is_none());
    }

    #[test]
    fn waits_encrypted_and_goes_in_once() {
        let dir = own("passwords");
        let file = dir.join("a.csv");
        fs::write(&file, "url,username,password\nhttps://a.com,ann,made-up-1\nhttps://a.com,bob,made-up-2").unwrap();
        assert_eq!(import(&dir, &file), Ok((2, 0)));
        assert_eq!(import(&dir, &file), Ok((2, 0)));
        assert!(!fs::read(dir.join(WAITING)).unwrap().windows(7).any(|w| w == b"made-up"));
        assert!(add_waiting(&dir).is_none(), "no list of the engine yet");
        let all = waiting(&dir).unwrap();
        assert_eq!(all.len(), 4);

        let list = dir.join("Login Data");
        fs::write(&list, "").unwrap();
        let db = Db::open(&list).unwrap();
        db.run("CREATE TABLE meta(key, value)", &[]).unwrap();
        db.run("INSERT INTO meta VALUES('last_compatible_version', '40')", &[]).unwrap();
        db.run("CREATE TABLE logins(origin_url, action_url, username_element, username_value, password_element, password_value BLOB, submit_element, signon_realm,
            date_created, date_password_modified, blacklisted_by_user, scheme, password_type, times_used)", &[]).unwrap();
        assert_eq!(add(&list, &[7; 32], &all), Ok((2, 2)));
        assert_eq!(add(&list, &[7; 32], &all), Ok((0, 4)));
        db.run("UPDATE meta SET value='44'", &[]).unwrap();
        assert!(add(&list, &[7; 32], &all).is_err());
        drop(db);
        fs::remove_dir_all(dir).unwrap();
    }
}
