//! Ad and tracker blocking, using Brave's filter engine with EasyList, EasyPrivacy and uBlock's lists.
use crate::store::{host, read_file, save_file, unread};
use adblock::{Engine, cosmetic_filter_cache::ProceduralOrActionFilter, request::Request, resources::Resource};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde_json::Value;
use std::{cell::RefCell, collections::{BTreeSet, HashMap, HashSet}, fs, os::windows::{fs::OpenOptionsExt, io::AsRawHandle}, path::{Path, PathBuf}, time::Instant};
use webview2_com::{AddScriptToExecuteOnDocumentCreatedCompletedHandler, Microsoft::Web::WebView2::Win32::*};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::{Com::IStream, Memory::{CreateFileMappingW, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, PAGE_READONLY, UnmapViewOfFile}},
        UI::Shell::SHCreateMemStream,
    },
    core::{HSTRING, IUnknown, Interface},
};

const ALLOWED: &str = "allowed-sites.txt";
const HIDDEN: &str = "hidden-parts.txt";

mod lists;
pub use lists::{OWN_LISTS, update};

/// What the user chose. After a change call `configure`, then look for new lists if they are `stale`.
#[derive(Clone, PartialEq, Debug)]
pub struct Options {
    pub on: bool,
    /// Block cookie notices.
    pub cookies: bool,
    /// Block share buttons and the like.
    pub social: bool,
    /// Block newsletter, notification and chat boxes. More likely to break a page.
    pub annoyances: bool,
    /// Block trackers too, not only ads.
    pub trackers: bool,
    /// Block the boxes in which other sites offer to sign you in.
    pub sign_in: bool,
    /// A private window: leave nothing on disk.
    pub private: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { on: true, cookies: true, social: true, annoyances: false, trackers: true, sign_in: false, private: false }
    }
}

impl Options {
    /// The extra lists as words for the child process, which `from_args` reads.
    fn args(&self) -> Vec<&'static str> {
        [(self.cookies, "cookies"), (self.social, "social"), (self.annoyances, "annoyances"), (!self.trackers, "onlyads")].into_iter().filter_map(|(on, w)| on.then_some(w)).collect()
    }

    pub fn from_args(args: impl Iterator<Item = String>) -> Self {
        let a: Vec<String> = args.collect();
        let has = |w: &str| a.iter().any(|x| x == w);
        Options { cookies: has("cookies"), social: has("social"), annoyances: has("annoyances"), trackers: !has("onlyads"), ..Default::default() }
    }
}

/// What the shield button should say.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    /// There are no lists yet, so nothing is blocked.
    Loading,
    On,
    OffHere,
    OffEverywhere,
}

#[derive(PartialEq, Debug)]
enum Verdict {
    Pass,
    Block,
    /// Blocked, but the page gets this harmless stand-in (a data: address), so it keeps working.
    StandIn(String),
}

#[derive(Default)]
struct Page {
    /// What the tab shows now.
    url: String,
    /// Where it is going, or the same once it is there.
    next: String,
    blocked: u32,
    /// Who was blocked, and how often.
    who: HashMap<String, u32>,
    /// The user switched blocking off in this tab, until it closes.
    free: bool,
    /// Counts the visits, to tell a late answer from WebView2 from one for this visit.
    visit: u32,
    /// Scripts WebView2 runs at the start of each document of this visit, and the sites they are for.
    scripts: Vec<String>,
    sites: HashSet<String>,
    /// The page's script, when WebView2 took it too late to run it by itself.
    waiting: Option<String>,
    /// Address of the WebView2 object, see `key`.
    wv: usize,
    /// The site last asked about and its exceptions from the generic rules; `None`: no generic rules there.
    generic: Option<(String, Option<HashSet<String>>)>,
}

/// 64-bit FNV-1a hash used to keep generic cosmetic selectors compact in memory.
fn selector_hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

fn common_hashes(e: &Engine) -> Vec<u64> {
    let mut hashes: Vec<u64> = e.url_cosmetic_resources("https://nothing.invalid/").hide_selectors.iter().map(|s| selector_hash(s)).collect();
    hashes.sort_unstable();
    hashes.dedup();
    hashes.shrink_to_fit();
    hashes
}

#[derive(Default)]
pub struct Shield {
    dir: PathBuf,
    o: Options,
    engine: Option<Engine>,
    /// Sorted 64-bit hashes of selectors that apply to every site. Frames don't get them, to keep their scripts small.
    common: Vec<u64>,
    /// Sites where the user switched blocking off.
    allowed: BTreeSet<String>,
    pages: HashMap<u32, Page>,
    /// By WebView2 object: sites and id, once known, of a script added before the first visit.
    early: HashMap<usize, ([String; 2], Option<String>)>,
    /// Cached cosmetic scripts per (host, is_frame), cleared whenever rules or site choices change.
    hide_cache: HashMap<(String, bool), Option<String>>,
    /// Parts the user hid: site and selector.
    hidden: Vec<(String, String)>,
    undo: Vec<Vec<(String, String)>>,
    /// Requests blocked before this start, since then, and how many of those are saved.
    before: u64,
    now: u64,
    saved: u64,
    saved_at: Option<Instant>,
    /// What was blocked on each of the last days, as days since 1970 and a number.
    days: Vec<(u64, u64)>,
}

/// The longest list of names a page can ask about. Large pages stay far below it.
const LOOK_MAX: usize = 1_000_000;

thread_local!(static SHIELD: RefCell<Shield> = RefCell::default());

/// The WebView2 event handlers call in here; nothing inside may call back into WebView2.
pub fn with<R>(f: impl FnOnce(&mut Shield) -> R) -> R {
    SHIELD.with_borrow_mut(f)
}

/// `filters.dat` as Windows shows it in memory. It is read from disk when needed, so it doesn't
/// count as memory of our own, and two windows share it.
struct Mapped(MEMORY_MAPPED_VIEW_ADDRESS, usize);
// only ever read
unsafe impl Send for Mapped {}
unsafe impl Sync for Mapped {}

impl Mapped {
    fn open(file: &Path) -> Option<Self> {
        unsafe {
            // nobody may write into it while it is open, but the updater may put another in its place
            let f = fs::OpenOptions::new().read(true).share_mode(1 | 4).open(file).ok()?; // read, delete
            let len = f.metadata().ok()?.len() as usize;
            let map = CreateFileMappingW(HANDLE(f.as_raw_handle()), None, PAGE_READONLY, 0, 0, None).ok()?;
            let view = MapViewOfFile(map, FILE_MAP_READ, 0, 0, 0);
            let _ = CloseHandle(map);
            (!view.Value.is_null()).then(|| Mapped(view, len))
        }
    }
}

impl AsRef<[u8]> for Mapped {
    fn as_ref(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.0.Value as _, self.1) }
    }
}

impl Drop for Mapped {
    fn drop(&mut self) {
        let _ = unsafe { UnmapViewOfFile(self.0) };
    }
}

/// Days since 1970.
fn today() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400)
}

/// The same page, whatever part of it the address points at.
fn same(a: &str, b: &str) -> bool {
    a.split('#').next() == b.split('#').next()
}

/// `https://news.com/x` and `news.com` both mean news.com.
fn site_of(site: &str) -> String {
    (if site.contains("://") { host(site) } else { site.trim() }).to_ascii_lowercase()
}

/// A selector picked in a page, so by the page: it must not be able to say more than "hide this".
fn valid(selector: &str) -> bool {
    let s = selector.trim();
    let (mut open, mut quote, mut chars) = (vec![], None, s.chars());
    while let Some(c) = chars.next() {
        match (quote, c) {
            (_, '{' | '}' | ';' | '@' | '<') => return false,
            (_, c) if c.is_control() => return false,
            (_, '\\') => if chars.next().is_none_or(char::is_control) { return false },
            (Some(q), c) => if c == q { quote = None },
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => open.push(')'),
            (None, '[') => open.push(']'),
            (None, ')' | ']') => if open.pop() != Some(c) { return false },
            _ => {}
        }
    }
    let whole = |p: &str| ["", "*", "html", "body", ":root", "html body", "html > body"].contains(&p.trim().to_ascii_lowercase().as_str());
    s.len() <= 1000 && !s.contains("/*") && open.is_empty() && quote.is_none() && !s.split(',').any(whole)
}

impl Shield {
    pub fn init(&mut self, dir: &Path, o: Options) {
        self.dir = dir.into();
        self.read_choices();
        let read = |f| fs::read_to_string(dir.join(f)).unwrap_or_default();
        self.before = read("blocked-total.txt").trim().parse().unwrap_or(0);
        self.days = read("blocked-days.txt").lines().filter_map(|l| l.split_once(' ')).filter_map(|(d, n)| Some((d.parse().ok()?, n.parse().ok()?))).collect();
        self.o = o;
        self.load();
    }

    /// What the user chose for single sites. Also when something else wrote these files.
    pub fn read_choices(&mut self) {
        self.allowed = read_file(&self.dir.join(ALLOWED)).unwrap_or_default().lines().map(Into::into).collect();
        self.hidden = read_file(&self.dir.join(HIDDEN)).unwrap_or_default().lines().filter_map(|l| l.split_once('\t')).filter(|(_, s)| valid(s)).map(|(h, s)| (h.into(), s.into())).collect();
        self.undo.clear(); // it would put back a list from before
        self.hide_cache.clear();
    }

    /// Before a change: if they couldn't be read the last time, try it now.
    fn choices_again(&mut self) {
        if !self.o.private && [ALLOWED, HIDDEN].iter().any(|f| unread(&self.dir.join(f))) {
            self.read_choices();
        }
    }

    /// Take over changed options at once. Other lists take effect once they are made, see `stale`.
    pub fn configure(&mut self, o: Options) {
        let was = std::mem::replace(&mut self.o, o).on;
        if was != self.o.on {
            self.load();
        }
    }

    pub fn load(&mut self) {
        self.hide_cache.clear();
        self.hide_cache.shrink_to_fit();
        if !self.o.on {
            self.engine = None;
            self.common.clear();
            self.common.shrink_to_fit();
            return;
        }
        let (new, file) = (self.dir.join("filters.new"), self.dir.join("filters.dat"));
        if new.exists() && !self.o.private {
            self.engine = None; // lets go of the old file
            let _ = fs::rename(new, &file);
        }
        let mut e = Engine::default();
        // Safe: Windows lets nobody write to the file while we have it mapped
        if !Mapped::open(&file).is_some_and(|m| unsafe { e.deserialize_from_owner(m) }.is_ok()) {
            return;
        }
        if let Some(r) = fs::read(lists::resources_file(&self.dir)).ok().and_then(|t| serde_json::from_slice::<Vec<Resource>>(&t).ok()) {
            e.use_resources(r);
        }
        self.common = common_hashes(&e);
        self.engine = Some(e);
    }

    /// Time to make new lists? A private window only does so if it would have none at all.
    pub fn stale(&self) -> bool {
        self.o.on && (self.engine.is_none() || !self.o.private
            && (fs::read_to_string(self.dir.join("filters.txt")).ok() != Some(lists::recipe(&self.dir, &self.o))
                || !lists::all_fresh(&self.dir)))
    }

    /// Milliseconds until the next look at `stale`: soon while there are no lists.
    pub fn next_check(&self) -> u32 {
        if self.o.on && self.engine.is_none() { 60_000 } else { 3_600_000 }
    }

    /// How to start the child process that makes new lists.
    /// `force`: in any case, as when the lists there are can't be read.
    pub fn update_args(&self, force: bool) -> Vec<&'static str> {
        let again = if force || self.engine.is_none() { vec!["again"] } else { vec![] };
        [vec!["--update-filters"], self.o.args(), again].concat()
    }

    /// Hands back the scripts of the last visit, to be removed, and the number of this one.
    fn page_starting(&mut self, tab: u32, url: &str) -> (Vec<String>, u32) {
        self.save_total(false);
        let p = self.pages.entry(tab).or_default();
        p.next = url.into();
        p.visit += 1;
        p.sites = [site_of(url)].into();
        (std::mem::take(&mut p.scripts), p.visit)
    }

    /// The tab's address changed, maybe within the same page.
    pub fn page_url(&mut self, tab: u32, url: String) {
        self.pages.entry(tab).or_default().url = url;
    }

    /// A new page has taken the place of the old one.
    fn page_shown(&mut self, tab: u32, url: String) -> Option<String> {
        let p = self.pages.entry(tab).or_default();
        (p.url, p.blocked, p.generic) = (url, 0, None);
        p.who.clear();
        p.waiting.take()
    }

    pub fn forget(&mut self, tab: u32) {
        self.pages.remove(&tab);
        self.save_total(true);
    }

    pub fn blocked(&self, tab: u32) -> u32 {
        self.pages.get(&tab).map_or(0, |p| p.blocked)
    }

    /// Who was blocked on this page, the busiest first.
    pub fn who(&self, tab: u32) -> Vec<(String, u32)> {
        let mut all: Vec<(String, u32)> = self.pages.get(&tab).into_iter().flat_map(|p| &p.who).map(|(h, n)| (h.clone(), *n)).collect();
        all.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        all
    }

    pub fn is_free(&self, tab: u32) -> bool {
        self.pages.get(&tab).is_some_and(|p| p.free)
    }

    pub fn set_free(&mut self, tab: u32, on: bool) {
        self.pages.entry(tab).or_default().free = on;
    }

    /// Requests blocked in the last seven days.
    pub fn week(&self) -> u64 {
        let today = today();
        self.days.iter().filter(|d| d.0 + 7 > today).map(|d| d.1).sum::<u64>() + self.now - self.saved
    }

    /// Requests blocked ever, and since the start.
    pub fn total(&self) -> (u64, u64) {
        (self.before + self.now, self.now)
    }

    fn save_total(&mut self, at_once: bool) {
        if self.o.private || self.now == self.saved || !at_once && self.saved_at.is_some_and(|t| t.elapsed().as_secs() < 60) {
            return;
        }
        if fs::write(self.dir.join("blocked-total.txt"), self.total().0.to_string()).is_ok() {
            let (new, today) = (self.now - self.saved, today());
            self.days.retain(|d| d.0 + 7 > today && d.0 <= today);
            match self.days.last_mut().filter(|d| d.0 == today) {
                Some(d) => d.1 += new,
                None => self.days.push((today, new)),
            }
            let _ = fs::write(self.dir.join("blocked-days.txt"), self.days.iter().map(|(d, n)| format!("{d} {n}\n")).collect::<String>());
            (self.saved, self.saved_at) = (self.now, Some(Instant::now()));
        }
    }

    pub fn state(&self, url: &str) -> State {
        match () {
            _ if !self.o.on => State::OffEverywhere,
            _ if self.allowed.contains(host(url)) => State::OffHere,
            _ if self.engine.is_none() => State::Loading,
            _ => State::On,
        }
    }

    pub fn is_on(&self, url: &str) -> bool {
        self.o.on && !self.allowed.contains(host(url))
    }

    pub fn allowed(&self) -> Vec<String> {
        self.allowed.iter().cloned().collect()
    }

    pub fn toggle(&mut self, url: &str) {
        self.choices_again();
        let h = host(url).to_string();
        if !h.is_empty() && !self.allowed.remove(&h) {
            self.allowed.insert(h);
        }
        self.hide_cache.clear();
        if !self.o.private {
            let text: String = self.allowed.iter().map(|h| format!("{h}\n")).collect();
            save_file(&self.dir.join(ALLOWED), &text);
        }
    }

    /// Hide a part of a site from now on. False when the selector is not one we trust.
    pub fn hide(&mut self, site: &str, selector: &str) -> bool {
        let new = (site_of(site), selector.trim().to_string());
        if new.0.is_empty() || new.0.contains(char::is_whitespace) || !valid(&new.1) {
            return false;
        }
        self.choices_again();
        if !self.hidden.contains(&new) {
            let mut all = self.hidden.clone();
            all.push(new);
            self.set_hidden(all);
        }
        true
    }

    /// Show everything the user hid on this site again.
    pub fn unhide(&mut self, site: &str) {
        self.choices_again();
        let site = site_of(site);
        let left: Vec<_> = self.hidden.iter().filter(|(h, _)| *h != site).cloned().collect();
        if left.len() < self.hidden.len() {
            self.set_hidden(left);
        }
    }

    pub fn hidden(&self, site: &str) -> Vec<String> {
        let site = site_of(site);
        self.hidden.iter().filter(|(h, _)| *h == site).map(|(_, s)| s.clone()).collect()
    }

    /// Every site with parts the user hid, sorted.
    pub fn hidden_sites(&self) -> Vec<String> {
        self.hidden.iter().map(|(h, _)| h.clone()).collect::<BTreeSet<_>>().into_iter().collect()
    }

    /// Take back the last `hide` or `unhide` since the start. False when there is none.
    pub fn undo(&mut self) -> bool {
        let Some(last) = self.undo.pop() else { return false };
        self.set_hidden(last);
        self.undo.pop();
        true
    }

    fn set_hidden(&mut self, all: Vec<(String, String)>) {
        self.hide_cache.clear();
        self.undo.push(std::mem::replace(&mut self.hidden, all));
        if !self.o.private {
            let text: String = self.hidden.iter().map(|(h, s)| format!("{h}\t{s}\n")).collect();
            save_file(&self.dir.join(HIDDEN), &text);
        }
    }

    /// Fast check before reading extra request properties over COM.
    fn may_block(&self, tab: u32) -> bool {
        let Some(p) = self.pages.get(&tab) else { return false };
        let page = if p.url.is_empty() { &p.next } else { &p.url };
        if crate::sites::with(|s| s.has(page, crate::sites::NO_PICTURES)) || self.o.sign_in {
            return true;
        }
        self.engine.is_some() && !p.free && !self.allowed.contains(host(page))
    }

    fn check(&mut self, tab: u32, url: &str, kind: &str, method: &str) -> Verdict {
        let Some(p) = self.pages.get_mut(&tab) else { return Verdict::Pass };
        let page = if p.url.is_empty() { &p.next } else { &p.url };
        // what the user wants gone goes, whatever the lists say
        if kind == "image" && url.starts_with("http") && crate::sites::with(|s| s.has(page, crate::sites::NO_PICTURES)) {
            return Verdict::Block;
        }
        if self.o.sign_in && url.starts_with("https://accounts.google.com/gsi/") && !host(page).ends_with("google.com") {
            return Verdict::Block;
        }
        let Some(engine) = &self.engine else { return Verdict::Pass };
        if p.free {
            return Verdict::Pass;
        }
        // the page itself is never blocked, only what it loads
        if kind == "subdocument" && (same(url, &p.next) || same(url, page)) || self.allowed.contains(host(page)) {
            return Verdict::Pass;
        }
        let from = match page.split(':').next() {
            Some("http" | "https") => page,
            Some("file" | "about") => "", // no site, so everything comes from elsewhere
            _ => return Verdict::Pass,
        };
        let Ok(req) = Request::new(url, from, kind, method) else { return Verdict::Pass };
        let r = engine.check_network_request(&req);
        if !r.should_block() {
            return Verdict::Pass;
        }
        p.blocked += 1;
        if p.who.len() < 300 {
            *p.who.entry(host(url).to_string()).or_default() += 1;
        }
        self.now += 1;
        r.redirect.map_or(Verdict::Block, Verdict::StandIn)
    }

    /// Inner body of the cosmetic/scriptlet injector (without the hostname guard).
    fn hide_body(&self, url: &str, top: Option<&str>) -> Option<String> {
        if !url.starts_with("http") || !self.is_on(top.unwrap_or(url)) {
            return None;
        }
        let mut css: String = self.hidden(url).iter().map(|s| format!("{s}{{display:none!important}}\n")).collect();
        let r = self.engine.as_ref().map(|e| e.url_cosmetic_resources(url)).unwrap_or_default();
        // one rule per selector: an unsupported selector only loses its own rule
        css.extend(r.hide_selectors.iter().filter(|s| top.is_none() || self.common.binary_search(&selector_hash(s)).is_err()).map(|s| format!("{s}{{display:none!important}}\n")));
        let mut rules = vec![];
        for json in &r.procedural_actions {
            match serde_json::from_str::<ProceduralOrActionFilter>(json).ok().and_then(|f| f.as_css()) {
                Some((s, style)) => css += &format!("{s}{{{style}}}\n"),
                None => rules.push(json.as_str()),
            }
        }
        let generic = top.is_none() && self.engine.is_some() && !r.generichide;
        if css.is_empty() && rules.is_empty() && r.injected_script.is_empty() && !generic {
            return None;
        }
        Some(format!("{{const css={},generic={generic},rules=[{}];\n{}}}\n{{const scriptletGlobals={{}};\n{}}}",
            Value::from(css), rules.join(","), include_str!("shield/page.js"), r.injected_script))
    }

    /// Script that hides ads and runs uBlock's fixes on this page, or on a frame in the page `top`.
    fn hide_script(&mut self, url: &str, top: Option<&str>) -> Option<String> {
        if !url.starts_with("http") || !self.is_on(top.unwrap_or(url)) {
            return None;
        }
        let site = site_of(url);
        let key = (site.clone(), top.is_some());
        if let Some(hit) = self.hide_cache.get(&key) {
            return hit.clone();
        }
        let out = self.hide_body(url, top).map(|body| format!("(()=>{{if(location.hostname!={})return;{body}}})()", Value::from(site)));
        if self.hide_cache.len() >= 16 {
            self.hide_cache.clear();
        }
        self.hide_cache.insert(key, out.clone());
        out
    }

    /// One script for both `url` and its `www.` twin, sharing one copy when their rules match.
    fn hide_pair(&mut self, url: &str, twin: &str) -> Option<String> {
        let a = self.hide_body(url, None)?;
        let twin_url = format!("https://{twin}/");
        let b = self.hide_body(&twin_url, None);
        let site = site_of(url);
        match b {
            Some(ref b) if *b == a => Some(format!("(()=>{{const h=location.hostname;if(h!={}&&h!={})return;{a}}})()", Value::from(site), Value::from(twin))),
            Some(b) => Some(format!("(()=>{{if(location.hostname!={})return;{a}}})();(()=>{{if(location.hostname!={})return;{b}}})()", Value::from(site), Value::from(twin))),
            None => Some(format!("(()=>{{if(location.hostname!={})return;{a}}})()", Value::from(site))),
        }
    }

    /// A page names classes and ids it uses: the script that hides those known to be ads.
    fn look(&mut self, tab: u32, url: &str, msg: &str) -> Option<String> {
        // a page can send this itself. Sets, because the engine answers a name as often as it is there
        let msg = msg.strip_prefix("aqualite-look").filter(|m| m.len() <= LOOK_MAX)?;
        let (classes, ids) = serde_json::from_str::<(HashSet<String>, HashSet<String>)>(msg).ok()?;
        if !url.starts_with("http") || !self.is_on(url) || self.is_free(tab) {
            return None;
        }
        let (engine, p) = (self.engine.as_ref()?, self.pages.get_mut(&tab)?);
        if p.generic.as_ref().is_none_or(|g| g.0 != host(url)) {
            let r = engine.url_cosmetic_resources(url);
            p.generic = Some((host(url).into(), (!r.generichide).then_some(r.exceptions)));
        }
        let found = engine.hidden_class_id_selectors(classes, ids, p.generic.as_ref()?.1.as_ref()?);
        let css: String = found.iter().map(|s| format!("{s}{{display:none!important}}\n")).collect();
        (!css.is_empty()).then(|| format!("{{const s=new CSSStyleSheet;s.replaceSync({});document.adoptedStyleSheets.push(s)}}", Value::from(css)))
    }
}

// What follows talks to WebView2, for the handlers in web.rs.

/// COM promises one address for one object, whichever way we got to it.
fn key(wv: &ICoreWebView2) -> usize {
    wv.cast::<IUnknown>().map_or(0, |u| u.as_raw() as usize)
}

/// False: the engine doesn't take it, and `done` never runs.
fn add_script(wv: &ICoreWebView2, js: String, done: impl FnOnce(String) + 'static) -> bool {
    let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, id| Ok(done(id))));
    unsafe { wv.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(js), &done) }.is_ok()
}

fn remove_script(wv: &ICoreWebView2, id: String) {
    let _ = unsafe { wv.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(id)) };
}

/// Go to an address. A tab that has shown nothing yet takes scripts only before it sets off, so it waits until the
/// engine has them: a page that its service worker has at hand, such as Gmail, can be there before a script that is still on its way.
pub fn open(wv: &ICoreWebView2, url: &str) {
    // Navigate rejects malformed addresses; leave the current page up in that case
    let go = { let (wv, url) = (wv.clone(), HSTRING::from(url)); move || drop(unsafe { wv.Navigate(&url) }) };
    let fresh = !with(|s| s.pages.values().any(|p| p.wv == key(wv)));
    // many sites send you from news.com to www.news.com or back, so bring both scripts
    let site = site_of(url);
    let twin = site.strip_prefix("www.").map_or(format!("www.{site}"), Into::into);
    let js = if fresh { with(|s| s.hide_pair(url, &twin)) } else { None };
    if !fresh {
        return go();
    }
    let me = key(wv);
    if js.is_some() {
        with(|s| s.early.insert(me, ([site, twin], None)));
    }
    // the engine answers in order, so the scripts for dark mode and the settings are there too, also when this one does nothing
    let then = go.clone();
    let taken = add_script(wv, js.unwrap_or_else(|| ";".into()), move |id| {
        with(|s| match s.early.get_mut(&me) {
            Some(e) => e.1 = Some(id),
            None => if let Some(p) = s.pages.values_mut().find(|p| p.wv == me) { p.scripts.push(id) },
        });
        then();
    });
    if !taken {
        go();
    }
}

/// A page (`frame` false) or a frame in it is about to load: have its script run before its own.
pub fn starting(wv: &ICoreWebView2, tab: u32, args: &ICoreWebView2NavigationStartingEventArgs, frame: bool) {
    let url = crate::web::text(|p| unsafe { args.Uri(p) });
    let redirected = crate::web::flag(|b| unsafe { args.IsRedirected(b) });
    let me = key(wv);
    let (old, visit, js) = with(|s| {
        if frame {
            let Some(p) = s.pages.get_mut(&tab).filter(|p| !p.free) else { return (vec![], 0, None) };
            // one script does for all frames of a site
            let (new, visit, top) = (p.sites.insert(site_of(&url)), p.visit, if p.url.is_empty() { p.next.clone() } else { p.url.clone() });
            return (vec![], visit, if new { s.hide_script(&url, Some(&top)) } else { None });
        }
        let (site, early) = (site_of(&url), s.early.remove(&me));
        let p = s.pages.entry(tab).or_default();
        p.wv = me;
        if redirected && p.sites.contains(&site) {
            p.next = url.clone();
            return (vec![], p.visit, None); // its script is there already
        }
        // a new tab sent on to another site: too late for a script, see `shown`
        let missed = redirected && p.url.is_empty();
        let (mut old, visit) = s.page_starting(tab, &url);
        let p = s.pages.entry(tab).or_default();
        let js = match early {
            Some((sites, id)) if sites.contains(&site) => {
                p.scripts.extend(id);
                p.sites.extend(sites);
                None
            }
            other => {
                old.extend(other.and_then(|e| e.1));
                if s.is_free(tab) { None } else { s.hide_script(&url, None) }
            }
        };
        if missed {
            s.pages.entry(tab).or_default().waiting = js.clone();
        }
        (old, visit, js)
    });
    old.into_iter().for_each(|id| remove_script(wv, id));
    let Some(js) = js else { return };
    let wv2 = wv.clone();
    add_script(wv, js, move |id| {
        let late = with(|s| match s.pages.get_mut(&tab) {
            Some(p) if p.visit == visit => {
                p.scripts.push(id.clone());
                false
            }
            _ => true,
        });
        if late { remove_script(&wv2, id) }
    });
}

/// A new page is there. If its script could not be in time, run it now.
pub fn shown(wv: &ICoreWebView2, tab: u32) {
    let url = crate::web::text(|p| unsafe { wv.Source(p) });
    if let Some(js) = with(|s| s.page_shown(tab, url)) {
        run(wv, js);
    }
}

fn run(wv: &ICoreWebView2, js: String) {
    let _ = unsafe { wv.ExecuteScript(&HSTRING::from(js), None::<&ICoreWebView2ExecuteScriptCompletedHandler>) };
}

/// Answer a request ourselves if it is for an ad. True when it was.
pub fn answer(env: &ICoreWebView2Environment, args: &ICoreWebView2WebResourceRequestedEventArgs, req: &ICoreWebView2WebResourceRequest, tab: u32, kind: &str) -> windows::core::Result<bool> {
    use crate::web::text;
    if !with(|s| s.may_block(tab)) {
        return Ok(false);
    }
    let verdict = unsafe {
        let (url, method) = (text(|p| req.Uri(p)), text(|p| req.Method(p)));
        with(|s| s.check(tab, &url, kind, &method))
    };
    let (code, head, body) = match verdict {
        Verdict::Pass => return Ok(false),
        // an error code would show as an error page in the frame
        Verdict::Block if kind == "subdocument" => (200, "Content-Type: text/html".into(), vec![]),
        Verdict::Block => (403, String::new(), vec![]),
        Verdict::StandIn(data) => {
            let (mime, body) = data.strip_prefix("data:").and_then(|d| d.split_once(";base64,")).unwrap_or(("text/plain", ""));
            (200, format!("Content-Type: {mime}\r\nAccess-Control-Allow-Origin: *"), BASE64_STANDARD.decode(body).unwrap_or_default())
        }
    };
    unsafe {
        let body: Option<IStream> = if body.is_empty() { None } else { SHCreateMemStream(Some(&body)) };
        args.SetResponse(&env.CreateWebResourceResponse(body.as_ref(), code, windows::core::w!("Blocked"), &HSTRING::from(head))?)?;
    }
    Ok(true)
}

/// A message from a page. Any page can send any text, so all it can get done is hide parts of itself.
pub fn message(wv: Option<ICoreWebView2>, tab: u32, from: &str, msg: &str) {
    if let (Some(wv), Some(js)) = (wv, with(|s| s.look(tab, from, msg))) {
        run(&wv, js);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use adblock::{FilterSet, lists::ParseOptions, resources::{MimeType, ResourceType}};

    fn shield(rules: &str) -> Shield {
        let mut set = FilterSet::new(false);
        set.add_filter_list(rules.into(), ParseOptions::default());
        let mut e = Engine::new_with_filter_set(set);
        let script = |name: &str, js: &str| Resource { name: name.into(), aliases: vec![], kind: ResourceType::Mime(MimeType::ApplicationJavascript), content: BASE64_STANDARD.encode(js), dependencies: vec![], permission: Default::default() };
        e.use_resources([script("noop.js", "1"), script("hi.js", "function hi(a) {}")]);
        Shield { common: common_hashes(&e), engine: Some(e), o: Options { private: true, ..Default::default() }, ..Default::default() }
    }

    fn visit(s: &mut Shield, url: &str) {
        s.page_starting(1, url);
        s.page_shown(1, url.into());
    }

    #[test]
    fn restored_choices_stay() {
        let d = std::env::temp_dir().join(format!("aqualite-shield-restored-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let mut s = Shield::default();
        s.init(&d, Options { on: false, ..Default::default() });
        fs::write(d.join(ALLOWED), "old.com\n").unwrap();
        fs::write(d.join(HIDDEN), "old.com\t.ad\n").unwrap();
        s.read_choices();
        assert_eq!((s.allowed(), s.hidden("old.com")), (vec!["old.com".to_string()], vec![".ad".to_string()]));
        s.toggle("https://new.com/");
        s.hide("https://new.com/", ".x");
        assert_eq!([ALLOWED, HIDDEN].map(|f| fs::read_to_string(d.join(f)).unwrap()), ["new.com\nold.com\n", "old.com\t.ad\nnew.com\t.x\n"]);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_read() {
        let d = std::env::temp_dir().join(format!("aqualite-shield-held-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let files = [(d.join(ALLOWED), "old.com\n"), (d.join(HIDDEN), "old.com\t.ad\n")];
        files.iter().for_each(|(f, text)| fs::write(f, text).unwrap());
        let hold: Vec<_> = files.iter().map(|f| crate::store::held(&f.0)).collect();
        let mut s = Shield::default();
        s.init(&d, Options { on: false, ..Default::default() });
        s.toggle("https://new.com/");
        s.hide("https://new.com/", ".x");
        drop(hold);
        files.iter().for_each(|(f, text)| assert_eq!(fs::read_to_string(f).unwrap(), *text));
        s.toggle("https://new.com/");
        s.hide("https://new.com/", ".x");
        assert_eq!(files.each_ref().map(|f| fs::read_to_string(&f.0).unwrap()), ["new.com\nold.com\n", "old.com\t.ad\nnew.com\t.x\n"]);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn blocks_ads_but_not_the_page() {
        let mut s = shield("||ads.com^\n@@||ads.com/ok.js\n||post.com^$method=post\n||lib.com/a.js$script,redirect=noop.js");
        visit(&mut s, "https://news.com/#top");
        assert_eq!(s.check(1, "https://x.ads.com/a.js", "script", "GET"), Verdict::Block);
        assert_eq!(s.check(1, "https://ads.com/ok.js", "script", "GET"), Verdict::Pass);
        assert_eq!(s.check(1, "https://news.com/a.js", "script", "GET"), Verdict::Pass);
        assert_eq!(s.check(1, "https://post.com/", "xmlhttprequest", "GET"), Verdict::Pass);
        assert_eq!(s.check(1, "https://post.com/", "xmlhttprequest", "POST"), Verdict::Block);
        assert_eq!(s.check(1, "https://lib.com/a.js", "script", "GET"), Verdict::StandIn("data:application/javascript;base64,MQ==".into()));
        assert_eq!((s.blocked(1), s.total()), (3, (3, 3)));
        s.page_starting(1, "https://ads.com/#x");
        assert_eq!(s.check(1, "https://ads.com/", "subdocument", "GET"), Verdict::Pass);
        assert_eq!(s.blocked(1), 3); // still on the old page
        visit(&mut s, "file:///C:/a.html");
        assert_eq!(s.check(1, "https://ads.com/a.js", "script", "GET"), Verdict::Block);
    }

    #[test]
    fn judges_by_the_page_that_is_shown() {
        let mut s = shield("||ads.com^");
        s.toggle("https://news.com/");
        visit(&mut s, "https://other.com/");
        s.page_starting(1, "https://news.com/204"); // never arrives
        assert_eq!(s.check(1, "https://ads.com/a.js", "script", "GET"), Verdict::Block);
        visit(&mut s, "https://news.com/");
        assert_eq!(s.check(1, "https://ads.com/a.js", "script", "GET"), Verdict::Pass);
        assert!(s.hide_script("https://news.com/", None).is_none());
        assert!(s.hide_script("https://frame.com/", Some("https://news.com/")).is_none());
    }

    #[test]
    fn says_what_it_does() {
        let mut s = shield("");
        assert_eq!(s.state("https://a.com/"), State::On);
        s.toggle("https://a.com/");
        assert_eq!(s.state("https://a.com/"), State::OffHere);
        s.engine = None;
        assert_eq!((s.state("https://b.com/"), s.next_check(), s.stale()), (State::Loading, 60_000, true));
        s.configure(Options { on: false, ..Default::default() });
        assert_eq!((s.state("https://a.com/"), s.stale()), (State::OffEverywhere, false));
        let o = Options { cookies: false, annoyances: true, ..Default::default() };
        assert_eq!(Options::from_args(o.args().into_iter().map(Into::into)), o);
    }

    #[test]
    fn hides_what_the_lists_and_the_user_say() {
        let mut s = shield("###side\n##div[data-ad]\nnews.com##.promo\nnews.com#@#.fine\n##.fine\nnews.com##+js(hi, 1)\nnews.com##p:has-text(Ad):upward(2)\nnews.com##.bar:style(top: 0)");
        visit(&mut s, "https://news.com/");
        let js = s.hide_script("https://news.com/", None).unwrap();
        for part in ["div[data-ad]{display", ".promo{display", "function hi(a)", "hi(\"1\")", "\"has-text\"", ".bar{top: 0}", "generic=true"] {
            assert!(js.contains(part), "{part} in {js}");
        }
        let frame = s.hide_script("https://news.com/", Some("https://a.com/")).unwrap();
        assert!(frame.contains(".promo") && !frame.contains("data-ad]") && frame.contains("generic=false"));
        let js = s.look(1, "https://news.com/", r#"aqualite-look[["x","fine"],["side"]]"#).unwrap();
        assert!(js.contains("#side{") && !js.contains("fine"));
        let many = format!("aqualite-look[[],[{}\"side\"]]", "\"side\",".repeat(10_000));
        assert_eq!(s.look(1, "https://news.com/", &many).unwrap().matches("#side{").count(), 1);
        let long = format!("aqualite-look[[\"{}\"],[\"side\"]]", "x".repeat(LOOK_MAX));
        for nothing in [&long, r#"aqualite-look[["x"],[]]"#, "aqualite-look{", "hello"] {
            assert!(s.look(1, "https://news.com/", nothing).is_none());
        }

        assert!(s.hide("https://news.com/a", " #x > .md\\:w-1[title=\"a,b\"] ") && s.hide("news.com", ".y"));
        assert!(s.hide_script("https://news.com/", None).unwrap().contains(".y{display:none!important}"));
        assert!(s.hide("a.com", ".z") && s.hidden_sites() == ["a.com", "news.com"] && s.undo());
        s.unhide("news.com");
        assert!(s.hidden("news.com").is_empty() && s.undo() && s.hidden("news.com").len() == 2);
        assert!(s.undo() && s.hidden("news.com") == ["#x > .md\\:w-1[title=\"a,b\"]"]);
        assert!(s.undo() && !s.undo());
    }

    #[test]
    fn refuses_selectors_that_say_more() {
        for bad in ["", "*", "a, body", "a{}*", "a}b{", "a;b", "@import 'x'", "a[b='c]", "a:not(.b", "a]", "a/*b", "a\\", "a\nb", "</style>"] {
            assert!(!valid(bad), "{bad}");
        }
    }

    #[test]
    fn keeps_choices_on_disk_but_not_in_private() {
        let d = std::env::temp_dir().join(format!("aqualite-shield-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        for private in [true, false] {
            let mut s = Shield::default();
            s.init(&d, Options { private, ..Default::default() });
            s.now = 7;
            s.toggle("https://a.com/");
            s.hide("a.com", ".x");
            s.forget(1);
            let mut t = Shield::default();
            t.init(&d, Options::default());
            assert_eq!((t.allowed().len(), t.hidden("a.com").len(), t.total().0), if private { (0, 0, 0) } else { (1, 1, 7) });
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_file_can_be_replaced_while_in_use() {
        let d = std::env::temp_dir().join(format!("aqualite-map-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let make = |rule: &str| {
            fs::write(d.join("filters.tmp"), shield(rule).engine.unwrap().serialize()).unwrap();
            fs::rename(d.join("filters.tmp"), d.join("filters.dat")).unwrap();
        };
        make("||a.com^");
        let mut s = Shield::default();
        s.init(&d, Options { private: true, ..Default::default() });
        make("||b.com^");
        visit(&mut s, "https://news.com/");
        assert_eq!(s.check(1, "https://a.com/x", "image", "GET"), Verdict::Block);
        s.load();
        assert_eq!(s.check(1, "https://a.com/x", "image", "GET"), Verdict::Pass);
        assert_eq!(s.check(1, "https://b.com/x", "image", "GET"), Verdict::Block);
        drop(s);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn hide_pair_deduplicates_matching_twins() {
        let mut s = shield("news.com##.ad");
        let pair = s.hide_pair("https://news.com/", "www.news.com").unwrap();
        assert!(pair.contains("if(h!=\"news.com\"&&h!=\"www.news.com\")return;"));
        assert_eq!(pair.matches(".ad{display:none!important}").count(), 1);
    }
}
