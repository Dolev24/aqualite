//! Bookmarks, history and address parsing. Plain text files, one `url<TAB>title` per line.
use crate::{ext::Installed, frames::changed, settings::{ENGINES, KEEP_DAYS, KEEP_NONE, OWN_ENGINE, Setting, Settings}};
use std::{cell::RefCell, collections::{BTreeMap, HashMap, HashSet}, fs, io::{self, Write}, path::{Path, PathBuf}, rc::Rc, time::Duration};

const HISTORY_MAX: usize = 5000;
/// Pages can make their address and title as long as they like. In bytes, and in letters.
const URL_MAX: usize = 8000;
const TITLE_MAX: usize = 500;
/// How deep folders of bookmarks go, and how long the name of one is with those around it: a file to import can say anything.
const DEEP: usize = 16;
const PLACE_MAX: usize = 1000;
/// So many visits make a site worth loading when only its first letters are typed.
pub const OFTEN: usize = 3;
/// Addresses with these may do something as soon as they are asked for, so they never load by themselves.
pub const RISKY: &str = "logout,log-out,log_out,logoff,log-off,log_off,signout,sign-out,sign_out,signoff,delete,remove,unsubscribe,cancel,confirm,verify,approve,accept,revoke,disable,reset,reboot,restart,shutdown,install,cart,checkout,buy,/add,vote,download,export";

/// The folder of pages kept for later. It is not shown in the bar.
pub const LATER: &str = "Read later";

/// What can be searched with a colon and a letter, as in ":w whale".
pub const SHORT_SEARCH: [(&str, &str, &str); 8] = [
    ("g", "Google", "https://www.google.com/search?q="),
    ("d", "DuckDuckGo", "https://duckduckgo.com/?q="),
    ("b", "Brave Search", "https://search.brave.com/search?q="),
    ("w", "Wikipedia", "https://en.wikipedia.org/w/index.php?search="),
    ("y", "YouTube", "https://www.youtube.com/results?search_query="),
    ("i", "Google Images", "https://www.google.com/search?udm=2&q="),
    ("r", "Reddit", "https://www.reddit.com/search/?q="),
    ("p", "Google Maps", "https://www.google.com/maps/search/"),
];

#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub url: String,
    pub title: String,
    /// When it was visited, in seconds since 1970; 0 when that wasn't written down.
    pub time: u64,
    /// The folder of a bookmark. For a tab: whether it is pinned, and its group.
    pub place: String,
}

impl Entry {
    pub fn new(url: impl Into<String>, title: impl Into<String>) -> Self {
        Self { url: url.into(), title: title.into(), time: 0, place: String::new() }
    }
}

/// Something in the bookmarks bar: a page by its address, or a folder by its name.
#[derive(Clone, PartialEq, Debug)]
pub enum Mark {
    Page(String),
    Folder(String),
}

impl Mark {
    fn holds(&self, b: &Entry) -> bool {
        match self {
            Mark::Page(url) => b.url == *url,
            Mark::Folder(f) => within(&b.place, f),
        }
    }

    /// Where it is in the list. A folder is where its first bookmark is.
    pub fn spot(&self, list: &[Entry]) -> Option<usize> {
        list.iter().position(|b| self.holds(b))
    }
}

/// History is oldest first, bookmarks are in the order of the bar.
pub struct Store {
    dir: PathBuf,
    /// Private window: nothing about visited pages or open tabs is kept.
    pub private: bool,
    pub bookmarks: Vec<Entry>,
    pub history: Vec<Entry>,
    pub extensions: Vec<Installed>,
    /// The ids of those with an icon in the toolbar, from left to right. One that is switched off keeps its place. In a file
    /// of their own, which older versions leave alone.
    pub pins: Vec<String>,
    /// What the user wrote about a bookmark: notes and tags, by address.
    pub tags: BTreeMap<String, String>,
    /// Containers: `url` is the number, `title` the name.
    pub jars: Vec<Entry>,
    /// Pages the user wants to hear about when they change: `place` is a number for their words.
    pub followed: Vec<Entry>,
    /// Searches the user added. The short word for each is its place.
    pub engines: Vec<Entry>,
    pub settings: Settings,
    /// Settings that are words: "home" and "search" are addresses, "downloads" is a folder, "seen" the version that ran last.
    texts: Texts,
}

pub type Texts = BTreeMap<String, String>;
const TEXTS: [&str; 18] = ["owncolour", "owntabs", "owntext", "ownaccent", "translate", "always", "deepl", "proxy", "language", "dock", "hidden", "reader", "home", "search", "downloads", "seen", "backdrop", "opens"];

/// Between the names of a folder and one inside it.
pub const INSIDE: &str = " / ";

/// The last part of the name of a folder.
pub fn leaf(folder: &str) -> &str {
    folder.rsplit(INSIDE).next().unwrap_or(folder)
}

/// Whether this place is the folder, or one inside it.
pub fn within(place: &str, folder: &str) -> bool {
    place.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with(INSIDE))
}

/// The place without what goes too deep: that ends up in the last folder that doesn't.
fn shallow(place: &str) -> &str {
    let end = place.match_indices(INSIDE).nth(DEEP - 1).map_or(place.len(), |m| m.0).min(place.floor_char_boundary(PLACE_MAX));
    if end < place.len() { place[..end].trim_end_matches([' ', '/']) } else { place }
}

fn all_shallow(mut list: Vec<Entry>) -> Vec<Entry> {
    for b in &mut list {
        b.place.truncate(shallow(&b.place).len());
    }
    list
}

/// Write to a temp file and rename, so a crash never leaves a half-written file.
pub fn write_file(file: &std::path::Path, text: &str) -> bool {
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(".tmp");
    patiently(|| fs::write(&tmp, text)).and_then(|_| patiently(|| fs::rename(&tmp, file))).is_ok()
}

thread_local! {
    /// Files of the user's that are there but couldn't be read the last time, so what is in memory lacks what is in them.
    static UNREAD: RefCell<HashSet<PathBuf>> = RefCell::default();
    /// Those the user heard about, until they can be saved again.
    static TOLD: RefCell<HashSet<PathBuf>> = RefCell::default();
}

/// Another program, such as one that makes backups, can hold a file for a moment.
fn patiently<T>(f: impl Fn() -> io::Result<T>) -> io::Result<T> {
    for wait in [20, 50, 100] {
        match f() {
            // no access, in use, locked
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) => std::thread::sleep(Duration::from_millis(wait)),
            done => return done,
        }
    }
    f()
}

/// What is in a file of the user's; nothing when there is none yet. `None`: it can't be read now,
/// and `save_file` leaves it alone until it could be.
pub fn read_file(file: &Path) -> Option<String> {
    let text = match patiently(|| fs::read(file)) {
        Ok(b) => Some(String::from_utf8(b).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Some(String::new()),
        Err(_) => None,
    };
    UNREAD.with_borrow_mut(|u| if text.is_some() { u.remove(file) } else { u.insert(file.into()) });
    text
}

pub fn unread(file: &Path) -> bool {
    UNREAD.with_borrow(|u| u.contains(file))
}

/// Save a file of the user's. When that isn't possible they hear it, once until it works again.
pub fn save_file(file: &Path, text: &str) -> bool {
    let ok = !unread(file) && write_file(file, text);
    if ok {
        TOLD.with_borrow_mut(|t| t.remove(file));
    } else {
        not_saved(file);
    }
    ok
}

pub fn not_saved(file: &Path) {
    if TOLD.with_borrow_mut(|t| t.insert(file.into())) {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        crate::ask::tell(if unread(file) {
            format!("Something could not be saved. Aqualite can't read {name} right now, so it left that file as it is. Another program may be using it. Try again in a moment.")
        } else {
            format!("Something could not be saved. Aqualite can't write {name}. The disk may be full, or another program may be using the file.")
        });
    }
}

fn line(e: &Entry) -> String {
    let clean = |s: &str| s.replace(['\t', '\r', '\n'], " ");
    let time = if e.time > 0 || !e.place.is_empty() { format!("\t{}", e.time) } else { String::new() };
    let place = if e.place.is_empty() { String::new() } else { format!("\t{}", clean(&e.place)) };
    format!("{}\t{}{time}{place}\n", clean(&e.url), clean(&e.title))
}

pub fn parse(text: &str) -> Vec<Entry> {
    text.lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(u, t)| {
            let mut rest = t.splitn(3, '\t').chain(["", ""]);
            let mut next = || rest.next().unwrap_or("");
            Entry { url: u.into(), title: next().into(), time: next().parse().unwrap_or(0), place: next().into() }
        })
        .collect()
}

/// Id, then name and folder in the title column.
fn read_extensions(rows: Vec<Entry>) -> Vec<Installed> {
    rows.into_iter().filter_map(|e| {
        let (dir, name) = e.title.split_once('|')?;
        // a leading '!' marks one that is switched off
        let (on, dir) = dir.strip_prefix('!').map_or((true, dir), |d| (false, d));
        Some(Installed { id: e.url, name: name.into(), dir: dir.into(), on })
    }).collect()
}

/// "Always start private", read before there is a `Store`.
pub fn always_private(dir: &Path) -> bool {
    fs::read_to_string(dir.join("settings.txt")).is_ok_and(|t| t.lines().any(|l| l == format!("{}\t1", Setting::StartPrivate.info().key)))
}

impl Store {
    pub fn load(dir: PathBuf, private: bool) -> Self {
        let read = |f: &str| parse(&read_file(&dir.join(f)).unwrap_or_default());
        let (bookmarks, history) = (all_shallow(read("bookmarks.txt")), read("history.txt"));
        let jars = if private { vec![] } else { read("containers.txt") };
        let followed = if private { vec![] } else { read("follow.txt") };
        let (extensions, engines) = (read_extensions(read("extensions.txt")), read("engines.txt"));
        let mut s = Self { settings: Settings::default(), texts: Texts::new(), private, dir, bookmarks, history, extensions, pins: vec![], engines, tags: BTreeMap::new(), followed, jars };
        s.reload("tags.txt");
        s.reload("pinned.txt");
        s.read_settings();
        s
    }

    /// Forget pages that are too old, or too many. `now` is in seconds since 1970.
    pub fn trim_history(&mut self, now: u64) {
        if self.private {
            return;
        }
        self.again("history.txt");
        let before = self.history.len();
        let days = KEEP_DAYS.get(self.settings.get(Setting::Keep)).copied().unwrap_or(0);
        if days > 0 {
            self.history.retain(|e| e.time + days * 86_400 > now);
        }
        self.history.retain(|e| e.url.len() <= URL_MAX); // from before there was a limit
        self.history.drain(..self.history.len().saturating_sub(HISTORY_MAX));
        if self.history.len() != before {
            self.save("history.txt", &self.history);
        }
    }

    /// A file or folder among the user's data.
    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    pub fn tag(&self, url: &str) -> &str {
        self.tags.get(url).map_or("", String::as_str)
    }

    pub fn set_tag(&mut self, url: &str, text: &str) {
        self.reload("tags.txt");
        if text.is_empty() { self.tags.remove(url); } else { self.tags.insert(url.into(), text.into()); }
        let rows: Vec<Entry> = self.tags.iter().map(|(u, t)| Entry::new(u, t)).collect();
        self.save("tags.txt", &rows);
    }

    /// `None`: it can't be read now.
    pub fn look(&self, name: &str) -> Option<Vec<Entry>> {
        read_file(&self.dir.join(name)).map(|t| parse(&t))
    }

    pub fn read(&self, name: &str) -> Vec<Entry> {
        self.look(name).unwrap_or_default()
    }

    /// Whether what is in memory lacks what is in this file.
    pub fn unread(&self, name: &str) -> bool {
        unread(&self.dir.join(name))
    }

    /// Before a change to something that is only read at the start: if that failed, read it now.
    pub fn again(&mut self, name: &str) {
        if self.unread(name) {
            self.reload(name);
        }
    }

    /// Before a list that only grows is saved: when its file couldn't be read at the start, what is in there comes first.
    pub fn late(&self, name: &str, list: &mut Vec<Entry>) {
        if self.unread(name) {
            list.splice(0..0, self.read(name));
        }
    }

    /// Change a file that another window may have changed too. Hands back the old rows and the new ones,
    /// or nothing when it can't be read: then it stays as it is.
    pub fn change(&self, name: &str, f: impl FnOnce(&mut Vec<Entry>)) -> Option<(Vec<Entry>, Vec<Entry>)> {
        let Some(old) = self.look(name) else {
            not_saved(&self.dir.join(name));
            return None;
        };
        let mut new = old.clone();
        f(&mut new);
        self.save(name, &new);
        Some((old, new))
    }

    fn read_settings(&mut self) {
        let rows = self.read("settings.txt");
        if !rows.is_empty() {
            self.texts.clear(); // an empty one isn't in the file
        }
        for e in rows {
            if TEXTS.contains(&e.url.as_str()) {
                self.texts.insert(e.url, e.title);
            } else {
                self.settings.read(&e.url, &e.title);
            }
        }
    }

    fn save_settings(&self) {
        let mut rows: Vec<Entry> = self.settings.lines().into_iter().map(|(name, v)| Entry::new(name, v.to_string())).collect();
        rows.extend(self.texts.iter().filter(|t| !t.1.is_empty()).map(|(k, v)| Entry::new(k, v)));
        self.save("settings.txt", &rows);
    }

    pub fn text(&self, name: &str) -> &str {
        self.texts.get(name).map_or("", String::as_str)
    }

    pub fn set_text(&mut self, name: &str, value: &str) {
        self.read_settings();
        self.texts.insert(name.into(), value.into());
        self.save_settings();
    }

    /// To put back with `swap_settings`.
    pub fn copy_settings(&self) -> (Settings, Texts) {
        (self.settings.clone(), self.texts.clone())
    }

    pub fn into_settings(self) -> (Settings, Texts) {
        (self.settings, self.texts)
    }

    /// Put other settings in place, or the ones Aqualite comes with. Hands back what it was, for undoing.
    pub fn swap_settings(&mut self, to: Option<(Settings, Texts)>) -> (Settings, Texts) {
        self.again("settings.txt");
        let (settings, texts) = to.unwrap_or_default();
        let old = (std::mem::replace(&mut self.settings, settings), std::mem::replace(&mut self.texts, texts));
        self.save_settings();
        old
    }

    /// Name and address of the search engine in use.
    pub fn engine(&self) -> (&str, &str) {
        let own = if self.private { [None, Some(1), Some(2), Some(5)][self.settings.get(Setting::PrivateEngine).min(3)] } else { None };
        match own.unwrap_or(self.settings.get(Setting::Engine)) {
            OWN_ENGINE if self.text("search").is_empty() => ENGINES[0],
            OWN_ENGINE => (host(self.text("search")), self.text("search")),
            i => ENGINES[i],
        }
    }

    /// False when that wasn't possible; the user knows it then.
    pub fn save(&self, name: &str, items: &[Entry]) -> bool {
        let ok = save_file(&self.dir.join(name), &items.iter().map(line).collect::<String>());
        if ok {
            changed(name);
        }
        ok
    }

    /// Another window wrote this file. What is in memory stays when it can't be read.
    pub fn reload(&mut self, name: &str) {
        if name == "settings.txt" {
            return self.read_settings();
        }
        if !["bookmarks.txt", "history.txt", "tags.txt", "engines.txt", "containers.txt", "follow.txt", "extensions.txt", "pinned.txt"].contains(&name) {
            return;
        }
        let Some(rows) = self.look(name) else { return };
        match name {
            "bookmarks.txt" => self.bookmarks = all_shallow(rows),
            "history.txt" => self.history = rows,
            "tags.txt" => self.tags = rows.into_iter().map(|e| (e.url, e.title)).collect(),
            "engines.txt" => self.engines = rows,
            "containers.txt" => self.jars = rows,
            "follow.txt" => self.followed = rows,
            "pinned.txt" => self.pins = rows.into_iter().map(|e| e.url).collect(),
            _ => self.extensions = read_extensions(rows),
        }
    }

    /// Its icon in the toolbar, as the last one, or no longer there.
    pub fn pin(&mut self, id: &str, on: bool) {
        let new = self.change("pinned.txt", |list| {
            let there = list.iter().any(|e| e.url == id);
            if on && !there {
                list.push(Entry::new(id, ""));
            } else if !on {
                list.retain(|e| e.url != id);
            }
        });
        if let Some((_, new)) = new {
            self.pins = new.into_iter().map(|e| e.url).collect();
        }
    }

    pub fn set_extensions(&mut self, list: Vec<Installed>) {
        self.extensions = list;
        // '|' can't be part of a Windows path
        let rows: Vec<Entry> = self.extensions.iter().map(|e| Entry::new(&e.id, format!("{}{}|{}", if e.on { "" } else { "!" }, e.dir.display(), e.name))).collect();
        self.save("extensions.txt", &rows);
    }

    pub fn set(&mut self, s: Setting, v: usize) {
        self.read_settings(); // a private window may have changed another one
        self.settings.set(s, v);
        self.save_settings();
    }

    /// The tabs to bring back next time. The one that was in front has a time.
    pub fn save_tabs(&self, tabs: &[Entry]) -> bool {
        self.private || self.save("tabs.txt", tabs)
    }

    pub fn load_tabs(&self) -> Vec<Entry> {
        if self.private { vec![] } else { self.read("tabs.txt") }
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|b| b.url == url)
    }

    /// Change the bookmarks. Reads them again first, because another window has its own copy. Hands back the old list,
    /// or nothing when they can't be read: then they stay as they are.
    pub fn change_bookmarks(&mut self, f: impl FnOnce(&mut Vec<Entry>)) -> Option<Vec<Entry>> {
        let (old, new) = self.change("bookmarks.txt", |list| {
            *list = all_shallow(std::mem::take(list));
            f(list);
            *list = all_shallow(std::mem::take(list));
        })?;
        self.bookmarks = new;
        Some(old)
    }

    /// Swap a bookmark with its neighbour in the same folder: -1 is up, 1 is down.
    pub fn move_bookmark(&mut self, url: &str, by: isize) {
        self.change_bookmarks(|list| {
            let Some(i) = list.iter().position(|b| b.url == url) else { return };
            let same: Vec<usize> = (0..list.len()).filter(|&n| list[n].place == list[i].place).collect();
            let at = same.iter().position(|&n| n == i).unwrap_or(0);
            if let Some(&n) = at.checked_add_signed(by).and_then(|n| same.get(n)) {
                list.swap(i, n);
            }
        });
    }

    /// Put something in the bar before something else there, or behind everything.
    pub fn place_mark(&mut self, what: &Mark, before: Option<&Mark>) {
        if before == Some(what) {
            return;
        }
        self.change_bookmarks(|list| {
            let (mut these, mut rest): (Vec<_>, Vec<_>) = list.drain(..).partition(|b| what.holds(b));
            if let Mark::Page(_) = what {
                these.iter_mut().for_each(|b| b.place.clear());
            }
            let at = before.and_then(|b| b.spot(&rest)).unwrap_or(rest.len());
            rest.splice(at..at, these);
            *list = rest;
        });
    }

    /// By name, leaving other folders alone. Hands back the old list.
    pub fn sort_bookmarks(&mut self, folder: &str) -> Option<Vec<Entry>> {
        self.change_bookmarks(|list| {
            let mut these: Vec<Entry> = list.iter().filter(|b| b.place == folder).cloned().collect();
            these.sort_by_key(|b| b.title.to_lowercase());
            // in the same spots, so that folders in the bar stay where they are
            list.iter_mut().filter(|b| b.place == folder).zip(these).for_each(|(old, new)| *old = new);
        })
    }

    /// Put a page in a folder, or in the bar when that has no name. A page has one place.
    pub fn bookmark(&mut self, url: &str, title: &str, folder: &str) -> Option<Vec<Entry>> {
        self.change_bookmarks(|list| {
            let old = list.iter().position(|b| b.url == url);
            if old.is_some_and(|i| list[i].place == folder) {
                return;
            }
            // behind the others, or the folder would move along to where this one was
            let e = old.map_or_else(|| Entry::new(url, title), |i| list.remove(i));
            list.push(Entry { place: folder.into(), ..e });
        })
    }

    pub fn remove_bookmark(&mut self, url: &str) -> Option<Vec<Entry>> {
        self.change_bookmarks(|list| list.retain(|b| b.url != url))
    }

    /// The folders in the order they came, without "Read later". A folder comes before those inside it.
    pub fn folders(&self) -> Vec<&str> {
        let mut out: Vec<&str> = vec![];
        for b in self.bookmarks.iter().filter(|b| !b.place.is_empty() && b.place != LATER) {
            let ends = b.place.match_indices(INSIDE).map(|m| m.0).chain([b.place.len()]);
            for f in ends.map(|n| &b.place[..n]) {
                if !f.is_empty() && !out.contains(&f) {
                    out.push(f);
                }
            }
        }
        out
    }

    /// Only those directly in this one, or in none when it has no name.
    pub fn folders_in(&self, of: &str) -> Vec<&str> {
        self.folders().into_iter().filter(|f| f.rsplit_once(INSIDE).map_or("", |f| f.0) == of).collect()
    }

    /// Leave one of each page: "http" or "https", "www" and a slash at the end make no difference. Hands back the old list.
    pub fn remove_doubles(&mut self) -> Option<Vec<Entry>> {
        self.change_bookmarks(|list| {
            let mut seen = HashSet::new();
            list.retain(|b| seen.insert(b.url.split_once("://").map_or(&*b.url, |x| x.1).trim_start_matches("www.").trim_end_matches('/').to_string()));
        })
    }

    /// Add the bookmarks from another browser's `Bookmarks` file or an exported HTML file. Hands back the old list,
    /// which is nothing when ours can't be read. `None`: there are no bookmarks in that file.
    pub fn import(&mut self, file: &Path) -> Option<Option<Vec<Entry>>> {
        let data = fs::read(file).ok()?;
        let found = match serde_json::from_slice(&data) {
            Ok(json) => from_json(&json),
            Err(_) => from_html(&String::from_utf8_lossy(&data))?,
        };
        Some(self.change_bookmarks(|list| {
            let mut known: HashSet<String> = list.iter().map(|b| b.url.clone()).collect();
            list.extend(found.into_iter().filter(|e| ["http://", "https://", "javascript:"].iter().any(|p| e.url.starts_with(p)) && known.insert(e.url.clone())));
        }))
    }

    /// The file every browser can read.
    pub fn export(&self) -> String {
        let link = |b: &Entry| format!("    <DT><A HREF=\"{}\">{}</A>\n", escape(&b.url), escape(&b.title));
        let mut out = String::from("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n");
        let list = |f: &str| self.bookmarks.iter().filter(|b| b.place == f).map(link).collect::<String>();
        fn folder(s: &Store, f: &str, list: &dyn Fn(&str) -> String) -> String {
            let inside: String = s.folders_in(f).into_iter().map(|f| folder(s, f, list)).collect();
            format!("    <DT><H3>{}</H3>\n    <DL><p>\n{}{inside}    </DL><p>\n", escape(leaf(f)), list(f))
        }
        out += &list("");
        out.extend(self.folders_in("").into_iter().chain([LATER]).map(|f| folder(self, f, &list)));
        out + "</DL><p>\n"
    }

    /// One page for each of the sites visited most.
    pub fn most_visited(&self, max: usize) -> Vec<&Entry> {
        let marks: HashSet<&str> = self.bookmarks.iter().map(|b| b.url.as_str()).collect();
        let mut sites: HashMap<&str, (usize, &Entry)> = HashMap::new();
        for e in self.history.iter().filter(|e| !marks.contains(e.url.as_str())) {
            let s = sites.entry(host(&e.url)).or_insert((0, e));
            s.0 += 1;
            // the front page stands for its site, else the last page there
            if s.1.url.trim_end_matches('/').matches('/').count() > 2 {
                s.1 = e;
            }
        }
        let mut all: Vec<_> = sites.into_values().collect();
        all.sort_by_key(|(n, e)| (std::cmp::Reverse(*n), std::cmp::Reverse(e.time)));
        all.into_iter().take(max).map(|x| x.1).collect()
    }

    /// Hands back what was added, if anything.
    pub fn visit(&mut self, url: &str, title: &str, time: u64) -> Option<Entry> {
        if self.private || self.settings.get(Setting::Keep) == KEEP_NONE || url.len() > URL_MAX || !(url.starts_with("http://") || url.starts_with("https://")) || self.history.last().is_some_and(|e| e.url == url) {
            return None;
        }
        let e = Entry { time, ..Entry::new(url, title.chars().take(TITLE_MAX).collect::<String>()) };
        let file = self.dir.join("history.txt");
        if patiently(|| fs::OpenOptions::new().create(true).append(true).open(&file)).and_then(|mut f| f.write_all(line(&e).as_bytes())).is_err() {
            not_saved(&file);
        }
        self.history.push(e.clone());
        if self.history.len() > HISTORY_MAX * 2 {
            self.trim_history(time);
        }
        Some(e)
    }

    /// Change the history file, which another window may have added to. Hands back the old list, or nothing when it can't be read.
    pub fn change_history(&mut self, f: impl FnOnce(&mut Vec<Entry>)) -> Option<Vec<Entry>> {
        let (old, new) = self.change("history.txt", f)?;
        self.history = new;
        Some(old)
    }

    /// The full address of a site the user knows, and how often they went there. 0 when it must not load by itself.
    /// "youtube.com" is only a detour to www.youtube.com.
    pub fn known(&self, url: &str) -> (String, usize) {
        let site = host(url);
        let Some(path) = url.strip_prefix("https://").and_then(|u| u.strip_prefix(site)) else { return (url.into(), 0) };
        let front = path.is_empty() || path == "/";
        let www = format!("www.{site}");
        let (mut with, mut without, mut marked) = (0, 0, false);
        for (e, mark) in self.bookmarks.iter().map(|e| (e, true)).chain(self.history.iter().map(|e| (e, false))) {
            let Some(rest) = e.url.strip_prefix("https://") else { continue };
            let count = if let Some(end) = rest.strip_prefix(&www) && (front && end.starts_with('/') || end == path) {
                &mut with
            } else if let Some(end) = rest.strip_prefix(site) && (front && end.starts_with('/') || end == path) {
                &mut without
            } else {
                continue;
            };
            *count += 1;
            marked |= mark;
        }
        let url = if with > 0 && without == 0 { format!("https://{www}{path}") } else { url.into() };
        // what follows a "?" can do something, not only show it, and a file would be downloaded
        let low = path.to_ascii_lowercase();
        let quiet = !path.contains('?') && !RISKY.split(',').any(|w| low.contains(w)) && !path.rsplit('/').next().is_some_and(|f| f.contains('.'));
        (url, if !quiet { 0 } else if marked { OFTEN } else { with + without })
    }

    /// Finish what is being typed from bookmarks, then recent history. Completes the site name
    /// first; the path is only completed once a `/` has been typed.
    pub fn complete(&self, typed: &str) -> Option<String> {
        if typed.is_empty() || typed.contains(' ') {
            return None;
        }
        let want = typed.to_ascii_lowercase();
        self.bookmarks.iter().chain(self.history.iter().rev()).find_map(|e| {
            let rest = e.url.split_once("://")?.1;
            let rest = if want.starts_with("www.") { rest } else { rest.strip_prefix("www.").unwrap_or(rest) };
            let end = if typed.contains('/') { rest.len() } else { rest.find('/').unwrap_or(rest.len()) };
            let cand = &rest[..end];
            let head = cand.get(..typed.len())?;
            (cand.len() > typed.len() && head.to_ascii_lowercase() == want).then(|| format!("{typed}{}", &cand[typed.len()..]))
        })
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The place of a folder in another one.
fn inside(place: &str, name: &str) -> String {
    shallow(&if place.is_empty() || name.is_empty() { format!("{place}{name}") } else { format!("{place}{INSIDE}{name}") }).into()
}

/// The bookmarks in the file of Chrome and its relatives. Folders in folders become one: "News / Tech".
fn from_json(json: &serde_json::Value) -> Vec<Entry> {
    fn walk(v: &serde_json::Value, place: &str, out: &mut Vec<Entry>) {
        for c in v["children"].as_array().into_iter().flatten() {
            let name = c["name"].as_str().unwrap_or("");
            if let Some(url) = c["url"].as_str() {
                out.push(Entry { place: place.into(), ..Entry::new(url, name) });
            } else {
                walk(c, &inside(place, name), out);
            }
        }
    }
    let mut out = vec![];
    for (root, place) in [("bookmark_bar", ""), ("other", "Other bookmarks"), ("synced", "Other bookmarks")] {
        walk(&json["roots"][root], place, &mut out);
    }
    out
}

/// The bookmarks in an HTML file, the way every browser exports them.
fn from_html(text: &str) -> Option<Vec<Entry>> {
    if !text.to_ascii_uppercase().contains("NETSCAPE-BOOKMARK") {
        return None;
    }
    let plain = |s: &str| s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&");
    // the bookmarks bar is a folder in there, but not here
    let (mut out, mut path, mut next) = (vec![], Vec::<Rc<str>>::new(), String::new());
    for tag in text.split('<').skip(1) {
        let Some((tag, inner)) = tag.split_once('>') else { continue };
        let upper = tag.to_ascii_uppercase();
        if upper.starts_with("H3") {
            next = if upper.contains("PERSONAL_TOOLBAR_FOLDER=\"TRUE\"") { String::new() } else { plain(inner.trim()) };
        } else if upper.starts_with("DL") {
            let around = path.last().cloned().unwrap_or_default();
            let place = inside(&around, &std::mem::take(&mut next));
            path.push(if place == *around { around } else { place.into() }); // shared, however deep it goes
        } else if upper.starts_with("/DL") {
            path.pop();
        } else if let (true, Some(at)) = (upper.starts_with("A "), upper.find("HREF=\"")) {
            let place = path.last().map_or(String::new(), |p| p.to_string());
            out.push(Entry { place, ..Entry::new(plain(tag[at + 6..].split('"').next().unwrap_or("")), plain(inner.trim())) });
        }
    }
    Some(out)
}

/// Other browsers on this PC whose bookmarks can be brought over: name and file.
pub fn import_sources() -> Vec<(&'static str, PathBuf)> {
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
    let roaming = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default());
    [("Chrome", "Google\\Chrome"), ("Brave", "BraveSoftware\\Brave-Browser"), ("Edge", "Microsoft\\Edge"), ("Vivaldi", "Vivaldi")].into_iter()
        .map(|(name, dir)| (name, base.join(dir).join("User Data\\Default\\Bookmarks")))
        .chain([("Opera", "Opera Stable"), ("Opera GX", "Opera GX Stable")].into_iter()
            .flat_map(|(name, dir)| ["Bookmarks", "Default\\Bookmarks"].map(|f| (name, roaming.join("Opera Software").join(dir).join(f)))))
        .filter(|x| x.1.is_file()).collect()
}

/// The address of a file on this PC.
pub fn file_url(path: &str) -> String {
    format!("file:///{}", path.replace('%', "%25").replace('#', "%23").replace('?', "%3F").replace('\\', "/"))
}

/// Host of an http(s) URL, lower case, without credentials or port.
pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or("", |x| x.1);
    let auth = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    let h = auth.rsplit_once('@').map_or(auth, |x| x.1);
    if h.starts_with('[') { h.split_inclusive(']').next().unwrap_or(h) } else { h.split(':').next().unwrap_or(h) }
}

/// What the address bar text means: a page to open, or words to search for.
pub fn resolve(input: &str, search: &str) -> Option<String> {
    let t = input.trim();
    if t.is_empty() {
        return None;
    }
    let lower = t.to_ascii_lowercase();
    if ["http://", "https://", "file:///", "view-source:"].iter().any(|p| lower.starts_with(p)) || lower == "about:blank" {
        return Some(t.into());
    }
    if !t.contains(char::is_whitespace) && !t.contains("://") {
        let auth = &t[..t.find(['/', '?', '#']).unwrap_or(t.len())];
        let (name, port) = auth.split_once(':').unwrap_or((auth, ""));
        let name = name.to_ascii_lowercase();
        let ip = name.parse::<std::net::Ipv4Addr>().is_ok();
        let labels = |n: &str| n.split('.').all(|l| !l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_'));
        let tld = name.rsplit('.').next().is_some_and(|l| l.chars().count() >= 2 && l.chars().any(char::is_alphabetic));
        let port_ok = port.chars().all(|c| c.is_ascii_digit());
        // "nas/": the slash says that a single word is a machine at home
        if port_ok && (name == "localhost" || ip || (labels(&name) && !name.contains('.') && !lower.starts_with('/') && lower.ends_with('/') && auth.len() + 1 == t.len())) {
            return Some(format!("http://{t}"));
        }
        // shortcut: sites without https need "http://" typed out, add a fallback if that gets annoying
        const FILES: [&str; 14] = ["js", "json", "exe", "txt", "toml", "yaml", "yml", "xml", "html", "css", "jpg", "png", "pdf", "cpp"];
        let file = t.len() == name.len() && FILES.iter().any(|f| name.ends_with(&format!(".{f}")));
        if port_ok && name.contains('.') && tld && labels(&name) && !file {
            return Some(format!("https://{t}"));
        }
    }
    Some(self::search(t, search))
}

/// Any text as part of a query.
pub fn escape_query(t: &str) -> String {
    t.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// "%20" and the like as the letters they stand for. In a query, "+" is a space.
pub fn unescape(text: &str, query: bool) -> Option<String> {
    let (mut out, mut bytes) = (vec![], text.bytes());
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'+' if query => b' ',
            b'%' => u8::from_str_radix(&format!("{}{}", bytes.next()? as char, bytes.next()? as char), 16).ok()?,
            _ => b,
        });
    }
    String::from_utf8(out).ok()
}

/// The address of a search for `t`.
pub fn search(t: &str, engine: &str) -> String {
    // the words go in the place of "%s", or at the end
    let (before, after) = engine.split_once("%s").unwrap_or((engine, ""));
    let mut q = String::from(before);
    for b in t.trim().bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => q.push(b as char),
            b' ' => q.push('+'),
            _ => q.push_str(&format!("%{b:02X}")),
        }
    }
    q + after
}

/// Holds a file as another program could: nobody can read it, but another one can take its place.
#[cfg(test)]
pub fn held(file: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new().read(true).share_mode(4).open(file).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_that_cannot_be_read() {
        let dir = std::env::temp_dir().join(format!("aqualite-held-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let old = "https://old.com/\told\t5\n";
        let files = ["bookmarks.txt", "history.txt", "notes.txt", "tags.txt", "containers.txt", "closed.txt"];
        files.iter().for_each(|f| fs::write(dir.join(f), old).unwrap());
        let now = |f: &str| fs::read_to_string(dir.join(f)).unwrap();
        let mut s = Store::load(dir.clone(), false);
        let all: Vec<_> = files.iter().map(|f| held(&dir.join(f))).collect();
        assert!(s.bookmark("https://new.com/", "new", "").is_none() && s.change_history(|l| l.clear()).is_none() && s.change("notes.txt", |l| l.clear()).is_none());
        s.set_tag("https://new.com/", "x");
        assert_eq!((s.bookmarks.len(), s.history.len()), (1, 1)); // what is in memory stays
        let mut late = Store::load(dir.clone(), false); // and one that never saw them
        assert!(late.jars.is_empty() && late.unread("containers.txt") && !late.save("containers.txt", &[Entry::new("1", "x")]));
        let mut closed = late.read("closed.txt");
        closed.push(Entry::new("https://new.com/", "new"));
        drop(all);
        files.iter().for_each(|f| assert_eq!(now(f), old, "{f}"));
        // it goes on as soon as they can be read
        late.again("containers.txt");
        late.late("closed.txt", &mut closed);
        assert_eq!((late.jars.len(), closed.len(), closed[0].url.as_str()), (1, 2, "https://old.com/"));
        assert_eq!(s.bookmark("https://new.com/", "new", "").map(|old| old.len()), Some(1));
        assert_eq!(now("bookmarks.txt"), format!("{old}https://new.com/\tnew\n"));
        // one that isn't there yet is no trouble
        assert!(s.look("engines.txt").is_some_and(|l| l.is_empty()) && !s.unread("engines.txt"));
        // the settings in memory are the ones Aqualite comes with, so they must not be written either
        s.set(Setting::Engine, 2);
        let hold = held(&dir.join("settings.txt"));
        let mut late = Store::load(dir.clone(), false);
        late.set(Setting::Bar, 0);
        late.swap_settings(None);
        drop(hold);
        assert!(now("settings.txt").contains("engine\t2"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_user_hears_what_is_not_saved() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("aqualite-full-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut s = Store::load(dir.clone(), false);
        s.bookmark("https://a.com/", "a", "");
        // others may read it, but nobody can put another in its place
        let hold = fs::OpenOptions::new().read(true).share_mode(1).open(dir.join("bookmarks.txt")).unwrap();
        s.bookmark("https://b.com/", "b", "");
        s.bookmark("https://c.com/", "c", "");
        assert_eq!((crate::ask::waiting(), fs::read_to_string(dir.join("bookmarks.txt")).unwrap().lines().count()), (1, 1));
        drop(hold);
        assert!(s.save("bookmarks.txt", &s.bookmarks) && TOLD.with_borrow(HashSet::is_empty));
        assert!(!save_file(&dir.join("missing").join("x.txt"), ""));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn known_sites() {
        let mut s = Store::load(std::env::temp_dir().join("aqualite-none"), true);
        s.history = ["https://www.tube.com/watch?v=1", "https://www.tube.com/", "https://www.tube.com/a", "https://both.com/", "https://www.both.com/", "http://plain.com/",
            "https://x.com/out?a", "https://x.com/out?a", "https://x.com/out?a", "https://x.com.bad/"].map(|u| Entry::new(u, "")).into();
        s.bookmarks = ["https://mark.com/page", "https://mark.com/a.zip", "https://mark.com/LogOut"].map(|u| Entry::new(u, "")).into();
        let k = |u: &str| { let (url, times) = s.known(u); format!("{url} {times}") };
        assert_eq!(k("https://tube.com"), "https://www.tube.com 3");
        assert_eq!(k("https://tube.com/a"), "https://www.tube.com/a 1");
        assert_eq!(k("https://both.com"), "https://both.com 2");
        assert_eq!(k("https://plain.com"), "https://plain.com 0");
        assert_eq!(k("https://x.com"), "https://x.com 3");
        assert_eq!(k("https://x.com/out?a"), "https://x.com/out?a 0");
        assert_eq!(k("https://mark.com/page"), "https://mark.com/page 3");
        assert_eq!(k("https://mark.com/a.zip"), "https://mark.com/a.zip 0");
        assert_eq!(k("https://mark.com/LogOut"), "https://mark.com/LogOut 0");
        assert_eq!(k("https://new.com"), "https://new.com 0");
    }

    #[test]
    fn order_of_bookmarks() {
        let dir = std::env::temp_dir().join(format!("aqualite-order-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut s = Store::load(dir.clone(), true);
        s.change_bookmarks(|l| *l = [("c", ""), ("x", "F"), ("B", ""), ("a", "")].map(|(t, p)| Entry { url: format!("https://{t}/"), title: t.into(), place: p.into(), ..Entry::new("", "") }).into());
        let names = |s: &Store| s.bookmarks.iter().map(|b| b.title.as_str()).collect::<String>();
        s.move_bookmark("https://B/", -1);
        assert_eq!(names(&s), "Bxca");
        s.move_bookmark("https://B/", -1);
        s.move_bookmark("https://x/", 1);
        assert_eq!(names(&s), "Bxca");
        s.sort_bookmarks("");
        assert_eq!(names(&s), "axBc");
        let (page, folder) = (|u: &str| Mark::Page(format!("https://{u}/")), Mark::Folder("F".into()));
        s.bookmark("https://y/", "y", "F / G");
        s.place_mark(&folder, Some(&page("a")));
        assert_eq!(names(&s), "xyaBc");
        s.place_mark(&page("c"), Some(&folder));
        assert_eq!(names(&s), "cxyaB");
        s.place_mark(&folder, Some(&folder));
        s.place_mark(&page("c"), None);
        assert_eq!(names(&s), "xyaBc");
        s.place_mark(&page("y"), Some(&page("B")));
        assert_eq!(names(&s), "xayBc");
        assert_eq!(s.bookmarks[2].place, "");
        s.bookmark("https://a/", "", "F");
        assert_eq!((names(&s).as_str(), s.bookmarks[4].title.as_str()), ("xyBca", "a"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn address_bar() {
        const SEARCH: &str = ENGINES[0].1;
        let r = |s| resolve(s, SEARCH).unwrap();
        assert_eq!(r("example.com"), "https://example.com");
        assert_eq!(r(" example.com:8080/a?b "), "https://example.com:8080/a?b");
        assert_eq!(r("localhost:3000"), "http://localhost:3000");
        assert_eq!(r("192.168.1.1/admin"), "http://192.168.1.1/admin");
        assert_eq!(r("nas/"), "http://nas/");
        assert_eq!(r("node.js/x"), "https://node.js/x");
        assert_eq!(r("HTTPS://x.org"), "HTTPS://x.org");
        for s in ["rust lang", "what is 3.14", "3.14", "javascript:alert(1)", "c++", "ms-settings://x", "a..b", "node.js", "and/or", "/"] {
            assert!(r(s).starts_with(SEARCH), "{s}");
        }
        assert_eq!(r("a&b ש"), format!("{SEARCH}a%26b+%D7%A9"));
        assert_eq!(resolve("  ", SEARCH), None);
        assert_eq!(search("a b", "https://x.com/?q=%s&l=1"), "https://x.com/?q=a+b&l=1");
    }

    #[test]
    fn often_visited() {
        let mut s = Store::load(std::env::temp_dir().join("aqualite-nothing-here"), true);
        s.history = [("https://a.com/x", 1), ("https://b.com/", 2), ("https://b.com/y", 3), ("https://a.com/z", 4), ("https://b.com/q", 5), ("https://c.com/", 6)].map(|(u, t)| Entry { time: t, ..Entry::new(u, "") }).into();
        assert_eq!(s.most_visited(2).iter().map(|e| e.url.as_str()).collect::<Vec<_>>(), ["https://b.com/", "https://a.com/z"]);
    }

    #[test]
    fn deep_folders() {
        let deep = |n: usize| (0..n).map(|i| i.to_string()).collect::<Vec<_>>().join(INSIDE);
        assert_eq!((shallow(&deep(DEEP)), shallow(&deep(DEEP + 1))), (deep(DEEP).as_str(), deep(DEEP).as_str()));
        assert_eq!(shallow(&"\u{5d0}".repeat(PLACE_MAX)).len(), PLACE_MAX);
        let html = format!("<!DOCTYPE NETSCAPE-Bookmark-file-1><DL>{}{}<A HREF=\"https://b.com/\">b</A>", "<H3>n</H3><DL><A HREF=\"https://a.com/\">a</A>".repeat(50_000), "</DL>".repeat(49_998));
        let found = from_html(&html).unwrap();
        assert_eq!((found.len(), found[49_999].place.matches(INSIDE).count(), found[50_000].place.as_str()), (50_001, DEEP - 1, "n / n"));

        let dir = std::env::temp_dir().join(format!("aqualite-deep-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("bookmarks.txt"), format!("https://a.com/\ta\t0\t{}\n", deep(100_000))).unwrap();
        let s = Store::load(dir.clone(), true);
        assert_eq!((s.bookmarks.len(), s.folders().len()), (1, DEEP));
        assert!(s.export().contains("https://a.com/"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn long_history() {
        let dir = std::env::temp_dir().join(format!("aqualite-long-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut s = Store::load(dir.clone(), false);
        s.settings.set(Setting::Keep, 0);
        assert!(s.visit(&format!("https://a.com/{}", "x".repeat(URL_MAX)), "a", 1).is_none());
        assert_eq!(s.visit("https://a.com/", &"\u{5d0}".repeat(9000), 1).unwrap().title.chars().count(), TITLE_MAX);
        s.history = vec![Entry::new("https://b.com/", ""); HISTORY_MAX * 2];
        s.visit("https://c.com/", "c", 2);
        assert_eq!((s.history.len(), s.read("history.txt").len()), (HISTORY_MAX, HISTORY_MAX));
        assert_eq!(s.history.last().unwrap().url, "https://c.com/");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn hosts() {
        assert_eq!(host("https://u:p@a.com:80/x"), "a.com");
        assert_eq!(host("https://a.com?x=@b.com"), "a.com");
        assert_eq!(host("http://[::1]:80/"), "[::1]");
        assert_eq!(host("about:blank"), "");
    }

    #[test]
    fn files_round_trip() {
        let dir = std::env::temp_dir().join(format!("aqualite-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut s = Store::load(dir.clone(), false);
        fs::write(dir.join("other"), r#"{"roots":{"bookmark_bar":{"type":"folder","children":[{"type":"url","name":"One","url":"https://one.com/"},
            {"type":"folder","name":"News","children":[{"type":"url","name":"Two","url":"https://two.com/"},{"type":"url","name":"js","url":"javascript:1"}]}]},
            "other":{"children":[{"type":"url","name":"again","url":"https://one.com/"}]}}}"#).unwrap();
        assert_eq!(s.import(&dir.join("other")), Some(Some(vec![])));
        assert_eq!(s.bookmarks, [Entry::new("https://one.com/", "One"), Entry { place: "News".into(), ..Entry::new("https://two.com/", "Two") }, Entry { place: "News".into(), ..Entry::new("javascript:1", "js") }]);
        s.remove_bookmark("javascript:1");
        s.bookmark("http://www.two.com", "2", "News / Tech / Old");
        assert_eq!((s.folders(), s.folders_in(""), s.folders_in("News"), leaf("News / Tech")), (vec!["News", "News / Tech", "News / Tech / Old"], vec!["News"], vec!["News / Tech"], "Tech"));
        assert!(within("News / Tech", "News") && within("News", "News") && !within("Newsy", "News") && !within("News", "News / Tech"));
        fs::write(dir.join("nested.html"), s.export()).unwrap();
        assert_eq!(from_html(&s.export()).unwrap().last().unwrap().place, "News / Tech / Old");
        s.remove_doubles();
        assert_eq!(s.bookmarks.len(), 2);
        s.bookmark("https://later.com/?a=1&b=2", "L <1>", LATER);
        assert_eq!(s.folders(), ["News"]);
        fs::write(dir.join("out.html"), s.export()).unwrap();
        let all = s.bookmarks.clone();
        s.change_bookmarks(|b| b.clear());
        assert_eq!(s.import(&dir.join("out.html")), Some(Some(vec![])));
        assert_eq!(s.bookmarks, all);
        assert_eq!(s.import(&dir.join("missing")), None);
        for u in ["https://one.com/", "https://two.com/", "https://later.com/?a=1&b=2"] {
            s.remove_bookmark(u);
        }
        let mut p = Store::load(dir.clone(), true);
        p.visit("https://secret.com/", "x", 1);
        p.save_tabs(&[Entry::new("https://secret.com/", "x")]);
        assert!(!dir.join("tabs.txt").exists() && !dir.join("history.txt").exists());
        s.visit("https://www.github.com/rust-lang/rust", "Rust\trepo\nx", 7);
        s.visit("https://www.github.com/rust-lang/rust", "again", 8);
        s.visit("about:blank", "no", 9);
        s.bookmark("https://a.com/", "A", "");
        let ext = Installed { id: "abc".into(), name: "A | B".into(), dir: "C:\\x y".into(), on: false };
        s.set(Setting::Engine, 2);
        s.set(Setting::Bar, 0);
        s.set(Setting::Saver, 2);
        s.set(Setting::Close, 900);
        s.set(Setting::Freeze, 7); // not one of the choices
        assert_eq!(s.settings.name(Setting::Saver), "Custom");
        s.set_extensions(vec![ext.clone()]);
        let t = Store::load(dir.clone(), false);
        assert_eq!(t.extensions, [ext]);
        assert!(t.pins.is_empty());
        for (id, on) in [("abc", true), ("def", true), ("abc", true), ("ghi", true), ("def", false), ("no", false)] {
            s.pin(id, on);
        }
        assert_eq!(s.pins, ["abc", "ghi"]);
        assert_eq!(Store::load(dir.clone(), false).pins, ["abc", "ghi"]);
        assert_eq!([Setting::Engine, Setting::Bar, Setting::Freeze, Setting::Close].map(|x| t.settings.get(x)), [2, 0, 1800, 900]);
        assert_eq!(t.engine().0, "Brave Search");
        assert_eq!(t.history, [Entry { url: "https://www.github.com/rust-lang/rust".into(), title: "Rust repo x".into(), time: 7, place: String::new() }]);
        assert!(t.is_bookmarked("https://a.com/"));
        assert_eq!(t.complete("Git").as_deref(), Some("Github.com"));
        assert_eq!(t.complete("github.com/ru").as_deref(), Some("github.com/rust-lang/rust"));
        assert_eq!(t.complete("zzz"), None);
        assert_eq!(t.complete("é"), None);
        s.change_history(|h| h.retain(|e| e.url != "https://www.github.com/rust-lang/rust"));
        s.remove_bookmark("https://a.com/");
        fs::write(dir.join("settings.txt"), "engine\t0\nsaver\t1\n").unwrap();
        let t = Store::load(dir.clone(), false);
        assert_eq!((t.settings.get(Setting::Freeze), t.settings.get(Setting::Close)), (300, 1800));
        assert!(t.history.is_empty() && t.bookmarks.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
}
