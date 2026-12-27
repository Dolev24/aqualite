//! Chrome extensions: fetching one from the Chrome Web Store, unpacking it and reading its manifest.
//! WebView2 runs them; this module only prepares the folder it loads them from.
use crate::store::host;
use serde_json::Value;
use std::{fs, path::{Component, Path, PathBuf}, sync::Mutex};
use windows::{Win32::System::Com::Urlmon::URLDownloadToFileW, core::HSTRING};

/// An extension the user has installed.
#[derive(Clone, PartialEq, Debug)]
pub struct Installed {
    pub id: String,
    pub name: String,
    pub dir: PathBuf,
    pub on: bool,
}

/// An extension that is unpacked and waiting for the user to say yes.
pub struct Offer {
    pub dir: PathBuf,
    pub name: String,
    /// What it asks to be allowed to do, in words.
    pub wants: String,
}

/// Filled by the download thread, emptied by the window when it is told to look.
pub static OFFERS: Mutex<Vec<Result<Offer, String>>> = Mutex::new(Vec::new());

/// Folder our own copies live in. Folders the user picked themselves are never in here.
pub fn home(data: &Path) -> PathBuf {
    data.join("extensions")
}

/// The extension a page of the Chrome or Edge store is about.
pub fn store_id(url: &str) -> Option<&str> {
    let path = &url[..url.find(['?', '#']).unwrap_or(url.len())];
    let store = host(url) == "chromewebstore.google.com" || (host(url) == "chrome.google.com" && path.contains("/webstore/"));
    // the reviews and support pages have another part after the id
    let store = store || host(url) == "microsoftedge.microsoft.com" && path.contains("/addons/");
    let id = path.split_once("/detail/")?.1.split('/').find(|p| p.len() == 32 && p.bytes().all(|b| (b'a'..=b'p').contains(&b)))?;
    (store && url.starts_with("https://")).then_some(id)
}

/// The zip archive inside a .crx file.
/// shortcut: the signature is not checked, HTTPS from Google or Microsoft is what vouches for the file; check it
/// before ever accepting a .crx from anywhere else
fn zip_part(crx: &[u8]) -> Option<&[u8]> {
    let word = |at: usize| crx.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    if crx.get(..4)? != b"Cr24" || word(4)? != 3 {
        return None;
    }
    crx.get(word(8)?.checked_add(12)?..).filter(|z| z.starts_with(b"PK"))
}

/// Where a store hands out extensions; `what` is "redirect" for the file or "updatecheck" for its version.
fn store_url(edge: bool, what: &str, id: &str, engine_version: &str) -> String {
    let at = if edge { "https://edge.microsoft.com/extensionwebstorebase/v1/crx" } else { "https://clients2.google.com/service/update2/crx" };
    format!("{at}?response={what}&prodversion={engine_version}&acceptformat=crx3&x=id%3D{id}%26v%3D0.0.0.1%26uc")
}

/// Whether the copy in this folder came from the Edge store.
pub fn from_edge(dir: &Path) -> bool {
    json(dir.join("manifest.json")).is_some_and(|m| m["update_url"].as_str().is_some_and(|u| host(u) == "edge.microsoft.com"))
}

/// The version in a store's answer: <updatecheck status="ok" ... version="1.2.3"/>.
fn offered(answer: &str) -> Option<&str> {
    let tag = answer.split_once("<updatecheck ")?.1.split('>').next()?;
    tag.split_once(" version=\"")?.1.split('"').next()
}

fn newer(a: &str, than: &str) -> bool {
    let parts = |v: &str| { let mut p: Vec<u32> = v.split('.').map(|n| n.parse().unwrap_or(0)).collect(); p.resize(4, 0); p };
    parts(a) > parts(than)
}

/// Copies of ours that have a newer version in their store: fetched, and whether they want no more than before.
pub fn updates(data: &Path, ids: Vec<String>, engine_version: &str) -> Vec<(Offer, bool)> {
    ids.into_iter().filter_map(|id| {
        let dir = home(data).join(&id);
        let edge = from_edge(&dir);
        let answer = crate::update::fetch(&store_url(edge, "updatecheck", &id, engine_version), 30)?;
        if !newer(offered(&String::from_utf8_lossy(&answer))?, &version(&dir)?) {
            return None;
        }
        let new = fetch(data, &id, engine_version, edge).ok()?;
        let same = inspect(&dir).is_ok_and(|old| old.wants == new.wants);
        Some((new, same))
    }).collect()
}

/// Download and unpack from a store. Slow, so not for the window's own thread.
pub fn fetch(data: &Path, id: &str, engine_version: &str, edge: bool) -> Result<Offer, String> {
    let home = home(data);
    let (dir, file) = (home.join(format!("{id}.new")), home.join(format!("{id}.tmp")));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let url = store_url(edge, "redirect", id, engine_version);
    let got = unsafe { URLDownloadToFileW(None, &HSTRING::from(url), &HSTRING::from(file.as_path()), 0, None) };
    let crx = got.ok().and_then(|_| fs::read(&file).ok()).unwrap_or_default();
    let zip = zip_part(&crx).ok_or("The store did not offer this extension for download.")?;
    fs::write(&file, zip).map_err(|e| e.to_string())?;
    // Windows' own tar reads zip files and refuses paths that point outside the folder
    let ok = crate::system::tool("tar.exe").arg("-xf").arg(&file).arg("-C").arg(&dir).status();
    let _ = fs::remove_file(&file);
    if !ok.is_ok_and(|s| s.success()) {
        let _ = fs::remove_dir_all(&dir);
        return Err("The extension could not be unpacked.".into());
    }
    // the store's own signature folder: WebView2 rejects names that start with an underscore
    let _ = fs::remove_dir_all(dir.join("_metadata"));
    inspect(&dir).inspect_err(|_| drop(fs::remove_dir_all(&dir)))
}

fn json(path: PathBuf) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// Read an unpacked extension's manifest.
pub fn inspect(dir: &Path) -> Result<Offer, String> {
    offer(dir, &json(dir.join("manifest.json")).unwrap_or_default())
}

fn offer(dir: &Path, m: &Value) -> Result<Offer, String> {
    if m.is_null() {
        return Err("This folder has no readable manifest.json, so it isn't an extension.".into());
    }
    let name = name(dir, m);
    if m["theme"].is_object() {
        return Err(format!("\"{name}\" is a Chrome theme. Aqualite can only add extensions."));
    }
    if m["manifest_version"] != 3 {
        return Err(format!("\"{name}\" uses the old extension format (Manifest V2), which Chromium no longer runs."));
    }
    Ok(Offer { dir: dir.into(), name, wants: wants(m) })
}

fn name(dir: &Path, m: &Value) -> String {
    let raw = m["name"].as_str().unwrap_or("Unnamed extension");
    let translated = raw.strip_prefix("__MSG_").and_then(|k| k.strip_suffix("__")).and_then(|key| {
        // only a name such as "pt_BR": a path could lead to another computer
        let locale = m["default_locale"].as_str().filter(|l| l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))?;
        let all = json(dir.join("_locales").join(locale).join("messages.json"))?;
        let (_, entry) = all.as_object()?.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))?;
        Some(entry["message"].as_str()?.to_string())
    });
    translated.unwrap_or_else(|| raw.into()).chars().filter(|c| !c.is_control()).take(80).collect()
}

/// Chrome doesn't warn about these either.
const HARMLESS: &[&str] = &["activeTab", "alarms", "contextMenus", "declarativeNetRequest", "declarativeNetRequestWithHostAccess", "idle", "offscreen", "scripting", "sidePanel", "storage", "unlimitedStorage"];

const MEANS: &[(&str, &str)] = &[
    ("tabs", "See the addresses of your open tabs"),
    ("webNavigation", "See which pages you visit"),
    ("history", "Read and change your history"),
    ("cookies", "Read and change cookies of the sites it can reach"),
    ("downloads", "Manage your downloads"),
    ("notifications", "Show notifications"),
    ("clipboardRead", "Read what you copy"),
    ("clipboardWrite", "Change what you copied"),
    ("geolocation", "Know where you are"),
    ("nativeMessaging", "Talk to programs on this PC"),
    ("management", "Manage your other extensions"),
    ("privacy", "Change privacy settings"),
    ("proxy", "Send your traffic through another server"),
    ("debugger", "Take full control of pages"),
    ("userScripts", "Run scripts that you or others give it"),
];

fn wants(m: &Value) -> String {
    let list = |v: &Value| v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>();
    let mut sites = list(&m["host_permissions"]);
    for script in m["content_scripts"].as_array().into_iter().flatten() {
        sites.extend(list(&script["matches"]));
    }
    let mut uses = list(&m["permissions"]);
    uses.dedup();
    let every = |s: &String| s == "<all_urls>" || s.split_once("://").is_some_and(|(_, r)| r.starts_with("*/"));
    let mut out = String::new();
    if sites.iter().any(every) {
        out += "- Read and change everything on every website you visit\n";
    } else if !sites.is_empty() {
        sites.sort();
        sites.dedup();
        let more = sites.len().saturating_sub(8);
        sites.truncate(8);
        out += &format!("- Read and change your data on: {}{}\n", sites.join(", "), if more > 0 { format!(" and {more} more") } else { String::new() });
    }
    let (plain, other): (Vec<_>, Vec<_>) = uses.iter().filter(|u| !HARMLESS.contains(&u.as_str())).partition(|u| MEANS.iter().any(|m| m.0 == *u));
    for u in plain {
        out += &format!("- {}\n", MEANS.iter().find(|m| m.0 == u).map_or("", |m| m.1));
    }
    if !other.is_empty() {
        out += &format!("- Use these browser features: {}\n", other.into_iter().map(String::as_str).collect::<Vec<_>>().join(", "));
    }
    if out.is_empty() { "- Nothing special\n".into() } else { out }
}

pub fn version(dir: &Path) -> Option<String> {
    json(dir.join("manifest.json"))?["version"].as_str().map(Into::into)
}

/// The page to show when the user opens the extension: its pop-up, or else its settings.
fn page_of(m: &Value) -> Option<String> {
    [&m["action"]["default_popup"], &m["options_ui"]["page"], &m["options_page"]]
        .into_iter()
        .filter_map(Value::as_str)
        .find(|p| !p.is_empty())
        .map(|p| p.trim_start_matches('/').to_string())
}

/// The page to show under its icon in the toolbar.
pub fn popup(dir: &Path) -> Option<String> {
    json(dir.join("manifest.json"))?["action"]["default_popup"].as_str().filter(|p| !p.is_empty()).map(|p| p.trim_start_matches('/').to_string())
}

/// What the list under the extensions button tells about one, for the page that is open.
#[derive(Default)]
pub struct Facts {
    /// The address of its settings inside the extension.
    pub options: Option<String>,
    /// It can see or change that page.
    pub used: bool,
}

pub fn facts(dir: &Path, url: &str) -> Facts {
    let m = json(dir.join("manifest.json")).unwrap_or_default();
    let page = |v: &Value| v.as_str().filter(|p| !p.is_empty()).map(|p| p.trim_start_matches('/').to_string());
    Facts { options: page(&m["options_ui"]["page"]).or(page(&m["options_page"])), used: uses(&m, url) }
}

/// Whether extensions run on a page at all: not on our own pages, on files, or in the stores.
pub fn runs_on(url: &str) -> bool {
    let store = match host(url) {
        "chromewebstore.google.com" => true,
        "chrome.google.com" => url.contains("/webstore"),
        "microsoftedge.microsoft.com" => url.contains("/addons"),
        _ => false,
    };
    (url.starts_with("https://") || url.starts_with("http://")) && !store
}

/// Whether it can see or change this page without being asked to: `activeTab` only counts after a click.
/// shortcut: `optional_host_permissions` count as not given, because WebView2 doesn't tell; look there when it does
fn uses(m: &Value, url: &str) -> bool {
    let has = |v: &Value, path: bool| v.as_array().into_iter().flatten().filter_map(Value::as_str).any(|p| fits(p, url, path));
    let words = |v: &Value| v.as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect::<Vec<_>>();
    let script = |s: &Value| {
        let globs = |v: &Value| words(v).iter().any(|g| glob(g.as_bytes(), url.as_bytes(), true));
        has(&s["matches"], true) && !has(&s["exclude_matches"], true) && !globs(&s["exclude_globs"]) && (words(&s["include_globs"]).is_empty() || globs(&s["include_globs"]))
    };
    // these two reach every site without naming any
    let everywhere = words(&m["permissions"]).iter().any(|p| p == "declarativeNetRequest" || p == "debugger");
    runs_on(url) && (everywhere || has(&m["host_permissions"], false) || m["content_scripts"].as_array().into_iter().flatten().any(script))
}

/// Whether a pattern such as `*://*.example.com/a/*` is about this address. Permissions leave out the `path`.
fn fits(pattern: &str, url: &str, path: bool) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else { return false };
    if pattern == "<all_urls>" {
        return true;
    }
    let Some((want, place)) = pattern.split_once("://") else { return false };
    let (want_host, want_path) = place.split_at(place.find('/').unwrap_or(place.len()));
    let rest = &rest[..rest.find('#').unwrap_or(rest.len())];
    let (at, at_path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    let name = host(url).to_ascii_lowercase();
    let port = at.rsplit_once('@').map_or(at, |x| x.1)[name.len()..].trim_start_matches(':');
    let port = if !port.is_empty() { port } else if scheme == "https" { "443" } else { "80" };
    // the colons inside [::1] are no port
    let (want_name, want_port) = match want_host.rsplit_once(':') {
        Some((n, p)) if !p.contains(']') => (n, p),
        _ => (want_host, "*"),
    };
    let want_name = want_name.to_ascii_lowercase();
    let same = match want_name.strip_prefix("*.") {
        Some(base) => name.strip_suffix(base).is_some_and(|sub| sub.is_empty() || sub.ends_with('.')),
        None => want_name == "*" || want_name == name,
    };
    (want == "*" || want == scheme) && same && (want_port == "*" || want_port == port) && (!path || glob(want_path.as_bytes(), if at_path.is_empty() { b"/" } else { at_path.as_bytes() }, false))
}

/// `*` is anything, and with `one` a `?` is any single letter.
fn glob(pattern: &[u8], text: &[u8], one: bool) -> bool {
    let (mut p, mut t, mut star) = (0, 0, None);
    while t < text.len() {
        if pattern.get(p) == Some(&b'*') {
            star = Some((p, t));
            p += 1;
        } else if pattern.get(p).is_some_and(|c| *c == text[t] || one && *c == b'?') {
            (p, t) = (p + 1, t + 1);
        } else if let Some((sp, st)) = star {
            star = Some((sp, st + 1));
            (p, t) = (sp + 1, st + 1);
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == b'*')
}

/// The files with an extension's icon, the best one for this many pixels first. Each is only read when it is asked for.
pub fn icons(dir: &Path, size: u32) -> impl Iterator<Item = Vec<u8>> {
    let m = json(dir.join("manifest.json")).unwrap_or_default();
    icon_names(&m, size).into_iter().filter_map(move |name| fs::read(inside(dir, &name)?).ok())
}

/// The smallest that is large enough, then the next larger ones, then the largest of those that are too small.
fn icon_names(m: &Value, size: u32) -> Vec<String> {
    let mut out = vec![];
    for from in [&m["icons"], &m["action"]["default_icon"]] {
        let mut all: Vec<(u32, &str)> = from.as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.parse().ok()?, v.as_str()?))).collect();
        all.sort_by_key(|(n, _)| if *n >= size { (0, *n) } else { (1, u32::MAX - n) });
        out.extend(all.into_iter().map(|x| x.1).chain(from.as_str()).map(String::from));
    }
    out.truncate(8); // a manifest can name thousands
    out
}

/// A file of an extension that its manifest names. That can say anything, so nothing outside the folder is touched, not
/// even to look whether it is there: a link or a path could lead to another computer.
fn inside(dir: &Path, name: &str) -> Option<PathBuf> {
    let mut at = dir.to_path_buf();
    for part in Path::new(name.trim_start_matches('/')).components() {
        match part {
            Component::Normal(p) => at.push(p),
            Component::CurDir => continue,
            _ => return None,
        }
        if fs::symlink_metadata(&at).ok()?.is_symlink() {
            return None;
        }
    }
    fs::symlink_metadata(&at).is_ok_and(|f| f.is_file() && f.len() <= 1_000_000).then_some(at)
}

/// For the list of extensions: what it can do or why it doesn't work, whether it has a page, and its version.
pub fn about(dir: &Path) -> (Result<Offer, String>, bool, String) {
    let m = json(dir.join("manifest.json")).unwrap_or_default();
    (offer(dir, &m), page_of(&m).is_some(), m["version"].as_str().unwrap_or_default().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_in_a_store() {
        let a = r#"<?xml version="1.0"?><gupdate protocol="2.0"><app status="ok"><updatecheck codebase="https://x/y.crx" version="2026.12.1" status="ok"/></app></gupdate>"#;
        assert_eq!(offered(a), Some("2026.12.1"));
        assert_eq!(offered(r#"<gupdate version="9"><updatecheck status="noupdate"/></gupdate>"#), None);
        assert!(newer("1.10", "1.9.9") && !newer("1.2", "1.2.0") && !newer("1.2", "1.3") && newer("2", "1.99.99.99"));
        let id = "cimighlppcgcoapaliogpjjdehbnofhn";
        assert_eq!(store_id(&format!("https://microsoftedge.microsoft.com/addons/detail/ublock/{id}")), Some(id));
    }

    #[test]
    fn store_pages() {
        let id = "ddkjiahejlhfcafbddmgiahcphecmpfh";
        assert_eq!(store_id(&format!("https://chromewebstore.google.com/detail/ublock-origin-lite/{id}?hl=en")), Some(id));
        assert_eq!(store_id(&format!("https://chrome.google.com/webstore/detail/x/{id}")), Some(id));
        assert_eq!(store_id(&format!("https://chromewebstore.google.com/detail/x/{id}/reviews")), Some(id));
        assert_eq!(store_id(&format!("https://evil.com/detail/x/{id}")), None);
        assert_eq!(store_id(&format!("http://chromewebstore.google.com/detail/x/{id}")), None);
        assert_eq!(store_id("https://chromewebstore.google.com/category/extensions"), None);
    }

    #[test]
    fn plain_words() {
        let said = wants(&serde_json::json!({"permissions": ["storage", "tabs", "somethingNew"]}));
        assert_eq!(said, "- See the addresses of your open tabs\n- Use these browser features: somethingNew\n");
        assert_eq!(wants(&serde_json::json!({"permissions": ["storage"]})), "- Nothing special\n");
    }

    #[test]
    fn crx_header() {
        let mut f = b"Cr24\x03\0\0\0\x02\0\0\0hhPK\x03\x04".to_vec();
        assert_eq!(zip_part(&f), Some(&b"PK\x03\x04"[..]));
        f[8] = 0xff;
        f[11] = 0xff;
        assert_eq!(zip_part(&f), None);
        assert_eq!(zip_part(b"<html>"), None);
        assert_eq!(zip_part(b""), None);
    }

    #[test]
    fn icon_sizes() {
        let m = serde_json::json!({"icons": {"128": "c", "16": "a", "48": "b", "x": "no", "32": 5}, "action": {"default_icon": {"19": "d", "38": "e"}}});
        assert_eq!(icon_names(&m, 18), ["b", "c", "a", "d", "e"]);
        assert_eq!(icon_names(&m, 16)[0], "a");
        assert_eq!(icon_names(&m, 300)[..3], ["c", "b", "a"]);
        assert_eq!(icon_names(&serde_json::json!({"action": {"default_icon": "one.png"}}), 16), ["one.png"]);
        assert!(icon_names(&serde_json::json!({"icons": ["a"], "action": {"default_icon": 7}}), 16).is_empty() && icon_names(&Value::Null, 16).is_empty());
    }

    #[test]
    fn icons_stay_inside() {
        let home = std::env::temp_dir().join(format!("aqualite-icons-{}", std::process::id()));
        let dir = home.join("ext");
        fs::create_dir_all(dir.join("img")).unwrap();
        fs::create_dir_all(home.join("secret")).unwrap();
        fs::write(dir.join("img/a.png"), "good").unwrap();
        fs::write(home.join("secret/s.png"), "secret").unwrap();
        fs::write(dir.join("big.png"), vec![0; 1_000_001]).unwrap();
        for name in ["img/a.png", "/img/a.png", "./img/a.png", "img\\a.png"] {
            assert_eq!(inside(&dir, name).and_then(|f| fs::read(f).ok()).as_deref(), Some(&b"good"[..]), "{name}");
        }
        let whole = home.join("secret/s.png").display().to_string();
        for name in ["../secret/s.png", "img/../../secret/s.png", "..\\secret\\s.png", &whole, "\\\\localhost\\c$\\s.png", "//localhost/c$/s.png", "C:s.png", "\\\\?\\C:\\s.png", "big.png", "img", "", "gone.png"] {
            assert_eq!(inside(&dir, name), None, "{name}");
        }
        // a junction, which needs no rights to make
        let made = crate::system::tool("cmd.exe").args(["/c", "mklink", "/J"]).arg(dir.join("way")).arg(home.join("secret")).output().unwrap();
        assert!(made.status.success() && dir.join("way/s.png").is_file());
        assert_eq!(inside(&dir, "way/s.png"), None);
        fs::write(dir.join("manifest.json"), r#"{"icons":{"16":"gone.png","32":"../secret/s.png","48":"img/a.png"}}"#).unwrap();
        assert_eq!(icons(&dir, 16).collect::<Vec<_>>(), [b"good"]);
        fs::remove_dir(dir.join("way")).unwrap(); // only the junction
        fs::remove_dir_all(&home).unwrap();
        assert_eq!(icons(&dir, 16).count(), 0);
    }

    #[test]
    fn sites_of_an_extension() {
        let on = |p: &str, url: &str| fits(p, url, true);
        for url in ["https://x.com/", "http://a.x.com/b?c#d", "https://X.com", "https://me@x.com:8080/b"] {
            assert!(on("<all_urls>", url) && on("*://*/*", url) && on("*://*.x.com/*", url), "{url}");
        }
        assert!(!on("*://*.x.com/*", "https://ax.com/") && !on("*://x.com/*", "https://a.x.com/") && !on("*://*.x.com/*", "https://x.com.evil.org/") && !on("*://x.com/*", "https://evil.org/?u=https://x.com/"));
        assert!(!on("http://x.com/*", "https://x.com/") && on("https://x.com/*", "https://x.com/?a"));
        assert!(on("*://x.com/a/*", "https://x.com/a/b") && !on("*://x.com/a/*", "https://x.com/b") && fits("*://x.com/a/*", "https://x.com/b", false));
        assert!(on("*://x.com/*.html?a=*", "https://x.com/i.html?a=1") && !on("*://x.com/a?c", "https://x.com/abc") && !on("*://x.com/a", "https://x.com/a/b") && on("*://x.com/a", "https://x.com/a#b"));
        assert!(on("http://localhost:80/*", "http://localhost/") && !on("http://localhost:81/*", "http://localhost/") && on("http://localhost/*", "http://localhost:81/") && on("http://localhost:*/*", "http://localhost:81/"));
        assert!(on("http://[::1]/*", "http://[::1]:81/a") && !on("", "https://x.com/") && !on("x.com", "https://x.com/") && !on("*://x.com/*", "about:blank") && on("*://*/*", "https://é.com/é"));

        let x = |m: Value, url: &str| uses(&m, url);
        let j = |s: &str| serde_json::from_str::<Value>(s).unwrap();
        let all = r#"{"host_permissions":["<all_urls>"],"content_scripts":[{"matches":["*://x.com/*"],"exclude_matches":["*://x.com/no/*"]}]}"#;
        assert!(x(j(all), "https://x.com/no/1") && x(j(all), "https://y.com/"));
        for url in ["", "about:blank", "file:///C:/a.html", "chrome-extension://abc/p.html", "https://chromewebstore.google.com/detail/x", "https://microsoftedge.microsoft.com/addons/x"] {
            assert!(!x(j(all), url), "{url}");
        }
        let script = j(r#"{"content_scripts":[{"matches":["*://x.com/*"],"exclude_matches":["*://x.com/no/*"],"exclude_globs":["*secret?"]},{"matches":["*://y.com/*"],"include_globs":["*go*"]}]}"#);
        for (url, is) in [("https://x.com/", true), ("https://x.com/no/1", false), ("https://x.com/secret1", false), ("https://x.com/secret", true), ("https://y.com/", false), ("https://y.com/go", true)] {
            assert_eq!(uses(&script, url), is, "{url}");
        }
        assert!(!x(j(r#"{"permissions":["activeTab","scripting","storage"],"optional_host_permissions":["<all_urls>"]}"#), "https://x.com/"));
        assert!(x(j(r#"{"permissions":["declarativeNetRequest"]}"#), "https://x.com/") && !x(Value::Null, "https://x.com/") && !x(j(r#"{"host_permissions":7,"content_scripts":{}}"#), "https://x.com/"));
    }

    #[test]
    fn manifests() {
        let dir = std::env::temp_dir().join(format!("aqualite-ext-{}", std::process::id()));
        fs::create_dir_all(dir.join("_locales/en")).unwrap();
        let put = |s: &str| fs::write(dir.join("manifest.json"), s).unwrap();
        fs::write(dir.join("_locales/en/messages.json"), r#"{"AppName":{"message":"Real name"}}"#).unwrap();
        put(r#"{"manifest_version":3,"name":"__MSG_appname__","default_locale":"en","permissions":["storage"],
            "content_scripts":[{"matches":["*://*/*"]}],"action":{"default_popup":"/p.html"}}"#);
        let f = facts(&dir, "https://x.com/");
        assert!(popup(&dir).is_some_and(|p| p == "p.html") && f.used && f.options.is_none());
        let o = inspect(&dir).ok().unwrap();
        assert_eq!(o.name, "Real name");
        assert!(o.wants == "- Read and change everything on every website you visit\n");
        assert!(matches!(about(&dir), (Ok(o), true, v) if o.name == "Real name" && v.is_empty()));
        put(r#"{"manifest_version":3,"name":"__MSG_appname__","default_locale":"../_locales/en"}"#);
        assert_eq!(inspect(&dir).ok().unwrap().name, "__MSG_appname__");
        put(r#"{"manifest_version":3,"name":"Set","options_page":"/o.html"}"#);
        let f = facts(&dir, "https://x.com/");
        assert!(popup(&dir).is_none() && !f.used && f.options.as_deref() == Some("o.html"));
        put(r#"{"manifest_version":2,"name":"Old","version":"1.2"}"#);
        assert!(inspect(&dir).is_err_and(|e| e.contains("Old")));
        assert!(matches!(about(&dir), (Err(_), false, v) if v == "1.2"));
        put(r#"{"manifest_version":3,"name":"Pink","theme":{}}"#);
        assert!(inspect(&dir).is_err_and(|e| e.contains("theme")));
        fs::remove_dir_all(&dir).unwrap();
        assert!(inspect(&dir).is_err());
    }
}
