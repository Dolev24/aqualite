//! Lighting: dark pages, and the sliders for all of them. Dark Reader's own code runs in the pages (`src/dark/engine.js`, made by `darkreader/build.mjs`). This
//! is what its background page does: it keeps the choices, in the same form, and tells each page which theme it gets and
//! which of the many fixes are for that website. What the sliders do to pages that keep their own colours, and vibrance
//! everywhere, needs none of that code: it is one filter over the page (`Prefs::cover`), and nothing while nothing is changed.
use crate::{store::{not_saved, read_file, save_file, unread}, frames::{push, push_others}, app::Ev, web::{Options, Page, Script, TOKEN, at_home, flag, is_panel, option, text}};
use serde_json::{Value, json};
use std::{cell::{Cell, RefCell}, collections::HashSet, path::{Path, PathBuf}, sync::LazyLock};
use webview2_com::{AddScriptToExecuteOnDocumentCreatedCompletedHandler, CallDevToolsProtocolMethodCompletedHandler, Microsoft::Web::WebView2::Win32::*};
use windows::core::*;

const ENGINE: &str = include_str!("dark/engine.js");
/// Websites that are dark by themselves.
const DARK_SITES: &str = include_str!("dark/dark-sites.config");
/// Major sites that natively honour prefers-color-scheme: dark; verified at load by a tiny light-guard.
const NATIVE_DARK: &[&str] = &["reddit.com", "x.com", "twitch.tv", "youtube.com", "github.com"];
/// Fast little guard for sites expected to be natively dark: wakes full Dark Reader only if the page renders light.
/// It takes `postMessage` before the page has a script, for itself and for the engine: the page could put its own there and read `KEY`.
const DARK_PROBE: &str = r#"(()=>{if(window!=top)return;const k=KEY,w=window.chrome?.webview,say=w?.postMessage.bind(w),chk=()=>{const s=getComputedStyle,lum=e=>{if(!e)return -1;const m=/rgba?\((\d+),\s*(\d+),\s*(\d+)(?:,\s*([\d.]+))?\)/.exec(s(e).backgroundColor);return !m||m[4]==='0'?-1:(+m[1]*299+ +m[2]*587+ +m[3]*114)/1000};const l=lum(document.body)>=0?lum(document.body):lum(document.documentElement);if(l>140)say?.(k+'{"t":"wake"}')};Object.defineProperty(window,Symbol.for(SLOT+'-post'),{value:say});if(document.readyState=='loading')addEventListener('DOMContentLoaded',()=>setTimeout(chk,60),{once:true});else setTimeout(chk,60)})()"#;

/// Begins every word from the engine. Unlike the way in, no page gets to see it.
pub static KEY: LazyLock<String> = LazyLock::new(|| format!("dark-{:016x} ", std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), 0)));

/// What a page looks like now.
#[derive(Default)]
pub struct Dark {
    on: Cell<bool>,
    /// Of the choices that it has.
    version: Cell<u32>,
    /// What lies over it, and what a new document gets of that before it draws anything.
    cover: RefCell<Cover>,
    kept: RefCell<Cover>,
    peek: Cell<bool>,
    /// 0: no script, 1: full Dark Reader engine, 2: tiny light-guard probe.
    mode: Cell<u8>,
    /// It has a dark theme of its own, so it is left alone.
    pub own: Cell<bool>,
    /// It has something to draw. A page that never had anything stands on the colour of the window instead of white.
    drawn: Cell<bool>,
    /// It has got a page of its own. Before that the engine shows white, whatever colour it was given.
    there: Cell<bool>,
    script: Script,
    cover_script: Script,
}

impl Dark {
    pub fn is_probe(&self) -> bool {
        self.mode.get() == 2
    }

    /// Update the registered script for an incoming navigation before the document is created.
    pub fn prepare(&self, wv: &ICoreWebView2, url: &str) {
        if !self.on.get() {
            return;
        }
        let want = desired_mode(url);
        self.own.set(want == 2);
        if self.mode.replace(want) != want {
            match want {
                0 => remove_slot(wv, &self.script),
                1 => set_slot(wv, &self.script, script()),
                _ => set_slot(wv, &self.script, probe_script()),
            }
        }
    }
}

// ---- addresses ----

/// An address in parts, as the page has it in `location`.
struct Url<'a> { all: &'a str, scheme: &'a str, host: &'a str, port: &'a str, path: &'a str }

impl<'a> Url<'a> {
    fn new(all: &'a str) -> Self {
        let (scheme, rest) = all.split_once(':').unwrap_or((all, ""));
        let rest = &rest[..rest.find(['?', '#']).unwrap_or(rest.len())];
        let Some(rest) = rest.strip_prefix("//") else { return Self { all, scheme, host: "", port: "", path: rest } };
        let (at, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let at = at.rsplit_once('@').map_or(at, |a| a.1);
        let (host, port) = at.rsplit_once(':').filter(|(_, p)| p.bytes().all(|b| b.is_ascii_digit())).unwrap_or((at, ""));
        Self { all, scheme, host, port, path }
    }

    /// What Dark Reader calls a website: "a.com:8080", or the path of a file.
    fn name(&self) -> String {
        match (self.host, self.port) {
            ("", _) if self.scheme == "file" => self.path.into(),
            ("", _) => format!("{}:", self.scheme),
            (h, "") => h.into(),
            (h, p) => format!("{h}:{p}"),
        }
    }
}

/// The end of a host that a line of the lists has to have in it to fit: "bbc.com" of "www.bbc.com". Saves most of the work.
fn tail<'a>(u: &Url<'a>) -> &'a str {
    u.host.rmatch_indices('.').nth(1).map_or(u.host, |(i, _)| &u.host[i + 1..])
}

fn may_fit(line: &str, tail: &str) -> bool {
    line.contains(tail) || line.contains('*')
}

/// The parts of a path that count: a slash at the end doesn't.
fn steps(path: &str) -> impl Iterator<Item = &str> + Clone {
    let path = path.strip_suffix('/').unwrap_or(path);
    path.split('/').take(if path.is_empty() { 0 } else { usize::MAX })
}

/// Whether an address fits one of Dark Reader's patterns, as `isURLMatched` in its utils/url.ts: "a.com", "*.a.com/b", "^a.com$", "/regex/".
fn fits(u: &Url, pattern: &str) -> bool {
    if pattern.len() > 2 && pattern.starts_with('/') && pattern.ends_with('/') {
        return regex::Regex::new(&pattern[1..pattern.len() - 1]).is_ok_and(|r| r.is_match(u.all));
    }
    if pattern.is_empty() {
        return false;
    }
    let (p, start) = pattern.strip_prefix('^').map_or((pattern, false), |p| (p, true));
    let (p, end) = p.strip_suffix('$').map_or((p, false), |p| (p, true));
    let (scheme, p) = p.split_once("://").filter(|(s, _)| !s.is_empty()).unwrap_or(("", p));
    let (at, path) = p.split_once('/').unwrap_or((p, ""));
    let (host, port) = at.rsplit_once(':').filter(|(h, _)| !h.starts_with('[') || h.ends_with(']')).unwrap_or((at, "*"));
    // most of them stop here
    let last = |h: &str| h.rsplit('.').next().map(str::to_owned);
    if host.rsplit('.').next() != Some("*") && last(host) != last(u.host) || port != "*" && port != u.port || !scheme.is_empty() && scheme != u.scheme {
        return false;
    }
    let (n, m) = (host.split('.').count(), u.host.split('.').count());
    let same = |a: &str, b: &str| a == "*" || a == b;
    if n > m || start && n != m || !host.rsplit('.').zip(u.host.rsplit('.')).all(|(a, b)| same(a, b)) {
        return false;
    }
    // "a.com" is also "www.a.com", but no other name in it
    if n >= 2 && !host.starts_with("*.") && (n + 1 < m || n + 1 == m && !u.host.starts_with("www.")) {
        return false;
    }
    let (want, have) = (steps(path), steps(u.path.strip_prefix('/').unwrap_or("")));
    let (n, m) = (want.clone().count(), have.clone().count());
    !(end && n != m) && n <= m && want.zip(have).all(|(a, b)| same(a, b))
}

fn pdf(u: &Url) -> bool {
    let known = [".wikimedia.org", ".wikipedia.org"].iter().any(|h| u.host.ends_with(h)) && u.path.rsplit('/').next().is_some_and(|f| f.contains(':'));
    u.path.ends_with(".pdf") && !known && !(u.host.ends_with(".dropbox.com") && u.path.starts_with("/s/")) && !u.path.rsplit('/').next().is_some_and(|f| f.contains('='))
}

/// Pages that Dark Reader stays away from too.
pub fn is_closed(url: &str) -> bool {
    let u = Url::new(url);
    !["http", "https", "file"].contains(&u.scheme) || u.host == "chromewebstore.google.com" || u.host == "microsoftedge.microsoft.com" && u.path.starts_with("/addons")
}

/// One of the lists, and where each entry begins, its addresses end, and it ends: a page can have dozens of frames that ask.
struct List(&'static str, LazyLock<Vec<[u32; 3]>>);

static DYNAMIC: List = List(include_str!("dark/dynamic-theme-fixes.config"), LazyLock::new(|| parts(DYNAMIC.0)));
static FILTER: List = List(include_str!("dark/inversion-fixes.config"), LazyLock::new(|| parts(FILTER.0)));
static STATIC: List = List(include_str!("dark/static-themes.config"), LazyLock::new(|| parts(STATIC.0)));
static HINTS: List = List(include_str!("dark/detector-hints.config"), LazyLock::new(|| parts(HINTS.0)));

fn parts(list: &str) -> Vec<[u32; 3]> {
    let (mut out, mut from, mut at, mut head) = (vec![], 0, 0, None);
    for line in list.split_inclusive('\n').chain(["=="]) {
        let t = line.trim();
        if t.len() >= 2 && t.bytes().all(|b| b == b'=') {
            out.push([from, head.take().unwrap_or(at), at]);
            from = at + line.len() as u32;
        } else if head.is_none() && !t.is_empty() && t.bytes().all(|b| b.is_ascii_uppercase() || b == b' ') {
            head = Some(at); // the first command: no more addresses
        }
        at += line.len() as u32;
    }
    out
}

impl List {
    /// The entries that are for this address, in the form of the list.
    fn entries(&self, u: &Url) -> String {
        let tail = tail(u);
        let text = |from: u32, to: u32| &self.0[from as usize..to as usize];
        self.1.iter().filter(|p| text(p[0], p[1]).lines().any(|l| may_fit(l, tail) && fits(u, l.trim()))).map(|p| format!("{}\n================================\n", text(p[0], p[2]))).collect()
    }
}

// ---- the sun ----

/// When the sun rises (or sets) that day, in hours of UTC. Err: it stays up (true) or down.
fn sun(rise: bool, latitude: f64, longitude: f64, day: f64) -> std::result::Result<f64, bool> {
    let turn = |v: f64, by: f64| if v > by { v - by } else if v < 0. { v + by } else { v };
    let hour = longitude / 15.;
    let t = day + ((if rise { 6. } else { 18. }) - hour) / 24.;
    let m = 0.9856 * t - 3.289;
    let l = turn(m + 1.916 * m.to_radians().sin() + 0.020 * (2. * m).to_radians().sin() + 282.634, 360.);
    let ra = turn((0.91764 * l.to_radians().tan()).atan().to_degrees(), 360.);
    let ra = (ra + (l / 90.).floor() * 90. - (ra / 90.).floor() * 90.) / 15.;
    let sin = 0.39782 * l.to_radians().sin();
    let cos = (90.83333333333333f64.to_radians().cos() - sin * latitude.to_radians().sin()) / (sin.asin().cos() * latitude.to_radians().cos());
    if cos.abs() > 1. {
        return Err(cos < 0.);
    }
    let h = cos.acos().to_degrees();
    let h = if rise { 360. - h } else { h } / 15.;
    Ok(turn(h + ra - 0.06571 * t - 6.622 - hour, 24.))
}

/// `now` in seconds since 1970.
fn night(latitude: f64, longitude: f64, now: u64) -> bool {
    let (days, hour) = (now / 86400, (now % 86400) as f64 / 3600.);
    // the day of the year, from 1
    let mut year = 1970;
    let mut first = 0;
    while let len = 365 + (year % 4 == 0 && year % 100 != 0 || year % 400 == 0) as u64 && first + len <= days {
        (year, first) = (year + 1, first + len);
    }
    let day = (days - first + 1) as f64;
    match (sun(true, latitude, longitude, day), sun(false, latitude, longitude, day)) {
        (Ok(rise), Ok(set)) => if rise < set { hour <= rise || set <= hour } else { set < hour && hour < rise },
        (a, b) => !matches!(a, Err(true)) && !matches!(b, Err(true)),
    }
}

/// "9:05" in minutes.
pub fn minutes(time: &str) -> u32 {
    let mut parts = time.split(':').map(|p| p.trim().parse().unwrap_or(0));
    parts.next().unwrap_or(0).min(23) * 60 + parts.next().unwrap_or(0).min(59)
}

/// Whether the time of day lies between the two, also past midnight.
fn within(from: u32, to: u32, now: u32) -> bool {
    if from > to { now >= from || now < to } else { (from..to).contains(&now) }
}

// ---- the choices ----

/// All of them but "on", which is `Setting::Darken`. Kept in dark.json, with the names that Dark Reader has for them.
pub struct Prefs {
    file: Option<PathBuf>,
    all: Value,
    /// Hosts where the fast probe saw a light background in this session.
    wake_hosts: HashSet<String>,
    /// Goes up when something changes.
    pub version: u32,
}

const LISTS: [&str; 2] = ["enabledFor", "disabledFor"];

thread_local!(static PREFS: RefCell<Prefs> = RefCell::new(Prefs { file: None, all: defaults(), wake_hosts: HashSet::new(), version: 0 }));

/// Nothing inside may call into WebView2.
pub fn with<R>(f: impl FnOnce(&mut Prefs) -> R) -> R {
    PREFS.with_borrow_mut(f)
}

fn plain() -> Value {
    json!({
        "mode": 1, "brightness": 100, "contrast": 100, "vibrance": 100, "grayscale": 0, "sepia": 0, "useFont": false, "fontFamily": "Segoe UI", "textStroke": 0,
        "engine": "dynamicTheme", "stylesheet": "", "darkSchemeBackgroundColor": "#181a1b", "darkSchemeTextColor": "#e8e6e3", "lightSchemeBackgroundColor": "#dcdad7",
        "lightSchemeTextColor": "#181a1b", "scrollbarColor": "", "selectionColor": "auto", "styleSystemControls": false, "lightColorScheme": "Default",
        "darkColorScheme": "Default", "immediateModify": false,
    })
}

fn defaults() -> Value {
    let filtered = |site: &str| {
        let mut theme = plain();
        theme["engine"] = "cssFilter".into();
        json!({ "url": [site], "theme": theme, "builtIn": true })
    };
    let own = ["*.officeapps.live.com", "*.sharepoint.com", "docs.google.com", "onedrive.live.com"].map(filtered);
    json!({
        "lighting": true, "theme": plain(), "customThemes": own,
        "enabledByDefault": true, "enabledFor": [], "disabledFor": [], "detectDarkTheme": true, "enableForPDF": true,
        "automation": { "enabled": false, "mode": "", "behavior": "OnOff" }, "time": { "activation": "18:00", "deactivation": "9:00" }, "location": { "latitude": null, "longitude": null },
    })
}

/// Fill in what a file from another version doesn't have, and what is of the wrong kind.
fn complete(have: &mut Value, all: Value) {
    match (have, all) {
        (Value::Object(have), Value::Object(all)) => for (k, v) in all {
            match have.get_mut(&k) {
                Some(h) => complete(h, v),
                None => drop(have.insert(k, v)),
            }
        },
        (Value::Null | Value::Number(_), Value::Null) => {}
        (have, all) => if std::mem::discriminant(have) != std::mem::discriminant(&all) { *have = all },
    }
}

impl Prefs {
    /// A private window reads them, but doesn't write down where the user has been.
    pub fn init(&mut self, dir: &Path, private: bool) {
        let file = dir.join("dark.json");
        let text = read_file(&file);
        let read = text.as_ref().and_then(|t| serde_json::from_str(t).ok());
        let old = read.is_none() && text.is_some(); // not when it only can't be read now
        self.all = read.unwrap_or_else(|| json!({}));
        let new = self.all["lighting"].is_null();
        self.repair();
        self.file = (!private).then_some(file);
        self.wake_hosts.clear();
        let mut on = false;
        if old {
            let read = |f: &str| read_file(&dir.join(f)).unwrap_or_default();
            let settings = read("settings.txt");
            // only single sites were dark: they need the switch now
            on = self.take_over(&settings, &read("sites.txt"));
            if on && !private {
                let rest: String = settings.lines().filter(|l| !l.starts_with("darken\t")).map(|l| format!("{l}\n")).collect();
                save_file(&dir.join("settings.txt"), &format!("{rest}darken\t1\n"));
            }
        }
        if new && self.is_tuned("") {
            // up to 0.6.11 the sliders did nothing while dark mode was off, and no page may look different by itself now
            on |= self.flag_at("automation/enabled") || read_file(&dir.join("settings.txt")).is_some_and(|t| t.lines().any(|l| l == "darken\t1"));
            self.all["lighting"] = on.into();
        }
    }

    fn repair(&mut self) {
        complete(&mut self.all, defaults());
        for c in self.all["customThemes"].as_array_mut().into_iter().flatten() {
            complete(c, json!({ "url": [], "theme": plain() }));
        }
    }

    /// What was chosen up to version 0.5.1. True if it has to be switched on for that.
    fn take_over(&mut self, settings: &str, sites: &str) -> bool {
        let get = |k: &str| settings.lines().filter_map(|l| l.split_once('\t')).find(|l| l.0 == k).and_then(|l| l.1.trim().parse::<usize>().ok()).unwrap_or(0);
        let level = |k| [100, 90, 80, 70, 60, 110, 120].get(get(k)).copied().unwrap_or(100);
        let had = |word: &str| sites.lines().filter_map(|l| l.split_once('\t')).filter(|l| l.1.split(' ').any(|w| w == word)).map(|l| l.0.to_string()).collect::<Vec<_>>();
        let (yes, no) = (had("dark"), had("notdark"));
        if yes.is_empty() && no.is_empty() && ["darken", "darkwhen", "brightness", "contrast", "warmth"].iter().all(|k| get(k) == 0) {
            return false;
        }
        let only = get("darken") == 0 && !yes.is_empty();
        let p = &mut self.all;
        (p["theme"]["brightness"], p["theme"]["contrast"]) = (level("brightness").into(), level("contrast").into());
        p["theme"]["sepia"] = [0, 15, 30, 50].get(get("warmth")).copied().unwrap_or(0).into();
        // only single sites were dark
        p["enabledByDefault"] = (!only).into();
        (p["enabledFor"], p["disabledFor"]) = (yes.into(), no.into());
        if get("darken") == 1 {
            let mode = ["", "system", "time"][get("darkwhen").min(2)];
            p["automation"] = json!({ "enabled": !mode.is_empty(), "mode": mode, "behavior": "OnOff" });
            p["time"] = json!({ "activation": "19:00", "deactivation": "7:00" });
        }
        self.save();
        only
    }

    fn save(&mut self) {
        self.version += 1;
        if let Some(f) = &self.file {
            if unread(f) {
                // what the user chose before is in there, and not in `all`: that counts, and this change doesn't
                not_saved(f);
                if let Some(all) = read_file(f).and_then(|t| serde_json::from_str(&t).ok()) {
                    self.all = all;
                    self.repair();
                }
            } else {
                save_file(f, &serde_json::to_string_pretty(&self.all).unwrap_or_default());
            }
        }
        push_others(|| Ev::Changed("dark.json".into()));
    }

    /// Put back what an undo kept, or how it all came but for the lists of websites. Hands back what it was.
    pub fn swap(&mut self, to: Option<Value>) -> Value {
        let new = to.unwrap_or_else(|| {
            let mut new = defaults();
            for list in LISTS {
                new[list] = self.all[list].clone();
            }
            new
        });
        let old = std::mem::replace(&mut self.all, new);
        self.save();
        old
    }

    /// Take the choices from a backup, and add its websites to the lists.
    pub fn restore(&mut self, from: &Path) {
        let mut other = Self { file: None, all: Value::Null, wake_hosts: HashSet::new(), version: 0 };
        other.init(from, true);
        for list in LISTS {
            let mut all = self.list(list);
            all.extend(other.list(list).into_iter().filter(|s| !self.list(list).contains(s)));
            other.all[list] = all.into();
        }
        self.all = other.all;
        self.save();
    }

    pub fn flag(&self, key: &str) -> bool {
        self.all[key] == true
    }

    pub fn flag_at(&self, path: &str) -> bool {
        self.get(path) == true
    }

    /// `key` can be "time/activation".
    pub fn get(&self, key: &str) -> &Value {
        self.all.pointer(&format!("/{key}")).unwrap_or(&Value::Null)
    }

    pub fn set(&mut self, key: &str, to: Value) {
        if let Some(v) = self.all.pointer_mut(&format!("/{key}")) {
            *v = to;
            self.repair();
            self.save();
        }
    }

    pub fn list(&self, key: &str) -> Vec<String> {
        self.all[key].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(Into::into)).collect()
    }

    fn in_list(&self, key: &str, u: &Url) -> bool {
        self.all[key].as_array().into_iter().flatten().any(|v| v.as_str().is_some_and(|p| fits(u, p)))
    }

    /// Which of the themes for single websites this one has.
    fn own_theme(&self, u: &Url) -> Option<usize> {
        self.all["customThemes"].as_array()?.iter().position(|c| c["url"].as_array().into_iter().flatten().any(|p| p.as_str().is_some_and(|p| fits(u, p))))
    }

    pub fn has_own_theme(&self, url: &str) -> bool {
        self.own_theme(&Url::new(url)).is_some()
    }

    pub fn theme(&self, url: &str) -> &Value {
        match self.own_theme(&Url::new(url)) {
            Some(i) => &self.all["customThemes"][i]["theme"],
            None => &self.all["theme"],
        }
    }

    /// Change the theme that this website has, which is that of all others unless it has its own.
    pub fn change_theme(&mut self, url: &str, key: &str, to: Value) {
        match self.own_theme(&Url::new(url)) {
            Some(i) => self.all["customThemes"][i]["theme"][key] = to,
            None => self.all["theme"][key] = to,
        }
        self.save();
    }

    /// "Only for this website", or not any more.
    pub fn switch_own_theme(&mut self, url: &str) {
        let u = Url::new(url);
        let theme = self.all["theme"].clone();
        let had = self.own_theme(&u).is_some();
        if let Some(all) = self.all["customThemes"].as_array_mut() {
            if had {
                all.retain(|c| !c["url"].as_array().into_iter().flatten().any(|p| p.as_str().is_some_and(|p| fits(&u, p))));
            } else {
                all.push(json!({ "url": [u.name()], "theme": theme }));
            }
        }
        self.save();
    }

    /// Whether the user lets this website be changed at all.
    pub fn allows(&self, url: &str) -> bool {
        let u = Url::new(url);
        !is_closed(url) && if pdf(&u) { self.flag("enableForPDF") } else { self.in_list("enabledFor", &u) || self.flag("enabledByDefault") && !self.in_list("disabledFor", &u) }
    }

    /// Whether this site is expected to render natively dark under prefers-color-scheme: dark
    /// so we can skip parsing the 142 KB Dark Reader engine and verify with a tiny light-guard.
    pub fn may_be_native_dark(&self, url: &str) -> bool {
        if !option(|o| o.dark) || !self.flag("detectDarkTheme") || at_home(url) {
            return false;
        }
        let u = Url::new(url);
        if u.scheme != "https" || u.host.is_empty() || pdf(&u) || self.in_list("enabledFor", &u) {
            return false;
        }
        let h = u.host.to_ascii_lowercase();
        if self.wake_hosts.contains(&h) {
            return false;
        }
        NATIVE_DARK.iter().any(|n| h == *n || h.strip_prefix("www.") == Some(*n))
    }

    fn mark_light(&mut self, url: &str) {
        self.wake_hosts.insert(Url::new(url).host.to_ascii_lowercase());
    }

    /// Whether it is to be darkened while dark mode is on. `own`: it was found to be dark by itself.
    pub fn takes(&self, url: &str, own: bool) -> bool {
        let u = Url::new(url);
        self.allows(url) && (pdf(&u) || self.in_list("enabledFor", &u) || !in_dark_sites(&u) && !(own && self.flag("detectDarkTheme")))
    }

    /// Whether a slider is not where it began, or there is another font: something that shows without dark mode too.
    pub fn is_tuned(&self, url: &str) -> bool {
        let t = self.theme(url);
        USUAL.iter().any(|(k, usual)| t[k].as_f64().is_some_and(|v| v != *usual)) || t["useFont"] == true
    }

    /// Dark mode was switched by hand: nothing else switches it from now on.
    pub fn by_hand(&mut self, on: bool) {
        if self.flag_at("automation/enabled") {
            self.set("automation/enabled", false.into());
        }
        if on {
            self.light();
        }
    }

    /// Somebody uses it, so it is on.
    pub fn light(&mut self) {
        if !self.flag("lighting") {
            self.set("lighting", true.into());
        }
    }

    /// What lies over a page. The sliders are done here where it keeps its own colours, and by the engine where that darkens it.
    /// `grey`: the setting for all websites. `theme`: another than what is chosen, while a slider moves.
    fn cover(&self, url: &str, dark: bool, grey: bool, theme: Option<&Value>) -> Cover {
        let grey = if grey { "grayscale(1) " } else { "" };
        let (mut page, mut above, mut words) = (grey.to_string(), grey.to_string(), String::new());
        if self.flag("lighting") && self.allows(url) {
            let t = theme.unwrap_or(self.theme(url));
            let level = |k: &str, filter: &str| {
                let (v, usual) = (t[k].as_f64().unwrap_or(0.), USUAL.iter().find(|u| u.0 == k).map_or(0., |u| u.1));
                if v == usual { String::new() } else { format!("{filter}({v}%) ") }
            };
            let vivid = level("vibrance", "saturate");
            let sliders = || format!("{}{}{}{}", level("brightness", "brightness"), level("contrast", "contrast"), level("grayscale", "grayscale"), level("sepia", "sepia"));
            above = format!("{vivid}{grey}");
            page = match t["engine"].as_str() {
                _ if !dark => format!("{vivid}{}{grey}", sliders()),
                // the engine has a filter there itself, and there can be only one
                Some("cssFilter") if !above.is_empty() => format!("{}{vivid}{}{grey}", if t["mode"] == 1 { "invert(1) hue-rotate(180deg) " } else { "" }, sliders()),
                Some("svgFilter") if !above.is_empty() => format!("url(#dark-reader-filter) {above}"),
                _ => above.clone(),
            };
            if !dark {
                above = page.clone();
                let (font, stroke) = (t["fontFamily"].as_str().filter(|_| t["useFont"] == true), t["textStroke"].as_f64().filter(|w| *w > 0.));
                let font = font.map_or(String::new(), |f| format!("font-family:{}!important;", Value::from(f)));
                let stroke = stroke.map_or(String::new(), |w| format!("-webkit-text-stroke:{w}px!important"));
                if !font.is_empty() || !stroke.is_empty() {
                    words = format!("*:not({ICONS}){{{font}{stroke}}}");
                }
            }
        }
        // dialogs, menus and a video on the whole screen are drawn above the page, where its filter doesn't reach
        let rule = |on: &str, f: &str| if f.is_empty() { String::new() } else { format!("{on}{{filter:{}!important}}", f.trim_end()) };
        [rule("html", &page) + &rule(":modal,:popover-open,:fullscreen", &above), words]
    }

    /// The button with the name of the website, as `toggleActiveTab` in Dark Reader.
    /// `dark`: whether that is about dark mode, or about the sliders only.
    pub fn switch_site(&mut self, url: &str, own: bool, dark: bool) {
        let u = Url::new(url);
        if pdf(&u) {
            return self.set("enableForPDF", (!self.flag("enableForPDF")).into());
        }
        let name = u.name();
        let by_hand = !self.flag("enabledByDefault") || dark && (in_dark_sites(&u) || own && self.flag("detectDarkTheme"));
        if by_hand || self.list("enabledFor").contains(&name) {
            self.switch_in("enabledFor", &name);
        }
        if !by_hand {
            self.switch_in("disabledFor", &name);
        }
        self.save();
    }

    /// Put a website in one of the lists, or take it out.
    fn switch_in(&mut self, key: &str, name: &str) {
        let mut l = self.list(key);
        let at = |n: &str| l.iter().position(|s| s == n);
        match at(name).or_else(|| at(name.strip_prefix("www.")?)) {
            Some(i) => drop(l.remove(i)),
            None => l.push(name.into()),
        }
        self.all[key] = l.into();
    }

    /// What the clock, the sun or Windows says. None: it is up to the switch.
    pub fn auto(&self, dark: bool, minute: u32, now: u64) -> Option<bool> {
        let a = &self.all["automation"];
        if a["enabled"] != true {
            return None;
        }
        let time = |k: &str| minutes(self.all["time"][k].as_str().unwrap_or(""));
        Some(match a["mode"].as_str() {
            Some("time") => within(time("activation"), time("deactivation"), minute),
            Some("system") => dark,
            Some("location") => match (self.all["location"]["latitude"].as_f64(), self.all["location"]["longitude"].as_f64()) {
                (Some(a), Some(b)) => night(a, b, now),
                _ => false,
            },
            _ => false,
        })
    }

    /// The answer to a page or frame at `url` in a tab that shows `tab`, as `getTabMessage` in Dark Reader's background/extension.ts.
    fn answer(&self, url: &str, tab: &str, own: bool) -> Value {
        if !self.takes(tab, own) {
            return json!({});
        }
        let (t, u) = (Url::new(tab), Url::new(url));
        let (theme, looks) = (self.theme(tab), self.flag("detectDarkTheme"));
        let list = match theme["engine"].as_str() {
            Some("cssFilter" | "svgFilter") => &FILTER,
            Some("staticTheme") => &STATIC,
            _ => &DYNAMIC,
        };
        json!({ "theme": theme, "fixes": list.entries(&u), "hints": looks.then(|| HINTS.entries(&u)), "detect": looks && !self.in_list("enabledFor", &t) && !pdf(&t), "pdf": self.flag("enableForPDF") })
    }
}

fn in_dark_sites(u: &Url) -> bool {
    let tail = tail(u);
    DARK_SITES.lines().any(|l| may_fit(l, tail) && fits(u, l.trim()))
}

/// The name of a website as Dark Reader writes it.
pub fn name_of(url: &str) -> String {
    let u = Url::new(url);
    if pdf(&u) { "PDF".into() } else { u.name() }
}

// ---- in the pages ----

fn slot() -> String {
    format!("dark-{}", *TOKEN)
}

fn script() -> String {
    format!("(()=>{{const run={};run({},{},{})}})()", ENGINE.split_once('\n').map_or("", |e| e.1).trim(), Value::from(KEY.as_str()), Value::from(slot()), with(|p| p.all["theme"]["mode"] == 1))
}

/// Plain dark colours, for the time that the engine needs to work out the right ones: half a second on a large page.
/// The engine takes them away when it has its own.
const BASE: &str = "((k,css)=>{if(window[k]||!document.adoptedStyleSheets)return;const s=new CSSStyleSheet;s.replaceSync(css);document.adoptedStyleSheets=[...document.adoptedStyleSheets,s];
Object.defineProperty(window,k,{configurable:true,value(){delete window[k];document.adoptedStyleSheets=[...document.adoptedStyleSheets].filter(x=>x!=s)}})})";

/// The engine for a page that is open already: dark in the next picture, and the engine starts behind that one.
/// What the page could get hold of by a `requestAnimationFrame` of its own is only `once`, which has no `KEY` in it.
fn at_once(url: &str, engine: &str) -> String {
    let base = with(|p| {
        let t = p.theme(url);
        let color = |k: &str| t[k].as_str().filter(|c| c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())).map(String::from);
        let (back, text) = (color("darkSchemeBackgroundColor")?, color("darkSchemeTextColor")?);
        (t["mode"] == 1 && t["engine"] == "dynamicTheme").then(|| format!("html,body,body :not(iframe){{background-color:{back}!important;border-color:#776e62!important;color:{text}!important}}"))
    });
    let Some(css) = base else { return engine.into() };
    format!("(()=>{{const k=Symbol.for('{slot}-base'),go=()=>{{{engine};if(!window[Symbol.for('{slot}')])window[k]?.()}};if(document.hidden)return go();{BASE}(k,{css});\
        let done;const once=()=>{{if(!done)done=1,go()}};requestAnimationFrame(()=>setTimeout(once));setTimeout(once,100)}})()", slot = slot(), css = Value::from(css))
}

fn probe_script() -> String {
    DARK_PROBE.replace("KEY", &Value::from(KEY.as_str()).to_string()).replace("SLOT", &Value::from(slot()).to_string())
}

fn desired_mode(url: &str) -> u8 {
    if url.is_empty() || !with(|p| p.takes(url, false)) {
        0
    } else if with(|p| p.may_be_native_dark(url)) {
        2
    } else {
        1
    }
}

fn remove_slot(wv: &ICoreWebView2, slot: &Script) {
    if let Some(old) = slot.replace(None) {
        let _ = unsafe { wv.RemoveScriptToExecuteOnDocumentCreated(&old) };
    }
}

fn set_slot(wv: &ICoreWebView2, slot: &Script, js: String) {
    let (wv2, slot) = (wv.clone(), slot.clone());
    let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, id| {
        if let Some(old) = slot.replace(Some(HSTRING::from(id))) {
            let _ = unsafe { wv2.RemoveScriptToExecuteOnDocumentCreated(&old) };
        }
        Ok(())
    }));
    let _ = unsafe { wv.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(js), &done) };
}

/// Hands an answer to the engine in a frame.
fn say(what: &Value) -> String {
    format!("window[Symbol.for('{}')]?.({what})", slot())
}

/// Styles for the page itself, and for the words in all its frames.
type Cover = [String; 2];

/// Where a slider changes nothing, and all that shows without the engine.
const USUAL: [(&str, f64); 6] = [("brightness", 100.), ("contrast", 100.), ("vibrance", 100.), ("sepia", 0.), ("grayscale", 0.), ("textStroke", 0.)];

/// Keep their font, as in Dark Reader's generators/text-style.ts: code, and letters that are pictures.
const ICONS: &str = r#"pre,pre *,:is(code,kbd,samp),:is(code,kbd,samp) *,[aria-hidden="true"],[class*="fa-"],.fa,.fab,.fad,.fal,.far,.fas,.fass,.fasr,.fat,.icofont,[style*="font-"],[class*="icon"],[class*="Icon"],[class*="symbol"],[class*="Symbol"],.glyphicon,mu,[class*="mu-"],.typcn,[class*="vjs-"]"#;

/// Sheets that no rule of the page forbids. The engine finds them by their key, and leaves them alone. Some pages put a list of
/// their own in place of all sheets while they load, so these come back then.
const COVER: &str = "((k,css)=>{let o=window[k];if(!o){if(!css.join(''))return;o={s:css.map(()=>new CSSStyleSheet),c:['',''],put(){const now=[...document.adoptedStyleSheets],to=[...now.filter(s=>!o.s.includes(s)),...o.s.filter((s,i)=>o.c[i])];
if(now.length!=to.length||now.some((s,i)=>s!=to[i]))document.adoptedStyleSheets=to}};Object.defineProperty(window,k,{value:o});document.addEventListener('DOMContentLoaded',o.put);addEventListener('load',o.put)}
if(window!=top)css[0]='';css.forEach((c,i)=>{if(c!=o.c[i])o.s[i].replaceSync(o.c[i]=c)});o.put()})";

fn put(cover: &Cover) -> String {
    format!("{COVER}(Symbol.for('{}-cover'),{})", slot(), json!(cover))
}

/// One word from the engine: the frame that asks, and how to answer it.
pub struct Asked {
    text: String,
    frame: Option<ICoreWebView2Frame2>,
}

impl Asked {
    /// None: it isn't one.
    pub fn read(word: &str, frame: Option<ICoreWebView2Frame2>) -> Option<Self> {
        Some(Self { text: word.strip_prefix(KEY.as_str())?.into(), frame })
    }
}

fn tell(wv: &ICoreWebView2, frame: &Option<ICoreWebView2Frame2>, what: &Value) {
    let js = HSTRING::from(say(what));
    let _ = unsafe {
        match frame {
            Some(f) => f.ExecuteScript(&js, None::<&ICoreWebView2ExecuteScriptCompletedHandler>),
            None => wv.ExecuteScript(&js, None::<&ICoreWebView2ExecuteScriptCompletedHandler>),
        }
    };
}

impl Page {
    /// Bring the page in line with the choices.
    pub fn darken(&self) {
        if is_panel(self.id) {
            return; // pop-ups of extensions keep their own colours
        }
        let d = &self.dark;
        let (on, version) = option(|o: &Options| (o.darken, o.dark_version));
        let (was, old) = (d.on.replace(on), d.version.replace(version));
        let url = self.address();
        let want = if on { desired_mode(&url) } else { 0 };
        let prev_mode = d.mode.get();
        if was != on || on && (old != version || prev_mode != want) {
            d.mode.set(want);
            if want == 2 {
                d.own.set(true);
            } else if prev_mode == 2 {
                d.own.set(false);
            }
            if want == 0 {
                if prev_mode == 1 || was && !on {
                    self.run_everywhere(&HSTRING::from(say(&json!({ "off": true }))), || None);
                }
                self.clear_script(&d.script);
            } else if want == 2 {
                if prev_mode == 1 {
                    self.run_everywhere(&HSTRING::from(say(&json!({ "off": true }))), || None);
                }
                self.keep_script(&d.script, probe_script());
            } else {
                let js = script();
                if !url.is_empty() && !is_closed(&url) {
                    let js = if prev_mode == 1 { format!("window[Symbol.for('{}')]?.()", slot()) } else { at_once(&url, &js) };
                    self.run_everywhere(&HSTRING::from(js), || None);
                }
                self.keep_script(&d.script, js);
            }
        }
        self.backdrop();
    }

    /// Lay over the page what belongs there. `theme`: only for as long as a slider moves.
    fn cover(&self, theme: Option<&Value>) {
        self.cover_at(&self.address(), theme);
    }

    fn cover_at(&self, url: &str, theme: Option<&Value>) {
        if is_panel(self.id) {
            return;
        }
        let d = &self.dark;
        let (dark, grey) = (self.is_dark(url), option(|o: &Options| o.grey));
        let new = with(|p| p.cover(if d.peek.get() { "" } else { url }, dark, grey, theme));
        if *d.cover.borrow() != new {
            self.run_everywhere(&HSTRING::from(put(&new)), || None);
            d.cover.replace(new.clone());
        }
        if theme.is_none() && !d.peek.get() && *d.kept.borrow() != new {
            self.keep_script(&d.cover_script, if new.concat().is_empty() { String::new() } else { put(&new) });
            d.kept.replace(new);
        }
    }

    /// A new document is there. It has what the one before had, which can be another website.
    /// Says whether it is the first one.
    pub fn new_document(&self) -> bool {
        if !self.dark.is_probe() {
            self.dark.own.set(false);
        }
        self.dark.cover.replace(self.dark.kept.borrow().clone());
        self.cover(None);
        self.watch();
        if !self.dark.drawn.get() {
            let id = self.id;
            call(&self.wv, w!("Runtime.evaluate"), json!({ "expression": "new Promise(r=>setTimeout(r,100))", "awaitPromise": true }), move |_| push(Ev::Recolour(id)));
        }
        !self.is_blank() && self.arrive()
    }

    /// On a busy PC the engine can lose the colour when another website takes over an empty page.
    pub fn recolour(&self) {
        if !self.dark.drawn.get() {
            self.stand_on(option(|o| o.bar) ^ 1); // the same colour again would do nothing
            self.backdrop();
        }
    }

    /// Report `Ev::Drawn` when it has drawn words or a picture: some websites, such as Kick, have only a colour first.
    pub fn watch(&self) {
        if self.dark.drawn.get() {
            return;
        }
        // what an opener writes counts at once: a frame, such as a file to print, is not a word or a picture
        const JS: &str = "new Promise(r=>{new PerformanceObserver(l=>l.getEntriesByName('first-contentful-paint')[0]&&r()).observe({type:'paint',buffered:true});\
            const some=()=>document.body?.firstChild&&r();if(location=='about:blank'){some();new MutationObserver(some).observe(document,{childList:true,subtree:true})}})";
        let (id, args) = (self.id, json!({ "expression": JS, "awaitPromise": true }));
        call(&self.wv, w!("Runtime.evaluate"), args, move |v| if v["result"].is_object() { push(Ev::Drawn(id)) }); // else it has gone on to another page
    }

    /// Nothing but what its opener writes into it.
    pub fn is_blank(&self) -> bool {
        matches!(&*self.address(), "" | "about:blank")
    }

    /// It can be shown.
    pub fn is_there(&self) -> bool {
        self.dark.there.get()
    }

    /// Says whether it wasn't there before.
    pub fn arrive(&self) -> bool {
        !self.dark.there.replace(true)
    }

    /// From now on a page without a colour of its own is white, as it expects.
    /// Says whether it couldn't be shown before.
    pub fn drawn(&self) -> bool {
        if !self.dark.drawn.replace(true) {
            self.backdrop();
        }
        self.arrive()
    }

    /// It has loaded: it draws within a moment, or has nothing to draw.
    pub fn settle(&self) {
        if self.dark.drawn.get() {
            return;
        }
        let id = self.id;
        if self.scripts_off() {
            return push(Ev::Drawn(id)); // no clock runs there
        }
        call(&self.wv, w!("Runtime.evaluate"), json!({ "expression": "new Promise(r=>setTimeout(r,150))", "awaitPromise": true }), move |v| if v["result"].is_object() { push(Ev::Drawn(id)) });
    }

    fn scripts_off(&self) -> bool {
        unsafe { self.wv.Settings() }.is_ok_and(|s| !flag(|b| unsafe { s.IsScriptEnabled(b) }))
    }

    /// Other colours for as long as a slider moves. The engine draws them when it gets to it, and leaves out what came in between.
    /// `engine`: whether it has something to do with this slider.
    pub fn darken_live(&self, theme: &Value, engine: bool) {
        if engine && self.dark.on.get() {
            self.run_everywhere(&HSTRING::from(say(&json!({ "live": theme }))), || None);
        }
        self.cover(Some(theme));
    }

    /// The website's own colours, for as long as somebody looks at them.
    pub fn peek(&self, on: bool) {
        if self.dark.peek.replace(on) == on {
            return;
        }
        self.run_everywhere(&HSTRING::from(say(&json!({ "peek": on }))), || None);
        self.backdrop();
    }

    fn address(&self) -> String {
        text(|p| unsafe { self.wv.Source(p) })
    }

    /// Back brought a page as it was: it may have missed something.
    pub fn darken_again(&self) {
        let url = self.address();
        if self.dark.on.get() {
            self.dark.prepare(&self.wv, &url);
        }
        let mode = if self.dark.on.get() { self.dark.mode.get() } else { 0 };
        if mode != 2 {
            self.dark.own.set(false);
        }
        self.run_everywhere(&HSTRING::from(if mode == 1 { script() } else { say(&json!({ "off": true })) }), || None);
        self.cover(None);
        self.run_everywhere(&HSTRING::from(put(&self.dark.cover.borrow())), || None);
    }

    /// Whether what is open here is darkened.
    pub fn is_dark(&self, url: &str) -> bool {
        self.dark.on.get() && with(|p| p.takes(url, self.dark.own.get()))
    }

    /// What shows until a page has drawn something: no white flash. And behind a page that has no colour of its own.
    pub fn backdrop(&self) {
        self.backdrop_for(&self.address());
    }

    /// For a page that is about to open: a new tab has no address yet, and would be white until then.
    pub fn backdrop_for(&self, url: &str) {
        self.cover_at(url, None);
        let dark = self.is_dark(url) || self.dark.on.get() && with(|p| p.may_be_native_dark(url));
        let waits = !self.dark.drawn.get() && !is_panel(self.id);
        self.stand_on(if waits { option(|o| o.bar) } else if !self.dark.peek.get() && dark && with(|p| p.theme(url)["mode"] == 1) { 0x181a1b } else { 0xffffff });
    }

    fn stand_on(&self, rgb: u32) {
        let [_, r, g, b] = rgb.to_be_bytes();
        let color = COREWEBVIEW2_COLOR { A: 0xff, R: r, G: g, B: b };
        if let Ok(c) = self.ctrl.cast::<ICoreWebView2Controller2>() {
            let _ = unsafe { c.SetDefaultBackgroundColor(color) };
        }
    }

    /// Answer the engine. True when the page turned out to be dark by itself, or a new one is there.
    pub fn answer(&self, asked: Asked) -> bool {
        let Ok(q) = serde_json::from_str::<Value>(&asked.text) else { return false };
        let word = |k: &str| q[k].as_str().unwrap_or("").to_string();
        match q["t"].as_str() {
            Some("on") => {
                let top = asked.frame.is_none();
                let url = word("u");
                let tab = if top { url.clone() } else { self.address() };
                // the frames of a page that is dark by itself stay as they are too
                let mut a = if self.dark.on.get() { with(|p| p.answer(&url, &tab, self.dark.own.get())) } else { json!({}) };
                a["d"] = q["d"].clone();
                tell(&self.wv, &asked.frame, &a);
                top
            }
            Some("own") => {
                self.dark.own.set(true);
                self.run_everywhere(&HSTRING::from(say(&json!({ "off": true }))), || None);
                self.cover(None);
                true
            }
            Some("wake") => {
                let url = self.address();
                with(|p| p.mark_light(&url));
                self.dark.own.set(false);
                if self.dark.on.get() && with(|p| p.takes(&url, false)) {
                    self.dark.mode.set(1);
                    let js = script();
                    self.run_everywhere(&HSTRING::from(&js), || None);
                    self.keep_script(&self.dark.script, js);
                }
                self.cover(None);
                true
            }
            Some("get") => {
                let (wv, id) = (self.wv.clone(), q["id"].clone());
                fetch(&self.wv, &word("u"), q["css"] == true, move |data| tell(&wv, &asked.frame, &json!({ "id": id, "data": data })));
                false
            }
            _ => false,
        }
    }
}

// ---- styles and pictures from other servers ----

const MOST: usize = 8 << 20;

pub fn call(wv: &ICoreWebView2, method: PCWSTR, args: Value, then: impl FnOnce(Value) + 'static) {
    let then = Cell::new(Some(then));
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, json| {
        if let Some(f) = then.take() {
            f(serde_json::from_str(&json).unwrap_or_default());
        }
        Ok(())
    }));
    let _ = unsafe { wv.CallDevToolsProtocolMethod(method, &HSTRING::from(args.to_string()), &done) };
}

/// A page may not read a stylesheet or picture of another server, but the engine has to. Dark Reader asks for them as an
/// extension; here the engine does it. Without cookies, only these two kinds of file, and nothing on this PC or at home,
/// so that a page that finds a way to ask learns nothing it couldn't have looked up.
fn fetch(wv: &ICoreWebView2, url: &str, css: bool, done: impl FnOnce(Option<String>) + 'static) {
    if !(url.starts_with("https://") || url.starts_with("http://")) || at_home(url) {
        return done(None);
    }
    let (wv, url) = (wv.clone(), url.to_string());
    call(&wv.clone(), w!("Page.getFrameTree"), json!({}), move |v| {
        let args = json!({ "frameId": v["frameTree"]["frame"]["id"], "url": url, "options": { "disableCache": false, "includeCredentials": false } });
        call(&wv.clone(), w!("Network.loadNetworkResource"), args, move |v| {
            let r = &v["resource"];
            let kind = r["headers"].as_object().into_iter().flatten().find(|h| h.0.eq_ignore_ascii_case("content-type")).and_then(|h| h.1.as_str()).unwrap_or("");
            let kind = kind.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
            let fits = r["success"] == true && r["httpStatusCode"].as_u64().is_some_and(|c| (200..300).contains(&c)) && if css { kind == "text/css" } else { kind.starts_with("image/") };
            match r["stream"].as_str() {
                Some(s) if fits => read(wv, s.into(), vec![], Box::new(move |bytes| done(bytes.map(|b| {
                    if css { String::from_utf8_lossy(&b).into_owned() } else { format!("data:{kind};base64,{}", base64::Engine::encode(&base64::prelude::BASE64_STANDARD, b)) }
                })))),
                Some(s) => {
                    call(&wv, w!("IO.close"), json!({ "handle": s }), |_| {});
                    done(None);
                }
                None => done(None),
            }
        });
    });
}

fn read(wv: ICoreWebView2, stream: String, mut have: Vec<u8>, done: Box<dyn FnOnce(Option<Vec<u8>>)>) {
    call(&wv.clone(), w!("IO.read"), json!({ "handle": stream, "size": 1 << 20 }), move |v| {
        let data = v["data"].as_str().unwrap_or("");
        if v["base64Encoded"] == true {
            have.extend(base64::Engine::decode(&base64::prelude::BASE64_STANDARD, data).unwrap_or_default());
        } else {
            have.extend(data.as_bytes());
        }
        if v["eof"] == false && have.len() < MOST {
            return read(wv, stream, have, done);
        }
        call(&wv, w!("IO.close"), json!({ "handle": stream }), |_| {});
        done((v["eof"] == true).then_some(have));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn dark_at_once() {
        let theme = |k: &str, v: Value| with(|p| p.all["theme"][k] = v);
        let js = at_once("https://a.com/", "ENGINE");
        assert!(js.contains("background-color:#181a1b!important") && js.contains("ENGINE;if(!window"), "{js}");
        // nothing but a colour gets into the page's styles
        theme("darkSchemeBackgroundColor", "red}*{x:y".into());
        assert_eq!(at_once("https://a.com/", "ENGINE"), "ENGINE");
        theme("darkSchemeBackgroundColor", "#181a1b".into());
        for (k, other, usual) in [("mode", 0.into(), 1.into()), ("engine", Value::from("cssFilter"), Value::from("dynamicTheme"))] {
            theme(k, other);
            assert_eq!(at_once("https://a.com/", "ENGINE"), "ENGINE", "{k}");
            theme(k, usual);
        }
    }

    #[test]
    fn a_file_that_cannot_be_read() {
        let dir = std::env::temp_dir().join(format!("aqualite-dark-held-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (file, settings, old) = (dir.join("dark.json"), dir.join("settings.txt"), r#"{"disabledFor":["a.com"]}"#);
        fs::write(&file, old).unwrap();
        fs::write(&settings, "brightness\t2\n").unwrap();
        let mut p = Prefs { file: None, all: Value::Null, wake_hosts: HashSet::new(), version: 0 };
        let hold = crate::store::held(&file);
        p.init(&dir, false);
        p.set("detectDarkTheme", false.into());
        drop(hold);
        assert_eq!((fs::read_to_string(&file).unwrap().as_str(), fs::read_to_string(&settings).unwrap().as_str()), (old, "brightness\t2\n"));
        p.set("detectDarkTheme", false.into()); // this one only brings back what was there
        assert_eq!(p.list("disabledFor"), ["a.com"]);
        p.set("detectDarkTheme", false.into());
        let now = fs::read_to_string(&file).unwrap();
        assert!(now.contains("a.com") && now.contains("\"detectDarkTheme\": false"));
        fs::remove_dir_all(dir).unwrap();
    }

    fn is(url: &str, pattern: &str) -> bool {
        fits(&Url::new(url), pattern)
    }

    fn fresh() -> Prefs {
        Prefs { file: None, all: defaults(), wake_hosts: HashSet::new(), version: 0 }
    }

    #[test]
    fn addresses_fit_as_in_dark_reader() {
        let maps = "https://www.google.com/maps/place/x?q=1";
        assert!(["google.com", "www.google.com", "google.com/maps", "google.com/*/place", "*.google.*", "^www.google.com", "https://google.com", "google.com/maps/place/x$", "/^https:.*maps/", "*"].iter().all(|p| is(maps, p)));
        assert!(!["", "mail.google.com", "google.com/map", "google.com/maps/place/x/y", "^google.com", "http://google.com", "google.com$", "google.com:80", "oogle.com"].iter().any(|p| is(maps, p)));
        assert!(is("https://mail.google.com/", "*.google.com") && !is("https://mail.google.com/", "google.com"));
        assert!(is("http://localhost:8080/a", "localhost:8080") && !is("http://localhost:8080/a", "localhost:80") && is("http://[::1]:90/x", "[::1]:90"));
    }

    #[test]
    fn only_websites_are_darkened() {
        let p = fresh();
        assert!(p.takes("https://example.com/", false) && p.takes("file:///C:/a.html", false));
        assert!(!["chrome-extension://abc/popup.html", "chromewebstore.google.com", "https://chromewebstore.google.com/x", "about:blank", "edge://settings", ""].iter().any(|u| p.takes(u, false)));
        assert!(!p.takes("https://example.com/", true), "it is dark by itself");
        let dark = DARK_SITES.lines().find(|l| l.ends_with(".com") && !l.contains('*')).unwrap();
        assert!(!p.takes(&format!("https://{dark}/"), false));
    }

    #[test]
    fn a_website_is_switched() {
        let (mut p, url) = (fresh(), "https://www.example.com:81/x");
        p.switch_site(url, false, true);
        assert!(p.list("disabledFor") == ["www.example.com:81"] && !p.takes(url, false));
        p.switch_site(url, false, true);
        assert!(p.list("disabledFor").is_empty() && p.takes(url, false));
        // one that is dark by itself is darkened when the user says so
        p.switch_site(url, true, true);
        assert!(p.list("enabledFor") == ["www.example.com:81"] && p.takes(url, true));
        p.switch_site(url, true, true);
        p.set("enabledByDefault", false.into());
        assert!(!p.takes(url, false));
        p.switch_site(url, false, true);
        assert!(p.takes(url, false));
        p.switch_site("https://x.org/a.pdf", false, true);
        assert!(!p.flag("enableForPDF") && !p.takes("https://x.org/a.pdf", false));
    }

    #[test]
    fn pages_that_keep_their_colours_have_the_sliders_too() {
        let (mut p, url) = (fresh(), "https://a.com/");
        assert_eq!(p.cover(url, false, false, None).concat() + &p.cover(url, true, false, None).concat(), "");
        p.change_theme(url, "brightness", 80.into());
        p.change_theme(url, "vibrance", 130.into());
        let above = |f: &str| format!(":modal,:popover-open,:fullscreen{{filter:{f}!important}}");
        let all = |f: &str| format!("html{{filter:{f}!important}}{}", above(f));
        assert_eq!(p.cover(url, false, false, None)[0], all("saturate(130%) brightness(80%)"));
        assert_eq!(p.cover(url, false, true, None)[0], all("saturate(130%) brightness(80%) grayscale(1)"));
        // the engine does the others
        assert_eq!(p.cover(url, true, false, None)[0], all("saturate(130%)"));
        p.change_theme(url, "engine", "cssFilter".into());
        assert_eq!(p.cover(url, true, false, None)[0], "html{filter:invert(1) hue-rotate(180deg) saturate(130%) brightness(80%)!important}".to_string() + &above("saturate(130%)"));
        p.change_theme(url, "vibrance", 100.into());
        assert_eq!(p.cover(url, true, false, None)[0], "");
        p.change_theme(url, "textStroke", 0.3.into());
        assert!(p.cover(url, false, false, None)[1].ends_with("{-webkit-text-stroke:0.3px!important}") && p.cover(url, true, false, None)[1].is_empty());
        // left out by the user, and all of it off
        p.switch_site(url, false, false);
        assert!(p.list("disabledFor") == ["a.com"] && p.cover(url, false, false, None).concat().is_empty());
        p.switch_site(url, true, false);
        assert!(p.list("disabledFor").is_empty() && p.list("enabledFor").is_empty() && !p.cover(url, false, false, None).concat().is_empty());
        p.set("lighting", false.into());
        assert!(p.cover(url, false, false, None).concat().is_empty() && p.cover(url, false, true, None)[0] == all("grayscale(1)"));
    }

    #[test]
    fn a_website_can_have_its_own_theme() {
        let (mut p, a, b) = (fresh(), "https://a.com/", "https://b.com/");
        assert!(p.has_own_theme("https://docs.google.com/document/") && p.theme("https://docs.google.com/x")["engine"] == "cssFilter");
        p.switch_own_theme(a);
        p.change_theme(a, "brightness", 80.into());
        assert!(p.theme(a)["brightness"] == 80 && p.theme(b)["brightness"] == 100);
        p.switch_own_theme(a);
        p.change_theme(a, "brightness", 90.into());
        assert!(p.theme(b)["brightness"] == 90);
        let old = p.swap(None);
        assert!(p.theme(b)["brightness"] == 100 && old["theme"]["brightness"] == 90);
    }

    #[test]
    fn pages_get_their_fixes() {
        let p = fresh();
        let a = p.answer("https://www.youtube.com/watch?v=1", "https://www.youtube.com/watch?v=1", false);
        let fixes = a["fixes"].as_str().unwrap();
        // the first is for all websites
        assert!(fixes.trim_start().starts_with('*') && fixes.contains("youtube.com") && fixes.len() < DYNAMIC.0.len() / 10 && a["detect"] == true);
        assert_eq!(p.answer("https://ads.com/", "https://www.youtube.com/", true), json!({}));
        assert_eq!(p.answer("https://ads.com/", "chrome-extension://abc/", false), json!({}));
    }

    /// Git can change them on Windows, and then the engine finds no fix for any website.
    #[test]
    fn lists_have_their_own_line_ends() {
        assert!([DYNAMIC.0, FILTER.0, STATIC.0, HINTS.0].iter().all(|l| !l.contains('\r')));
    }

    #[test]
    fn nothing_is_skipped() {
        for url in ["https://www.youtube.com/watch", "https://docs.google.com/document/d/1", "https://github.com/a/b", "https://news.bbc.co.uk/x", "https://de.wikipedia.org/wiki/A", "http://localhost/"] {
            let u = Url::new(url);
            for list in [DYNAMIC.0, FILTER.0, STATIC.0, HINTS.0, DARK_SITES] {
                assert!(list.lines().map(str::trim).filter(|l| !l.contains([' ', '{', '(', '"'])).all(|l| !fits(&u, l) || may_fit(l, tail(&u))), "{url}");
            }
        }
    }

    #[test]
    fn choices_of_an_older_version_stay() {
        let mut p = fresh();
        assert!(!p.take_over("theme\t2\n", "a.com\tmuted\n") && p.all == defaults());
        // everything was dark, but for one
        assert!(!p.take_over("darken\t1\ndarkwhen\t2\nbrightness\t2\nwarmth\t1\n", "a.com\tmuted notdark\nb.com\tdark\n"));
        assert!(p.theme("")["brightness"] == 80 && p.theme("")["sepia"] == 15 && p.list("disabledFor") == ["a.com"] && p.flag("enabledByDefault"));
        assert_eq!((p.auto(false, 20 * 60, 0), p.auto(false, 12 * 60, 0)), (Some(true), Some(false)));
        // only one was
        let mut p = fresh();
        assert!(p.take_over("darken\t0\n", "b.com\tdark\n") && p.takes("https://b.com/", false) && !p.takes("https://a.com/", false));
    }

    #[test]
    fn a_damaged_file_is_repaired() {
        let mut p = fresh();
        p.all = json!({ "theme": { "brightness": "much", "mode": 0 }, "enabledFor": ["a.com"], "location": { "latitude": 52.5 }, "time": 3 });
        p.repair();
        assert!(p.theme("")["brightness"] == 100 && p.theme("")["mode"] == 0 && p.list("enabledFor") == ["a.com"] && p.get("location/latitude") == 52.5 && p.get("time/activation") == "18:00");
    }

    #[test]
    fn the_clock_and_the_sun() {
        assert!(within(18 * 60, 9 * 60, 0) && within(18 * 60, 9 * 60, 18 * 60) && !within(18 * 60, 9 * 60, 9 * 60) && !within(60, 60, 60));
        assert_eq!((minutes("9:05"), minutes("x")), (545, 0));
        // Berlin, 21 June 2024: up at 2:43 and down at 19:33 of UTC
        let at = |h: u64, m: u64| 1_718_928_000 + h * 3600 + m * 60;
        assert!(night(52.52, 13.4, at(2, 35)) && !night(52.52, 13.4, at(2, 50)) && !night(52.52, 13.4, at(19, 25)) && night(52.52, 13.4, at(19, 42)));
        // it doesn't set in the north, nor rise in the south
        assert!(!night(78., 15., at(0, 0)) && night(-78., 15., at(12, 0)));
    }

    #[test]
    fn native_dark_fast_path() {
        let _ = crate::web::set_options(crate::web::Options { dark: true, ..Default::default() });
        let mut p = fresh();
        assert!(p.may_be_native_dark("https://www.reddit.com/"));
        assert!(p.may_be_native_dark("https://x.com/home"));
        assert!(p.may_be_native_dark("https://www.twitch.tv/"));
        assert!(p.may_be_native_dark("https://www.youtube.com/"));
        // localhost and non-https are never fast-pathed
        assert!(!p.may_be_native_dark("http://127.0.0.1:8080/own"));
        assert!(!p.may_be_native_dark("https://example.com/"));
        // found to be light after all
        p.mark_light("https://x.com/home");
        assert!(!p.may_be_native_dark("https://x.com/other"));
        // explicit enabledFor forces full Dark Reader even on known dark sites
        p.set("enabledFor", json!(["reddit.com"]));
        assert!(!p.may_be_native_dark("https://www.reddit.com/"));
    }
}
