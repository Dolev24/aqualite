//! The browser's own pages: new tab, history, bookmarks, settings and so on. They are all one list box
//! with rows, drawn by us, so they cost no page process.
use super::{icons::Icon, *};
use crate::{commands::{COMMANDS, Command}, settings::{Control, GROUPS, Info, LIMITS, TABLE}};
use std::{collections::{HashMap, HashSet}, time::{SystemTime, UNIX_EPOCH}};
use windows::Win32::{Foundation::{FILETIME, SYSTEMTIME}, System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime}};

/// What happens when a row is clicked.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Act {
    /// Open these pages as a group with this name.
    Group(Vec<Entry>, String),
    None,
    Open(String),
    Switch(u32),
    /// A closed window, by its mark in `closed.txt`.
    Window(String),
    Extension(String),
    Set(Setting, usize),
    Do(Action),
    /// The same, from the command search, which remembers it.
    Command(Action),
    /// Show or hide the rest of a group of settings.
    Fold(&'static str),
    /// Look for this one on the Settings page.
    GoSetting(Setting),
    /// Show the bookmarks in this folder, or the first page again.
    Folder(Option<String>),
    Down(u32),
    Note(Entry),
    /// The choices for one site.
    Site(String),
    /// A theme that was saved.
    Look(String),
    Clear(usize),
    Copy(String),
    /// Put this in the address bar.
    Type(String),
}

/// What the ✕ at the end of a row, or the Delete key, takes away.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Gone {
    Bookmark(String),
    Folder(String),
    /// One visit.
    History(Entry),
    /// Every visit to a site.
    Site(String),
    Tab(u32),
    Extension(String),
    AdsAllowed(String),
    Hidden(String),
    Awake(String),
    /// A search the user added, by its short word.
    Engine(String),
    /// All cookies of a site.
    Cookies(String),
    Down(u32),
    Note(Entry),
    /// A theme that was saved.
    Look(String),
}

/// The rounding of the list under the address bar, and the room for the cross at the end of its rows.
pub(super) const DROP_ROUND: i32 = 12;
pub(super) const DROP_CROSS: i32 = 40;

#[derive(Clone, PartialEq)]
pub(super) enum Badge {
    Letter(char),
    Icon(Icon),
    /// The icon of the extension with this id.
    Extension(String),
}

#[derive(Clone)]
pub(super) struct Row {
    pub head: bool,
    /// Shown in a small square in front, so a site is found faster: its first letter.
    pub badge: Option<Badge>,
    pub title: String,
    pub note: String,
    pub right: String,
    /// `right` is drawn as a button.
    pub pill: bool,
    pub act: Act,
    pub on: Option<bool>,
    pub gone: Option<Gone>,
    /// Three dots in the place of the cross, which open a menu.
    pub more: bool,
    /// A line at the bottom, this many thousandths full.
    pub bar: Option<u16>,
    /// Next to others instead of under them.
    pub tile: bool,
    /// A picture of what it chooses.
    pub art: Option<Art>,
    /// A suggestion that Enter opens when none is chosen, so it looks chosen then.
    pub enter: bool,
    /// Words from the search engine, and how many bytes at their start were typed already.
    pub known: Option<usize>,
    /// Two next to each other where there is room.
    pub half: bool,
    /// The title gets up to three lines.
    pub long: bool,
}

impl Row {
    pub fn new(title: impl Into<String>, note: impl Into<String>, act: Act) -> Self {
        Self { head: false, badge: None, title: title.into(), note: note.into(), right: String::new(), pill: false, act, on: None, gone: None, more: false, bar: None, tile: false, art: None, half: false, long: false, enter: false, known: None }
    }

    pub fn head(title: impl Into<String>) -> Self {
        Self { head: true, ..Self::new(title, "", Act::None) }
    }

    fn page(e: &Entry, gone: Option<Gone>) -> Self {
        Self { gone, badge: initial(&e.url), ..Self::new(if e.title.is_empty() { &e.url } else { &e.title }, short(&e.url), Act::Open(e.url.clone())) }
    }

    pub fn button(title: impl Into<String>, note: impl Into<String>, name: impl Into<String>, act: Action) -> Self {
        Self { right: name.into(), pill: true, ..Self::new(title, note, Act::Do(act)) }
    }

    /// The button opens a list to choose from.
    pub fn opens_menu(&self) -> bool {
        matches!(self.act, Act::Do(Action::Choose(_) | Action::ImportMenu | Action::ClearFrom))
    }

    /// What a screen reader says.
    fn spoken(&self) -> String {
        let state = match (self.on, self.pill, &self.act) {
            _ if self.head => "heading".into(),
            _ if self.art.is_some() && self.on.is_some() => if self.on == Some(true) { "chosen".into() } else { String::new() },
            (Some(on), ..) => format!("switch, {}", if on { "on" } else { "off" }),
            (_, true, _) => format!("{}, button", self.right),
            _ if self.art == Some(Art::Tool) => "button".into(),
            _ => match self.bar {
                Some(b) if self.right.is_empty() => format!("{} percent", b / 10),
                _ => self.right.clone(),
            },
        };
        [self.title.trim_start_matches(draw::FROM_LEFT), &self.note, &state].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
    }
}

pub(super) fn short(url: &str) -> &str {
    url.split_once("://").map_or(url, |x| x.1).trim_end_matches('/')
}

/// Whether these lead to the same page: "www." makes no difference, and neither do capitals in the name of the site.
fn same_page(a: &str, b: &str) -> bool {
    fn parts(u: &str) -> (&str, &str, &str) {
        let (scheme, rest) = u.split_once("://").unwrap_or(("", u));
        let (site, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        (scheme, site.strip_prefix("www.").unwrap_or(site), path.trim_end_matches('/'))
    }
    let (a, b) = (parts(a), parts(b));
    a.0.eq_ignore_ascii_case(b.0) && a.1.eq_ignore_ascii_case(b.1) && a.2 == b.2
}

pub(super) fn initial(url: &str) -> Option<Badge> {
    let s = short(url);
    s.strip_prefix("www.").unwrap_or(s).chars().find(|c| c.is_alphanumeric()).and_then(|c| c.to_uppercase().next()).map(Badge::Letter)
}

/// What to call a site on its tile: "YouTube" for youtube.com when a title there spells it like that, else its address,
/// without the ".com" that would only be cut off.
/// Only a spelling of the address itself counts, so no site can take the name of another one.
fn site_name(host: &str, title: &str) -> String {
    let site = host.strip_prefix("www.").unwrap_or(host);
    let plain = || site.strip_suffix(".com").unwrap_or(site).to_string();
    let parts: Vec<&str> = site.split('.').collect();
    let name = match parts[..] {
        [name, _] => name,
        [language, name, _] if language.len() == 2 && name.len() > 3 => name,
        [name, second, country] if second.len() <= 3 && country.len() == 2 => name,
        _ => return plain(),
    };
    let words: Vec<&str> = title.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let same = |w: &[&str]| w.concat().eq_ignore_ascii_case(&name.replace('-', ""));
    (1..=3).flat_map(|n| words.windows(n)).find(|w| same(w)).map_or_else(plain, |w| w.join(" "))
}

/// The last `max` pages, each address once and without the one at `here`. Stops as soon as it has them.
fn newest<'a>(history: &'a [Entry], here: &str, max: usize) -> Vec<&'a Entry> {
    let mut out: Vec<&Entry> = vec![];
    for e in history.iter().rev() {
        if out.len() >= max {
            break;
        }
        if short(&e.url) != short(here) && !out.iter().any(|o| short(&o.url) == short(&e.url)) {
            out.push(e);
        }
    }
    out
}

/// The title of a page without the name of its site at the end, where its picture is shown anyway.
fn without_site(e: &Entry) -> &str {
    let short = e.title.strip_suffix(&site_name(host(&e.url), &e.title)).and_then(|t| t.strip_suffix([' '])).and_then(|t| t.strip_suffix(['-', '|', '\u{2013}', '\u{2014}', '\u{b7}', ':', '/']));
    short.map(str::trim_end).filter(|t| !t.is_empty()).unwrap_or(&e.title)
}

/// Pages to go on with, the last first: not the front page of a site, a search or a page that is opened
/// all the time, and no more than two of one site.
fn unfinished<'a>(history: &'a [Entry], skip: impl Fn(&Entry) -> bool, max: usize) -> Vec<&'a Entry> {
    let mut out: Vec<&Entry> = vec![];
    for e in history.iter().rev().take(500) {
        if out.len() >= max {
            break;
        }
        let page = short(&e.url).contains('/') && !e.url.contains("/search?") && !e.title.is_empty();
        if page && !out.iter().any(|o| o.url == e.url || o.title == e.title) && out.iter().filter(|o| host(&o.url) == host(&e.url)).count() < 2 && !skip(e) && history.iter().filter(|o| o.url == e.url).take(3).count() < 3 {
            out.push(e);
        }
    }
    out
}

/// The visited pages that fit best: opened often and not long ago, with sites whose name starts like this first.
fn likely<'a>(history: &'a [Entry], words: &[String], now: u64, max: usize) -> Vec<&'a Entry> {
    let mut all: HashMap<&str, (f64, &Entry)> = HashMap::new();
    for e in history.iter().filter(|e| matches(words, &e.title, &e.url)) {
        let days = now.saturating_sub(e.time) as f64 / 86_400.;
        let s = all.entry(short(&e.url)).or_insert((0., e));
        (s.0, s.1) = (s.0 + 1. / (1. + days / 7.), e);
    }
    for (url, s) in &mut all {
        if words.first().is_some_and(|w| url.trim_start_matches("www.").starts_with(w)) {
            s.0 += 100.;
        }
    }
    let mut all: Vec<_> = all.into_values().collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.time.cmp(&a.1.time)));
    all.into_iter().take(max).map(|x| x.1).collect()
}

fn words(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}

/// Every word has to be somewhere in the title or the address.
pub(super) fn matches(words: &[String], title: &str, url: &str) -> bool {
    let text = format!("{title} {url}").to_lowercase();
    words.iter().all(|w| text.contains(w))
}

/// Every word has to begin one of these.
fn begins(words: &[String], name: &str, also: &str) -> bool {
    let text = format!("{name} {also}").to_lowercase();
    let parts = |s: &str| s.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).map(String::from).collect::<Vec<_>>();
    let text = parts(&text);
    words.iter().flat_map(|w| parts(w)).all(|w| text.iter().any(|t| t.starts_with(&w)))
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// Seconds since 1970 as the clock on the wall.
fn local(t: u64) -> SYSTEMTIME {
    let ticks = (t + 11_644_473_600) * 10_000_000; // Windows counts from 1601
    let (mut utc, mut out) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 }, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut out);
    }
    out
}

fn month(d: &SYSTEMTIME) -> &'static str {
    MONTHS[(d.wMonth as usize).clamp(1, 12) - 1]
}

fn day(t: u64, now: u64) -> String {
    if t == 0 {
        return "Earlier".into();
    }
    let key = |s: SYSTEMTIME| (s.wYear, s.wMonth, s.wDay);
    let d = local(t);
    if key(d) == key(local(now)) {
        "Today".into()
    } else if key(d) == key(local(now.saturating_sub(86_400))) {
        "Yesterday".into()
    } else {
        format!("{}, {} {} {}", DAYS[d.wDayOfWeek as usize % 7], d.wDay, month(&d), d.wYear)
    }
}

/// "23 December".
pub(super) fn date(t: u64) -> String {
    let d = local(t);
    format!("{} {}", d.wDay, month(&d))
}

/// "14:02".
pub(super) fn time(t: u64) -> String {
    let d = local(t);
    format!("{:02}:{:02}", d.wHour, d.wMinute)
}

/// How long ago that was: "4 min ago".
fn ago(now: u64, t: u64) -> String {
    match now.saturating_sub(t) / 60 {
        0 => "Just now".into(),
        m @ 1..60 => format!("{m} min ago"),
        m @ 60..1440 => format!("{} ago", many(m as usize / 60, "hour")),
        m => format!("{} ago", many(m as usize / 1440, "day")),
    }
}

/// The time, and the day.
pub(super) fn clock(t: u64) -> (String, String) {
    let d = local(t);
    (time(t), format!("{} {}", DAYS[d.wDayOfWeek as usize % 7], date(t)))
}

/// 1284 as "1,284".
pub(super) fn thousands(n: u64) -> String {
    let s = n.to_string();
    let first = s.len() % 3;
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && i % 3 == first {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Heading and rows, when there are any.
pub(super) fn group(out: &mut Vec<Row>, name: impl Into<String>, rows: Vec<Row>) {
    if !rows.is_empty() {
        out.push(Row::head(name));
        out.extend(rows);
    }
}

/// On the Help page: icon, what it means.
const MEANINGS: [(Icon, &str, &str); 7] = [
    (icons::SLIDERS, "Settings for this site", "What it may use, and its cookies"),
    (icons::WARNING, "Not secure", "Don't type passwords there"),
    (icons::SHIELD, "Ads and trackers blocked", "Click it to allow ads on a site"),
    (icons::MOON, "Asleep", "Uses no memory. Loads when you open it"),
    (icons::SPEAKER, "Playing sound", "Click it to mute the tab"),
    (icons::PUZZLE, "Extensions", "Lights up where one can be added"),
    (icons::EYE_OFF, "Private window", "Keeps no history, and no cookies once closed"),
];

const TROUBLE: [(&str, &str, Act); 6] = [
    ("A page looks broken", "Click the shield and stop blocking there", Act::None),
    ("A tab loads again when I open it", "It was unloaded. Change Memory saver", Act::GoSetting(Setting::Saver)),
    ("Everything is too small", "Change Page size, or press Ctrl and +", Act::GoSetting(Setting::Zoom)),
    ("A site asks me to sign in again", "Look at Delete cookies when I exit", Act::GoSetting(Setting::ExitClear)),
    ("I want my old bookmarks", "From another browser, or a file", Act::Do(Action::ImportMenu)),
    ("Block a part of a page for good", "Then click what has to go. Esc stops", Act::Do(Action::HidePart)),
];

impl App {
    fn rows_for(&self, kind: Kind, query: &str) -> Vec<Row> {
        let w = words(query);
        match kind {
            Kind::Web if !self.engine_fault.is_empty() => vec![
                Row::button("The page engine didn't start", "Aqualite needs Microsoft WebView2", "Try again", Action::Reload),
                Row::button("Get WebView2", "Opens Microsoft's download page", "Open", Action::GetEngine),
                Row::button("Copy the error", self.engine_fault.clone(), "Copy", Action::CopyError),
            ],
            Kind::Web | Kind::Qr => vec![],
            Kind::Home => self.home_rows(),
            Kind::Marks => self.mark_rows(&w),
            Kind::History => self.history_rows(&w),
            Kind::Downloads => self.down_rows(&w),
            Kind::Notes => self.note_rows(),
            Kind::Extensions => self.extension_rows(),
            Kind::Settings => self.setting_rows(&w),
            Kind::Permissions => self.permission_rows(),
            Kind::Cookies => self.cookie_rows(&w),
            Kind::Check => self.check_rows(),
            Kind::Clear => self.clear_rows(),
            Kind::Memory => self.memory_rows(),
            Kind::Help => self.help_rows(&w),
        }
    }

    fn home_rows(&self) -> Vec<Row> {
        let tile = |r: Row| Row { tile: true, ..r };
        let (mut out, s) = (vec![], &self.store);
        if self.first_run {
            let mut rows = vec![];
            if s.bookmarks.is_empty() && !store::import_sources().is_empty() {
                rows.push(Row::button("Import bookmarks", "From Chrome, Edge and others on this PC", "Choose", Action::ImportMenu));
            }
            rows.push(self.setting_row(Setting::Engine));
            rows.push(Row::button("Make Aqualite the default browser", "Opens the Windows settings page", "Open", Action::MakeDefault));
            rows.push(Row::button("Hide these", "They stay in Settings", "Hide", Action::HideStart));
            group(&mut out, "Get started", rows);
        }
        if !self.last_tabs.is_empty() {
            let n = self.last_tabs.len();
            out.push(Row::button(if n == 1 { "Open last time's tab".into() } else { format!("Open last time's {n} tabs") }, "", "Open", Action::LastTabs));
        }
        // the bar already shows the bookmarks, except those to read later
        let bar = self.on(Setting::Bar);
        let later = s.bookmarks.iter().any(|b| b.place == LATER).then_some(LATER);
        let mut marks: Vec<Row> = s.folders_in("").into_iter().filter(|_| !bar).chain(later)
            .map(|f| tile(Row { badge: Some(Badge::Icon(icons::FOLDER)), ..Row::new(f, "", Act::Folder(Some(f.into()))) })).collect();
        marks.extend(s.bookmarks.iter().filter(|b| !bar && b.place.is_empty()).map(|b| tile(Row::page(b, Some(Gone::Bookmark(b.url.clone()))))));
        let top = if s.private || !self.on(Setting::Top) { vec![] } else { s.most_visited(self.home_room() - if bar { marks.len() } else { 0 }) };
        let top: Vec<Row> = top.into_iter().map(|e| {
            let site = host(&e.url);
            tile(Row { title: site_name(site, &e.title), gone: Some(Gone::Site(site.trim_start_matches("www.").into())), ..Row::page(e, None) })
        }).collect();
        if bar {
            out.extend(top.into_iter().chain(marks)); // what these are is plain without a heading
        } else {
            group(&mut out, "Bookmarks", marks);
            group(&mut out, "Most visited", top);
        }
        if self.on(Setting::Recent) && !s.private {
            let skip = |e: &Entry| self.tabs.iter().any(|t| t.url == e.url) || s.is_bookmarked(&e.url);
            let rows = unfinished(&s.history, skip, 6).into_iter()
                .map(|e| Row { half: true, title: without_site(e).into(), note: String::new(), right: ago(now(), e.time), ..Row::page(e, Some(Gone::History(e.clone()))) }).collect();
            group(&mut out, "Continue", rows);
        }
        out
    }

    fn mark_rows(&self, w: &[String]) -> Vec<Row> {
        let row = |b: &Entry| {
            let r = Row::page(b, Some(Gone::Bookmark(b.url.clone())));
            let note = match self.store.tag(&b.url) { "" => r.note.clone(), tag => format!("{}, {tag}", r.note) };
            Row { more: true, tile: w.is_empty() && self.on(Setting::MarkTiles), right: if w.is_empty() { String::new() } else { b.place.clone() }, note, ..r }
        };
        let all = &self.store.bookmarks;
        if !w.is_empty() {
            return all.iter().filter(|b| matches(w, &format!("{} {} {}", b.title, b.place, self.store.tag(&b.url)), &b.url)).map(row).collect();
        }
        let mut out = vec![];
        let folder = |f: &str| {
            let n = all.iter().filter(|b| store::within(&b.place, f)).count();
            Row { more: f != LATER, badge: Some(Badge::Icon(icons::FOLDER)), gone: (f != LATER).then(|| Gone::Folder(f.into())), ..Row::new(store::leaf(f), if n == 0 { "Empty".into() } else { many(n, "bookmark") }, Act::Folder(Some(f.into()))) }
        };
        if let Some(f) = &self.folder {
            let up = f.rsplit_once(store::INSIDE).map(|f| f.0.to_string());
            let name = up.as_ref().map_or("Back to all bookmarks".into(), |u| format!("Back to {}", store::leaf(u)));
            out.push(Row { badge: Some(Badge::Icon(icons::BACK)), ..Row::new(name, "", Act::Folder(up)) });
            out.extend(self.store.folders_in(f).into_iter().map(folder));
            if f == LATER {
                for (name, read) in [("Unread", false), ("Read", true)] {
                    let list = all.iter().filter(|b| b.place == *f && (b.time > 0) == read);
                    group(&mut out, name, list.map(|b| Row { right: if self.has_copy(&b.url) { "Copy kept".into() } else { String::new() }, ..row(b) }).collect());
                }
            } else {
                out.extend(all.iter().filter(|b| b.place == *f).map(row));
            }
            return out;
        }
        group(&mut out, "Folders", std::iter::once(LATER).chain(self.store.folders_in("")).map(folder).collect());
        group(&mut out, "Bookmarks bar", all.iter().filter(|b| b.place.is_empty()).map(row).collect());
        out.push(Row::head("Move them"));
        out.push(Row::button("Import bookmarks", "Adds new ones only, with their folders", "Choose", Action::ImportMenu));
        if !all.is_empty() {
            out.push(Row::button("Remove duplicates", "Keeps the first of each page", "Remove", Action::Dedupe));
            out.push(Row::button("Export bookmarks", "A file that every browser can read", "Save...", Action::Export));
        }
        out
    }

    /// Open tabs, tabs closed a moment ago, and everything visited, all searched together.
    fn history_rows(&self, w: &[String]) -> Vec<Row> {
        let mut out = vec![];
        let row = |t: &Tab| (t.kind == Kind::Web && matches(w, &t.title, &t.url))
            .then(|| Row { gone: Some(Gone::Tab(t.id)), badge: initial(&t.url), right: if t.asleep() { "Asleep".into() } else { String::new() }, ..Row::new(t.label(), short(&t.url), Act::Switch(t.id)) });
        group(&mut out, "Open tabs", self.tabs.iter().filter_map(row).collect());
        group(&mut out, "Tabs in other windows", self.elsewhere(row));
        let mut closed: Vec<Row> = several::closed_windows(&self.closed).into_iter().filter(|c| matches(w, &c.2, "")).take(5)
            .map(|(tag, n, titles)| Row { badge: Some(Badge::Icon(icons::WINDOW)), ..Row::new(format!("Window with {}", many(n, "tab")), titles, Act::Window(tag)) }).collect();
        closed.extend(self.closed.iter().rev().filter(|e| !several::is_window_row(e) && matches(w, &e.title, &e.url)).take(if w.is_empty() { 5 } else { 25 }).map(|e| Row::page(e, None)));
        group(&mut out, "Recently closed", closed);
        let found: Vec<&Entry> = self.store.history.iter().rev().filter(|e| matches(w, &e.title, &e.url)).collect();
        let mut together = vec![];
        if !w.is_empty() {
            let mut seen = HashSet::new();
            let once: Vec<Entry> = found.iter().filter(|e| seen.insert(&e.url)).take(21).map(|e| (*e).clone()).collect();
            if (2..=20).contains(&once.len()) {
                together.push(Row { badge: Some(Badge::Icon(icons::PLUS)), ..Row::new(format!("Open these {} as a group of tabs", once.len()), "", Act::Group(once, w.join(" "))) });
            }
        }
        let sort = self.setting(Setting::HistSort);
        if sort > 0 {
            let mut at: HashMap<&str, usize> = HashMap::new();
            let mut pages: Vec<(&Entry, usize)> = vec![];
            for e in found {
                match at.get(&*e.url) {
                    Some(i) => pages[*i].1 += 1,
                    None => {
                        at.insert(&e.url, pages.len());
                        pages.push((e, 1));
                    }
                }
            }
            let row = |(e, n): &(&Entry, usize)| Row { right: many(*n, "visit"), ..Row::page(e, Some(Gone::History((*e).clone()))) };
            if sort == 2 {
                pages.sort_by_key(|p| std::cmp::Reverse(p.1));
                group(&mut out, "Most visits", pages.iter().take(500).map(row).collect());
            } else {
                let mut sites: Vec<(&str, Vec<Row>)> = vec![];
                let mut at: HashMap<&str, usize> = HashMap::new();
                for p in pages.iter().take(1000) {
                    let site = host(&p.0.url).trim_start_matches("www.");
                    let i = *at.entry(site).or_insert_with(|| { sites.push((site, vec![])); sites.len() - 1 });
                    sites[i].1.push(row(p));
                }
                sites.into_iter().for_each(|(site, rows)| group(&mut out, site, rows));
            }
            self.history_top(&mut out, w);
            group(&mut out, "All of these", together);
            return out;
        }
        let (now, mut name, mut rows, mut seen) = (now(), String::new(), vec![], HashSet::new());
        for e in self.store.history.iter().rev().filter(|e| matches(w, &e.title, &e.url)).take(1000) {
            let d = day(e.time, now);
            if d != name {
                group(&mut out, std::mem::replace(&mut name, d), std::mem::take(&mut rows));
                seen.clear();
            }
            if seen.insert(&e.url) {
                let right = if e.time == 0 { String::new() } else { time(e.time) };
                rows.push(Row { right, ..Row::page(e, Some(Gone::History(e.clone()))) });
            }
        }
        group(&mut out, name, rows);
        self.history_top(&mut out, w);
        // last, because Enter opens the first one
        group(&mut out, "All of these", together);
        out
    }

    fn history_top(&self, out: &mut Vec<Row>, w: &[String]) {
        if w.is_empty() && !self.store.private && !self.store.history.is_empty() {
            let tool = |icon, name: String, act| Row { art: Some(Art::Tool), tile: true, badge: Some(Badge::Icon(icon)), ..Row::new(name, "", Act::Do(act)) };
            let sort = self.store.settings.name(Setting::HistSort);
            out.splice(0..0, [tool(icons::SORT, format!("Sorted {}", sort.to_lowercase()), Action::Choose(Setting::HistSort)), tool(icons::TRASH, "Clear browsing data".into(), Action::ClearData), tool(icons::DOWNLOAD, "Save as a file".into(), Action::SaveHistory)]);
        }
    }

    fn note_rows(&self) -> Vec<Row> {
        let when = |n: &Entry| match host(&n.url) {
            "" => date(n.time),
            site => format!("{site}, {}", date(n.time)),
        };
        self.notes.iter().rev().map(|n| Row { long: true, more: true, gone: Some(Gone::Note(n.clone())), ..Row::new(n.title.clone(), when(n), Act::Note(n.clone())) }).collect()
    }

    fn extension_rows(&self) -> Vec<Row> {
        let mut out = vec![];
        if self.store.private {
            return vec![Row::new("Extensions are off in private windows", "Change them in a normal window", Act::None)];
        }
        faces::forget_extensions();
        group(&mut out, "Installed", self.store.extensions.iter().map(|e| {
            let (offer, page, version) = ext::about(&e.dir);
            let wants = offer.map_or_else(|e| e, |o| o.wants.trim().replace("- ", "").replace('\n', ". "));
            let act = if e.on && page { Act::Extension(e.id.clone()) } else { Act::None };
            Row { on: Some(e.on), gone: Some(Gone::Extension(e.id.clone())), badge: Some(Badge::Extension(e.id.clone())), ..Row::new(format!("{} {version}", e.name), wants, act) }
        }).collect());
        out.push(Row::head("Get more"));
        out.push(Row { right: "Open".into(), pill: true, ..Row::new("Chrome Web Store", "On an extension's page, click Add to Aqualite", Act::Open("https://chromewebstore.google.com/category/extensions".into())) });
        out.push(Row::button("Add from a folder", "For an extension you have unpacked on this PC", "Choose...", Action::AddFromFolder));
        if !self.store.extensions.is_empty() {
            out.push(Row::button("Look for newer versions", "Of extensions from a store", "Update", Action::UpdateExtensions));
        }
        out
    }

    pub(super) fn setting_row(&self, s: Setting) -> Row {
        let (i, all) = (s.info(), &self.store.settings);
        let (freeze, close) = (all.get(Setting::Freeze), all.get(Setting::Close));
        let note = if s == Setting::Freeze && close != 0 && (freeze == 0 || freeze >= close) { "Not used: tabs unload first" } else { i.note };
        match i.control {
            Control::Switch => Row { on: Some(all.on(s)), ..Row::new(i.name, note, Act::Set(s, !all.on(s) as usize)) },
            _ => Row::button(i.name, note, all.name(s), Action::Choose(s)),
        }
    }

    /// The rows of a group that are no setting: whether they are tucked away, other words for them, and the row.
    fn extra_rows(&self, name: &str) -> Vec<(bool, &'static str, Row)> {
        let b = Row::button;
        match name {
            "Search and start" => {
                let home = self.store.text("home");
                vec![
                    (false, "favourites chrome edge brave file html", b("Import bookmarks", "Adds new ones only, with their folders", "Choose", Action::ImportMenu)),
                    (false, "windows http links", b("Default browser", "Opens the Windows settings page", "Open", Action::MakeDefault)),
                    (true, "autostart boot login", b("Start with Windows", if system::starts_with_windows("Software") { "On" } else { "Off" }, "Change", Action::WithWindows)),
                    (true, "homepage start", b("Home page", if home.is_empty() { "The new tab page" } else { short(home) }, "Change...", Action::SetHome)),
                ]
            }
            "Home page" => {
                let own = self.store.text("backdrop");
                let name = Path::new(own).file_name().map_or("None".into(), |n| n.to_string_lossy());
                vec![(false, "wallpaper image photo", b("Background picture", &name, if own.is_empty() { "Choose..." } else { "Remove" }, Action::Backdrop))]
            }
            "Memory" => vec![(false, "ram task manager", b("Memory used by tabs", "See and unload them", "Show", Action::Memory))],
            "Blocking" => vec![
                (true, "filters easylist update", b("Refresh lists", "They also do this by themselves", "Refresh", Action::RefreshLists)),
                (true, "custom filters address subscribe", b("More block lists", "By their address, as for uBlock Origin", "Edit...", Action::OwnLists)),
                (true, "custom filters", b("My own rules", "A text file, written as for uBlock Origin", "Edit", Action::OwnRules)),
            ],
            "Privacy" => vec![
                (false, "delete history cookies cache passwords", b("Clear browsing data", "History, cookies and stored files", "Clear...", Action::ClearData)),
                (false, "passwords csv file logins chrome edge brave firefox", b("Import passwords", "From a CSV file that another browser made", "Choose...", Action::ImportPasswords)),
                (false, "privacy guide security", b("Safety check", "What is on, what is off and what is worth a look", "Show", Action::Check)),
                (false, "storage", b("Cookies", "Which websites keep something here", "Show", Action::CookiesPage)),
                (true, "deepl translate key language", b("DeepL key", if self.store.text("deepl").is_empty() { "None: selected words are translated on this PC" } else { "Selected words are sent to DeepL" }, "Change...", Action::SetDeepl)),
                (true, "server network vpn", b("Proxy", if self.store.text("proxy").is_empty() { "As in Windows" } else { self.store.text("proxy") }, "Change...", Action::SetProxy)),
                (true, "accept language translate", b("Language for websites", if self.store.text("language").is_empty() { "As in Windows" } else { self.store.text("language") }, "Change...", Action::SetLanguage)),
                (false, "camera microphone location notifications", b("Site permissions", "Camera, location, notifications and more", "Show", Action::Permissions)),
            ],
            "Downloads" => {
                let own = self.store.text("downloads");
                vec![(false, "folder location path", b("Save files to", if own.is_empty() { "Windows' Downloads folder" } else { own }, "Change...", Action::SetFolder))]
            }
            "Extensions and tools" => vec![(false, "add-ons plugins", b("Extensions", "Add, switch off or remove", "Show", Action::ManageExtensions))],
            "About" => {
                let (title, note) = match &self.update {
                    Some(v) => (format!("Aqualite {v} is ready"), "Starts the next time you open Aqualite".into()),
                    None => (format!("Aqualite {}", env!("CARGO_PKG_VERSION")), format!("Engine: WebView2 {}", web::engine_version())),
                };
                let newer = web::NEWER.get().then(|| (false, "engine update restart", b("A newer page engine is ready", "With security fixes. All pages load again", "Restart pages", Action::NewEngine)));
                newer.into_iter().chain([
                    (false, "version update engine webview2", b(title.as_str(), &note, "Check now", Action::Update)),
                    (true, "export save copy", b("Back up", "Bookmarks, notes and settings in one folder", "Save...", Action::Backup)),
                    (true, "import load", b("Restore a backup", "Adds to what you have", "Choose...", Action::Restore)),
                    (true, "defaults", b("Reset settings", "Keeps bookmarks, history and passwords", "Reset", Action::Reset)),
                    (true, "bug problem report support", b("Copy details", "Versions and changed settings, for a problem report", "Copy", Action::CopyDetails)),
                    (true, "open source legal", b("Licences", "Of the parts Aqualite is made of", "Open", Action::Licences)),
                ]).collect()
            }
            _ => vec![],
        }
    }

    fn setting_rows(&self, w: &[String]) -> Vec<Row> {
        let mut out = vec![];
        for (name, more) in GROUPS {
            if name == Setting::Theme.info().group {
                out.extend(self.look_rows(w));
                continue;
            }
            let find = |i: &&Info| i.group == name && matches(w, &format!("{} {name}", i.name), &format!("{} {}", i.note, i.also));
            let extra: Vec<_> = self.extra_rows(name).into_iter().filter(|(_, also, r)| matches(w, &format!("{} {name}", r.title), &format!("{} {also}", r.note))).collect();
            let part = |hidden: bool| -> Vec<Row> {
                TABLE.iter().filter(find).filter(|i| i.more == hidden).map(|i| self.setting_row(i.set)).chain(extra.iter().filter(|e| e.0 == hidden).map(|e| e.2.clone())).collect()
            };
            let mut rows = part(false);
            let open = self.unfolded.contains(&name);
            if !w.is_empty() {
                rows.extend(part(true));
            } else if !more.is_empty() {
                rows.push(Row { right: if open { "open".into() } else { String::new() }, ..Row::new(if open { "Show less".into() } else { format!("More: {more}") }, "", Act::Fold(name)) });
                if open {
                    rows.extend(part(true));
                }
            }
            group(&mut out, name, rows);
            let list = |names: Vec<String>, note: &str, gone: fn(String) -> Gone| names.into_iter().filter(|n| matches(w, n, name)).map(|h| Row { gone: Some(gone(h.clone())), ..Row::new(h, note, Act::None) }).collect::<Vec<_>>();
            if name == "Search and start" {
                let own = self.store.engines.iter().filter(|e| matches(w, &e.title, name)).map(|e| Row { gone: Some(Gone::Engine(e.place.clone())), ..Row::new(&e.title, format!("Type :{} and what you look for", e.place), Act::Type(format!(":{} ", e.place))) });
                group(&mut out, "Searches you added", own.collect());
            } else if name == "Memory" {
                group(&mut out, "Sites that stay loaded", list(sites::with(|s| s.all(sites::AWAKE)), "Remove to let it rest again", Gone::Awake));
            } else if name == "Blocking" {
                group(&mut out, "Ads are allowed on", list(shield::with(|s| s.allowed()), "Remove to block ads here again", Gone::AdsAllowed));
                group(&mut out, "Parts you hid", list(shield::with(|s| s.hidden_sites()), "Remove to show them again", Gone::Hidden));
            }
        }
        out
    }

    fn permission_rows(&self) -> Vec<Row> {
        let mut all: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for p in &self.permits {
            all.entry(host(&p.site).into()).or_default().push(format!("{} {}", web::permit_name(p.kind), if p.allowed { "allowed" } else { "blocked" }));
        }
        for (word, text) in [(sites::POPUPS, "Pop-ups allowed"), (sites::NO_SCRIPTS, "Scripts off"), (sites::MUTED, "Sound off"), (sites::NO_PICTURES, "Pictures off"), (sites::FORGET, "Forgotten when closed"), (sites::STAY, "Cookies stay when clearing"), (sites::READER, "Reader view"), (sites::PHONE, "Phone version"), (sites::CHROME, "Told it is Chrome"), (sites::HTTP, "Not secure, allowed")] {
            sites::with(|s| s.all(word)).into_iter().for_each(|h| all.entry(h).or_default().push(text.into()));
        }
        all.into_iter().map(|(site, what)| Row { badge: initial(&site), right: "Change".into(), pill: true, ..Row::new(&site, what.join(", "), Act::Site(format!("https://{site}/"))) }).collect()
    }

    fn clear_rows(&self) -> Vec<Row> {
        const WHAT: [(&str, &str); 6] = [("History and closed tabs", "Pages you visited"), ("Cookies", "Signs you out of most websites"), ("Stored files", "Pages load slower the first time"),
            ("List of downloads", "The files themselves stay"), ("What you typed in forms", "Names, addresses and the like"), ("Saved passwords", "They can't be brought back")];
        let mut out = vec![Row::head("What to delete"), Row::button("From", "", library::CLEAR_TIMES[self.clear_from].0, Action::ClearFrom)];
        out.extend(WHAT.iter().enumerate().map(|(i, (name, note))| Row { on: Some(self.clear[i]), ..Row::new(*name, *note, Act::Clear(i)) }));
        if self.clear.contains(&true) {
            out.push(Row::button("Delete now", "This can't be undone", "Delete...", Action::ClearNow));
        }
        out
    }

    fn memory_rows(&self) -> Vec<Row> {
        let own = system::memory(std::process::id());
        let all = own + self.processes.iter().map(|p| p.1).sum::<u64>();
        let look = |t: &Tab| Some((t.id, t.label().to_string(), t.url.clone(), t.suspended, t.page().is_some()));
        let tabs: Vec<_> = self.tabs.iter().filter_map(look).chain(self.elsewhere(look)).collect();
        let mut out = vec![Row { right: format!("{all} MB"), ..Row::new("All of Aqualite", format!("{} of {} loaded", tabs.iter().filter(|t| t.4).count(), many(tabs.len(), "tab")), Act::None) }];
        let (mut pages, mut rest) = (vec![], own);
        for (_, mb, urls) in &self.processes {
            let here: Vec<_> = tabs.iter().filter(|t| t.4 && urls.iter().any(|u| short(u) == short(&t.2))).collect();
            let Some((id, label, url, suspended, _)) = here.first() else {
                rest += mb;
                continue;
            };
            let mut note = format!("{mb} MB{}", if here.len() > 1 { format!(", together with {}", many(here.len() - 1, "other tab")) } else { String::new() });
            if *suspended {
                note += ", paused";
            }
            let mut row = Row { badge: initial(url), bar: Some((mb * 1000 / all.max(1)) as u16), ..Row::new(label, note, Act::Switch(*id)) };
            if self.place(*id).is_some() && !self.in_view(*id) {
                (row.act, row.right, row.pill) = (Act::Do(Action::On(*id, TabDo::Unload)), "Unload".into(), true);
            }
            pages.push((*mb, row));
        }
        pages.sort_by_key(|p| std::cmp::Reverse(p.0));
        group(&mut out, "Pages", pages.into_iter().map(|p| p.1).collect());
        group(&mut out, "Shared", vec![Row { right: format!("{rest} MB"), ..Row::new("Browser itself", "The window, the engine and extensions", Act::None) }]);
        out.push(Row::button("Unload other tabs now", "They load again when you open them", "Unload", Action::Unload));
        out
    }

    fn help_rows(&self, w: &[String]) -> Vec<Row> {
        let mut out = vec![];
        let fits = |r: &Row| matches(w, &r.title, &format!("{} {}", r.note, r.right));
        group(&mut out, "What the icons mean", MEANINGS.iter().map(|(i, a, b)| Row { badge: Some(Badge::Icon(*i)), ..Row::new(*a, *b, Act::None) }).filter(fits).collect());
        group(&mut out, "When something goes wrong", TROUBLE.iter().map(|(a, b, act)| Row::new(*a, *b, act.clone())).filter(fits).collect());
        let mut last = "";
        for c in COMMANDS {
            if !(matches(w, c.name, &format!("{} {} {} change key shortcut", c.keys(), c.also, c.group))) {
                continue;
            }
            if c.group != last {
                out.push(Row::head(c.group));
                last = c.group;
            }
            // the other keys, when there are any
            let more = c.keys().split_once(", ").map_or(String::new(), |k| format!("Also {}", k.1));
            out.push(Row { right: c.key().into(), more: true, ..Row::new(c.name, more, Act::Do(c.act)) });
        }
        group(&mut out, "Address bar", [("Search one website", ":w whale looks in Wikipedia. Also :g :d :b :y :i :r :p"), ("Find a command", "Type > and what you want to do"), ("Look in one place", "Type @tabs, @bookmarks or @history first"), ("Search with another engine", "Right-click a suggestion"), ("Do a sum", "Type 12*7 and the answer shows below"), ("Forget a suggestion", "Choose it with the arrows, then Shift+Delete")]
            .into_iter().map(|(a, b)| Row::new(a, b, Act::None)).filter(fits).collect());
        out
    }

    // ---- what rows do ----

    pub(super) fn row_hover(&mut self, p: POINT) {
        // Windows repeats the last position now and then, which would undo a choice made with the keyboard
        if p != std::mem::replace(&mut self.mouse, p) {
            self.hover_row(p);
            self.aim_at(self.row_at(p).and_then(|i| if let Act::Open(url) = &self.rows[i].act { Some(url.clone()) } else { None }));
        }
    }

    /// Mouse went down on a row/tile: kick off preloading immediately before mouse-up.
    pub(super) fn row_press(&mut self, p: POINT) {
        let Some(i) = self.row_at(p).filter(|i| !self.rows[*i].head) else { return };
        let (r, at) = (&self.rows[i], self.row_rect(i));
        let x = at.right - p.x;
        if r.tile {
            if r.gone.is_some() && x < self.px(28) && p.y < at.top + self.px(28) {
                return;
            }
        } else {
            let cross = if r.gone.is_some() || r.more { self.px(40) } else { 0 };
            if x < cross || (r.on.is_some() && x < cross + self.px(56)) {
                return;
            }
        }
        if let Act::Open(url) = self.rows[i].act.clone() {
            self.rush_ahead(&url);
        }
    }

    /// One highlight for mouse and keyboard.
    pub(super) fn hover_row(&self, p: POINT) {
        if let Some(i) = self.row_at(p).filter(|i| !self.rows[*i].head && self.selected_row() != Some(*i)) {
            self.select_row(i);
        }
    }

    /// Whether a middle click here opens a page in a tab. Anywhere else it scrolls.
    pub(super) fn opens_page(&self, p: POINT) -> bool {
        self.row_at(p).is_some_and(|i| match &self.rows[i].act {
            Act::Open(_) => true,
            Act::Note(n) => !n.url.is_empty(),
            _ => false,
        })
    }

    pub(super) fn row_click(&mut self, p: POINT, how: How) {
        if how == How::End && !self.opens_page(p) {
            return;
        }
        self.hover_row(p); // a tap comes without a move, and menus open at the chosen row
        let Some(i) = self.row_at(p).filter(|i| !self.rows[*i].head) else { return };
        let (r, at) = (&self.rows[i], self.row_rect(i));
        let x = at.right - p.x;
        if r.tile {
            if r.gone.is_some() && x < self.px(28) && p.y < at.top + self.px(28) { self.remove_row(i) } else { self.open_row(i, how) }
            return;
        }
        let cross = if r.gone.is_some() || r.more { self.px(40) } else { 0 };
        if x < cross && r.more {
            self.select_row(i);
            self.row_menu(i);
        } else if x < cross {
            self.remove_row(i);
        } else if r.on.is_some() && x < cross + self.px(56) {
            self.toggle_row(i);
        } else {
            self.open_row(i, how);
        }
    }

    pub(super) fn open_row(&mut self, i: usize, how: How) {
        let Some(act) = self.rows.get(i).map(|r| r.act.clone()) else { return };
        self.run(act, how);
    }

    fn run(&mut self, act: Act, how: How) {
        match act {
            Act::None => {}
            Act::Set(s, v) => self.change_setting(s, v),
            Act::Open(url) => self.open_at(url, how),
            Act::Extension(id) => self.handle(Ev::OpenExtension(id)),
            Act::Do(a) => self.act(a),
            Act::Command(a) => {
                self.used.retain(|u| *u != a);
                self.used.insert(0, a);
                self.used.truncate(3);
                // the command is about the page, not the address bar. This menu takes the keyboard itself, and word of
                // the page having it would come later and close it
                if a != Action::DarkMenu {
                    self.focus_page();
                }
                self.act(a);
            }
            Act::Switch(id) => {
                // a search page or empty tab has done its job once another tab is picked
                let from = self.front().filter(|t| matches!(t.kind, Kind::Home | Kind::History) && !t.pinned).map(|t| t.id);
                match self.place(id) {
                    Some(to) => self.select(to),
                    None => self.between(Between::Show(id)),
                }
                if let Some(from) = from {
                    self.handle(Ev::CloseTab(from));
                }
            }
            Act::Window(tag) => {
                let rows = several::take_window(&mut self.closed, &tag);
                self.save_closed();
                self.between(Between::Open(New::Saved(rows)));
                self.refill();
            }
            Act::Fold(name) => {
                match self.unfolded.iter().position(|u| *u == name) {
                    Some(i) => drop(self.unfolded.remove(i)),
                    None => self.unfolded.push(name),
                }
                self.refill();
            }
            Act::GoSetting(s) => {
                self.handle(Ev::FindSetting(s.info().name));
            }
            Act::Folder(f) => {
                self.folder = f;
                if self.front().is_some_and(|t| t.kind == Kind::Marks) {
                    self.fill_list();
                } else {
                    let f = self.folder.clone();
                    self.open_list(Kind::Marks);
                    self.folder = f;
                    self.fill_list();
                }
                self.move_row(1);
            }
            Act::Down(n) => self.download_do(n, DownDo::Press),
            Act::Look(text) => self.wear(&text),
            Act::Note(n) if n.url.is_empty() => self.handle(Ev::AskNote(n)),
            Act::Note(n) => self.open_at(n.url, how),
            Act::Site(url) => {
                self.site_menu = Some(url);
                self.with_page(|p| p.permits());
            }
            Act::Clear(i) => {
                self.clear[i] = !self.clear[i];
                self.refill();
            }
            Act::Group(pages, name) => self.handle(Ev::OpenPages(pages, name)),
            Act::Type(text) => self.type_address(&text),
            Act::Copy(text) => self.handle(Ev::Copy(text, "Answer copied")),
        }
    }

    pub(super) fn toggle_row(&mut self, i: usize) {
        let Some(r) = self.rows.get(i) else { return };
        match (&r.gone, r.on) {
            (Some(Gone::Extension(id)), Some(on)) => self.panel_job(Job::Enable(id.clone(), !on)),
            // Space presses switches and buttons, but doesn't open pages
            (_, on) if on.is_some() || r.pill || r.art == Some(Art::Tool) || matches!(r.act, Act::Fold(_)) => self.open_row(i, How::Here),
            _ => {}
        }
    }

    pub(super) fn remove_row(&mut self, i: usize) {
        match self.rows.get(i).and_then(|r| r.gone.clone()) {
            None => {}
            Some(Gone::Bookmark(url)) => self.handle(Ev::RemoveBookmark(url)),
            Some(Gone::Folder(f)) => self.handle(Ev::RemoveFolder(f)),
            Some(Gone::Cookies(s)) => self.drop_cookies(s),
            Some(Gone::History(e)) => self.forget_history(|x| x.url == e.url && x.time == e.time, "Removed from history."),
            Some(Gone::Site(s)) => self.forget_history(|x| host(&x.url).trim_start_matches("www.") == s, "Removed from history."),
            Some(Gone::Tab(id)) => {
                if let Some(i) = self.place(id) {
                    self.close_tab(i);
                } else {
                    web::push_for(id, Ev::CloseTab(id));
                }
                self.refill();
            }
            Some(Gone::AdsAllowed(h)) => {
                shield::with(|s| s.toggle(&format!("https://{h}/")));
                self.refill();
            }
            Some(Gone::Hidden(h)) => {
                shield::with(|s| s.unhide(&format!("https://{h}/")));
                self.refill();
            }
            Some(Gone::Awake(h)) => {
                sites::with(|s| s.set(&h, sites::AWAKE, false));
                self.refill();
            }
            Some(Gone::Engine(key)) => drop(self.change_engines(|list| list.retain(|e| e.place != key))),
            Some(Gone::Down(n)) => self.download_do(n, DownDo::Remove),
            Some(Gone::Look(name)) => {
                let said = format!("Removed {}.", menus::clip(&name));
                self.change_looks(|list| list.retain(|e| e.url != name), Some(said));
            }
            Some(Gone::Note(n)) => {
                let old = self.notes.clone();
                self.change_notes(|list| list.retain(|x| *x != n), Some(old));
            }
            Some(Gone::Extension(id)) => {
                let Some(e) = self.store.extensions.iter().find(|e| e.id == id) else { return };
                ask(Ask::Confirm { main: format!("Remove {}?", e.name), more: "Its settings are deleted too.".into(), yes: "Remove", no: "Cancel", then: Ev::RemoveExtension(id), other: None });
            }
        }
    }

    pub(super) fn forget_history(&mut self, which: impl Fn(&Entry) -> bool, said: &str) {
        if self.store.private {
            return self.say("Change your history in a normal window.".into());
        }
        let Some(old) = self.store.change_history(|list| list.retain(|e| !which(e))) else { return };
        self.undo = Some(Undo::History(old));
        self.refill();
        self.say_with(said.into(), "Undo", Ev::Undo);
    }

    /// Alt+Up and Alt+Down on a bookmark.
    pub(super) fn move_mark(&mut self, by: i32) {
        let Some(i) = self.selected_row() else { return };
        let to = (i as i32 + by).max(0) as usize;
        let url = |i: usize| match self.rows.get(i).and_then(|r| r.gone.as_ref()) {
            Some(Gone::Bookmark(url)) => Some(url.clone()),
            _ => None,
        };
        let (Some(this), Some(_)) = (url(i), url(to)) else { return };
        self.store.move_bookmark(&this, by as isize);
        self.marks_changed();
        self.select_row(to);
    }

    // ---- the list ----

    pub(super) fn selected_row(&self) -> Option<usize> {
        let i = unsafe { SendMessageW(self.list, LB_GETCURSEL, None, None) }.0;
        usize::try_from(i).ok().filter(|i| *i < self.rows.len())
    }

    /// Rebuild the rows after a change, staying at the same place.
    pub(super) fn refill(&mut self) {
        if !self.shows_list() {
            return;
        }
        let (at, i) = (self.scroll_goal(), self.selected_row());
        self.fill_from(at);
        if let Some(i) = i.filter(|_| !self.rows.is_empty()) {
            self.select_row(i.min(self.rows.len() - 1));
        }
    }

    pub(super) fn fill_list(&mut self) {
        self.fill_from(0.);
    }

    /// `at`: how far down it is scrolled. By way of the top, the scroll bar would jump.
    fn fill_from(&mut self, at: f64) {
        let Some(tab) = self.front() else { return };
        let kind = tab.kind;
        let query = if kind.hint().is_some() && kind != Kind::Notes { window_text(self.find) } else { String::new() };
        self.room = self.home_room();
        self.rows = self.rows_for(kind, &query);
        fill_box(self.list, &self.rows);
        self.scroll = Scroll::at(at);
        self.place_list();
        if !query.is_empty() {
            if let Some(i) = self.rows.iter().position(|r| !r.head) {
                self.select_row(i); // Enter opens the best match
            }
        }
        self.repaint();
    }

    // ---- suggestions under the address bar ----

    /// Open tabs, bookmarks and visited pages that fit what has been typed.
    pub(super) fn suggest(&mut self) {
        self.asked.clear();
        let text = window_text(self.edit);
        let sel = unsafe { SendMessageW(self.edit, EM_GETSEL, None, None) }.0 as usize;
        // the selected end was filled in by us
        let typed = String::from_utf16_lossy(&text.encode_utf16().take(if sel & 0xffff < sel >> 16 { sel & 0xffff } else { usize::MAX }).collect::<Vec<_>>());
        if let Some(wanted) = typed.trim_start().strip_prefix('>') {
            return self.suggest_commands(wanted);
        }
        // "@tabs mail": only what is of this kind
        const KINDS: [(&str, &str); 3] = [("@tabs ", "Only open tabs"), ("@bookmarks ", "Only bookmarks"), ("@history ", "Only visited pages")];
        let only = KINDS.iter().position(|k| typed.starts_with(k.0));
        if typed.starts_with('@') && only.is_none() && !typed.contains(' ') {
            let rows = KINDS.iter().filter(|k| k.0.starts_with(&typed)).enumerate().map(|(i, k)| Row { enter: i == 0, badge: Some(Badge::Letter('@')), ..Row::new(k.0.trim(), k.1, Act::Type(k.0.into())) }).collect();
            return self.show_drops(rows);
        }
        let w = words(only.map_or(&typed, |i| &typed[KINDS[i].0.len()..]));
        if w.is_empty() && only.is_none() {
            return self.recents();
        }
        let wants = |i: usize, on: bool| only.map_or(on, |o| o == i);
        let room = self.drop_room().min(8);
        if room == 0 || unsafe { GetFocus() } != self.edit {
            return self.hide_drops();
        }
        if let Some((name, at, words)) = self.short_search(typed.trim()) {
            let row = Row { enter: true, badge: Some(Badge::Icon(icons::SEARCH)), ..Row::new(words, format!("Search {name}"), Act::Open(store::search(words, at))) };
            return self.show_drops(vec![row]);
        }
        self.ask_engine(&typed);
        let (mut seen, mut out) = (HashSet::new(), vec![]);
        let enter = if only.is_none() { self.typed_address().map(|u| self.store.known(&u).0) } else { None };
        if let Some(url) = &enter {
            out.push(self.enter_row(url, text.trim()));
        }
        if let Some(answer) = tools::calc(&typed) {
            out.push(Row { badge: Some(Badge::Letter('=')), ..Row::new(answer.clone(), "Click to copy the answer", Act::Copy(answer)) });
        }
        if self.on(Setting::Suggest) || only.is_some() {
            let most = if only.is_some() { room - 1 } else { (out.len() + 2).min(room - 1) };
            let front = self.front().map_or(0, |t| t.id);
            let row = |t: &Tab| (t.id != front && t.kind == Kind::Web && matches(&w, &t.title, &t.url))
                .then(|| Row { right: "Open tab".into(), badge: initial(&t.url), ..Row::new(t.label(), short(&t.url), Act::Switch(t.id)) });
            let tabs = if wants(0, self.on(Setting::SugTabs)) { self.tabs.iter().filter_map(row).chain(self.elsewhere(row)).collect() } else { vec![] };
            for r in tabs {
                if out.len() < most && seen.insert(r.note.clone()) {
                    out.push(r);
                }
            }
            // room for two commands and the search
            let marks = self.store.bookmarks.iter().filter(|b| wants(1, self.on(Setting::SugMarks)) && matches(&w, &format!("{} {}", b.title, self.store.tag(&b.url)), &b.url)).map(|b| Row { right: "Bookmark".into(), ..Row::page(b, None) });
            let pages = if wants(2, self.on(Setting::SugPages)) { likely(&self.store.history, &w, now(), 8) } else { vec![] };
            let pages = pages.into_iter().map(|e| Row::page(e, Some(Gone::History(e.clone()))));
            // an open tab is no double of what Enter opens, because it goes there instead
            let first = |r: &Row| matches!((&r.act, &enter), (Act::Open(a), Some(b)) if same_page(a, b));
            for r in marks.chain(pages).filter(|r| !first(r)) {
                if out.len() >= room.saturating_sub(2).max(1).min(room - 1) {
                    break;
                }
                if seen.insert(r.note.clone()) {
                    out.push(r);
                }
            }
            if only.is_some() {
                if out.is_empty() {
                    out.push(Row { badge: Some(Badge::Icon(icons::HELP)), ..Row::new("Nothing found", "Try fewer words", Act::None) });
                } else {
                    out[0].enter = true;
                }
                return self.show_drops(out);
            }
        }
        let words = self.engine_rows(&typed);
        if !words.is_empty() {
            out.truncate((room - 1).saturating_sub(4).max(1));
            let n = (room - 1).saturating_sub(out.len());
            out.extend(words.into_iter().take(n));
        }
        if self.on(Setting::Suggest) && typed.trim().chars().count() >= 3 {
            let n = (room - 1).saturating_sub(out.len()).min(2);
            out.extend(self.command_rows(&w).take(n));
        }
        let last = self.search_row(typed.trim());
        if out.first().is_none_or(|r| r.act != last.act) {
            out.push(last);
        }
        out.truncate(room);
        self.show_drops(out);
    }

    fn search_row(&self, words: &str) -> Row {
        let (name, engine) = self.store.engine();
        Row { badge: Some(Badge::Icon(icons::SEARCH)), ..Row::new(words, format!("Search with {name}"), Act::Open(store::search(words, engine))) }
    }

    /// The first suggestion: `url`, which Enter opens for this `text`.
    fn enter_row(&self, url: &str, text: &str) -> Row {
        let search = self.search_row(text);
        let row = match self.been_to(url) {
            _ if search.act == Act::Open(url.into()) => search,
            Some(e) if self.store.is_bookmarked(&e.url) => Row { right: "Bookmark".into(), ..Row::page(e, None) },
            Some(e) => Row::page(e, Some(Gone::History(e.clone()))),
            None => Row { badge: initial(url), ..Row::new(short(url), "Open this address", Act::None) },
        };
        Row { enter: true, act: Act::Open(url.into()), ..row }
    }

    /// The bookmark or the last visit of this page.
    fn been_to(&self, url: &str) -> Option<&Entry> {
        self.store.bookmarks.iter().chain(self.store.history.iter().rev()).find(|e| same_page(&e.url, url))
    }

    /// Commands and settings with these words.
    fn command_rows(&self, w: &[String]) -> impl Iterator<Item = Row> {
        let commands = COMMANDS.iter().filter(|c| begins(w, c.name, c.also)).map(command_row);
        let settings = TABLE.iter().filter(|i| begins(w, i.name, i.also))
            .map(|i| Row { badge: Some(Badge::Icon(icons::SLIDERS)), right: self.store.settings.name(i.set), ..Row::new(i.name, "Setting", Act::GoSetting(i.set)) });
        let mut all: Vec<Row> = commands.chain(settings).collect();
        all.sort_by_key(|r| !words(&r.title).iter().zip(w).all(|(a, b)| a.starts_with(b.as_str())) as usize * 100 + words(&r.title).len()); // "Settings" before "Settings for this site"
        all.into_iter()
    }

    fn suggest_commands(&mut self, wanted: &str) {
        let (w, room) = (words(wanted), self.drop_room().min(10));
        let mut rows: Vec<Row> = if w.is_empty() {
            let last = self.used.iter().filter_map(|a| command(*a));
            last.chain(COMMANDS.iter().filter(|c| !self.used.contains(&c.act))).map(command_row).take(room).collect()
        } else {
            self.command_rows(&w).take(room).collect()
        };
        let none = rows.is_empty();
        if none {
            rows.push(Row { badge: Some(Badge::Icon(icons::HELP)), ..Row::new("No command found", "Try another word, or press F1 for help", Act::None) });
        }
        self.show_drops(rows);
        if !none && !w.is_empty() {
            self.select_drop(0);
        }
    }

    /// The pages visited last, for when the address bar is open and nothing is typed yet.
    pub(super) fn recents(&mut self) {
        let here = self.front().filter(|t| t.kind == Kind::Web).map_or("", |t| &t.url);
        let room = if self.store.private || !self.on(Setting::Suggest) || unsafe { GetFocus() } != self.edit { 0 } else { self.drop_room().min(8) };
        let copied = if self.on(Setting::Copied) && room > 0 { system::pasted(self.hwnd) } else { None };
        let copied = copied.map(|t| t.trim().to_string()).filter(|t| t.len() < 1000 && !t.contains(char::is_whitespace) && t.contains('.')).and_then(|t| resolve(&t, "")).filter(|u| u.starts_with("http") && short(u) != short(here));
        let mut rows: Vec<Row> = copied.map(|u| Row { badge: Some(Badge::Icon(icons::FILE)), ..Row::new("Open the address you copied", short(&u), Act::Open(u.clone())) }).into_iter().collect();
        rows.extend(newest(&self.store.history, here, room - rows.len().min(room)).into_iter().map(|e| Row::page(e, Some(Gone::History(e.clone())))));
        self.show_drops(rows);
    }

    /// How many rows fit between the address bar and the bottom of the window.
    fn drop_room(&self) -> usize {
        ((self.client().bottom - self.strip_h() - self.bar_h() - self.px(10)) / self.drop_h()).max(0) as usize
    }

    pub(super) fn drop_h(&self) -> i32 {
        self.tx(40)
    }

    fn show_drops(&mut self, rows: Vec<Row>) {
        let Some(f) = self.rect_of(Part::Address).filter(|_| !rows.is_empty()) else { return self.hide_drops() };
        self.drops = rows;
        self.repaint_site();
        fill_box(self.drop, &self.drops);
        unsafe {
            let _ = InvalidateRect(Some(self.drop), None, false);
            let (w, h, mut was) = (f.right - f.left, self.drops.len() as i32 * self.drop_h(), RECT::default());
            let _ = GetClientRect(self.drop, &mut was);
            // not for every letter, only when it has another size or could have other corners
            if (was.right, was.bottom) != (w, h) || !IsWindowVisible(self.drop).as_bool() {
                let round = 2 * draw::cut(self.px(DROP_ROUND));
                SetWindowRgn(self.drop, Some(CreateRoundRectRgn(0, 0, w + 1, h + 1, round, round)), true);
            }
            let _ = SetWindowPos(self.drop, Some(HWND_TOP), f.left, f.bottom + self.px(4), w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }

    /// Whether the address bar has something else in it than the address of the page.
    pub(super) fn typing(&self) -> bool {
        unsafe { GetFocus() == self.edit && window_text(self.edit) != self.address(true) }
    }

    /// The icon in front of the address changes while something is typed.
    fn repaint_site(&self) {
        if let Some(r) = self.rect_of(Part::Site) {
            let _ = unsafe { InvalidateRect(Some(self.hwnd), Some(&r), false) };
        }
    }

    pub(super) fn hide_drops(&mut self) {
        self.repaint_site();
        self.asked.clear(); // an answer that is still on its way must not open it again
        self.drops.clear();
        let _ = unsafe { ShowWindow(self.drop, SW_HIDE) };
    }

    pub(super) fn drop_at(&self, p: POINT) -> Option<usize> {
        let i = (p.y / self.drop_h()) as usize;
        (p.y >= 0 && i < self.drops.len()).then_some(i)
    }

    pub(super) fn selected_drop(&self) -> Option<usize> {
        let i = unsafe { SendMessageW(self.drop, LB_GETCURSEL, None, None) }.0;
        usize::try_from(i).ok().filter(|i| *i < self.drops.len())
    }

    pub fn has_drop(&self) -> bool {
        self.selected_drop().is_some()
    }

    pub(super) fn select_drop(&self, i: usize) {
        if self.selected_drop() != Some(i) {
            unsafe {
                SendMessageW(self.drop, LB_SETCURSEL, Some(WPARAM(i)), None);
                // the list draws the choice at once, while `App` is taken and can't draw: paint it again afterwards
                let _ = InvalidateRect(Some(self.drop), None, false);
                // the keyboard stays in the address bar, so a screen reader wouldn't notice
                NotifyWinEvent(EVENT_OBJECT_FOCUS, self.drop, OBJID_CLIENT.0, i as i32 + 1);
            }
            self.soon_ahead();
        }
    }

    /// Whether this is on the cross of the row.
    pub(super) fn on_cross(&self, i: usize, p: POINT) -> bool {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.drop, &mut r) };
        self.drops[i].gone.is_some() && p.x >= r.right - self.px(DROP_CROSS)
    }

    pub(super) fn open_drop(&mut self, i: usize) {
        let Some(act) = self.drops.get(i).map(|r| r.act.clone()) else { return };
        self.hide_drops();
        self.show_address();
        self.run(act, How::Here);
    }

    /// Never suggest this page again: Shift+Delete, as in other browsers.
    pub(super) fn forget_drop(&mut self) {
        let Some(i) = self.selected_drop() else { return };
        if let Some(Gone::History(e)) = self.drops[i].gone.clone() {
            self.forget_history(|x| x.url == e.url, "Removed from history.");
            // made again, because the first one has to stay what Enter opens
            if window_text(self.edit) == self.address(true) { self.recents() } else { self.suggest() }
        }
    }

    /// Our page's heading, and what to say when there is nothing to list.
    pub(super) fn heading(&self, tab: &Tab) -> (String, String) {
        let empty = self.rows.is_empty();
        let searching = tab.kind.hint().is_some() && unsafe { GetWindowTextLengthW(self.find) } > 0;
        let title = match tab.kind {
            Kind::Home if self.store.private => "Private window".into(),
            Kind::Marks => self.folder.clone().unwrap_or_else(|| "Bookmarks".into()),
            Kind::Web => "This page isn't open".into(),
            k => k.name().into(),
        };
        let title = store::leaf(&title).to_string();
        let hint = match tab.kind {
            Kind::Home if self.store.private => "Pages you open here leave no history. Cookies are deleted when you close the window. Your bookmarks and downloads are kept.",
            Kind::Notes if self.store.private => "Notes are off in private windows.",
            _ if !empty => "",
            Kind::Web => tab.label(),
            Kind::Home if self.on(Setting::Top) => "The sites you visit most show up here.",
            Kind::Settings if searching => "No setting found. Try another word.",
            Kind::Help if searching => "Nothing found. Try one word.",
            Kind::Notes => "No notes yet. Write one above, or select text on a page and right-click it.",
            _ if searching => "No matches. Try fewer words.",
            Kind::History => "Nothing here yet. Pages you visit show up in this list.",
            Kind::Downloads => "No downloads yet. Files you save show up here.",
            Kind::Cookies => "No website keeps cookies here.",
            Kind::Permissions => "No site has special permissions. Sites ask when they need one.",
            _ => "",
        };
        (title, hint.into())
    }

    /// The memory page, the limit, and frozen-renderer working-set trimming all wait for this.
    pub(super) fn processes_known(&mut self, list: Vec<Process>) {
        if std::mem::take(&mut self.trim_frozen) && self.on(Setting::Trim) {
            let mut live_tabs: Vec<(String, bool)> = self.tabs.iter().filter(|t| t.page().is_some())
                .map(|t| (t.url.clone(), t.suspended && !self.in_view(t.id))).collect();
            if let Some(s) = &self.scout {
                live_tabs.push((s.url.clone(), false));
            }
            frames::find(|h, a| -> Option<()> {
                if h != self.hwnd {
                    live_tabs.extend(a.tabs.iter().filter(|t| t.page().is_some()).map(|t| (t.url.clone(), t.suspended && !a.in_view(t.id))));
                    if let Some(s) = &a.scout {
                        live_tabs.push((s.url.clone(), false));
                    }
                }
                None
            });
            for p in list.iter().filter(|p| p.renderer) {
                let web_urls: Vec<&str> = p.pages.iter().chain(&p.owners).map(String::as_str)
                    .filter(|u| u.starts_with("http://") || u.starts_with("https://")).collect();
                if web_urls.is_empty() {
                    continue;
                }
                let has_live = web_urls.iter().any(|u| live_tabs.iter().any(|(tu, frozen)| !*frozen && same_site(tu, u)));
                let has_frozen = web_urls.iter().any(|u| live_tabs.iter().any(|(tu, frozen)| *frozen && same_site(tu, u)));
                if has_frozen && !has_live {
                    system::trim_process(p.id);
                }
            }
        }
        self.processes = list.into_iter().map(|p| (p.id, system::memory(p.id), p.pages)).collect();
        if self.front().is_some_and(|t| t.kind == Kind::Memory) {
            self.refill();
        }
        self.tip_again();
        let limit = LIMITS[self.setting(Setting::Limit).min(LIMITS.len() - 1)];
        let all: u64 = self.processes.iter().map(|p| p.1).sum();
        if limit == 0 || all <= limit {
            return;
        }
        // one at a time: the next look shows what that gave back
        let mut idle: Vec<_> = self.idle_tab().into_iter().collect();
        frames::find(|_, a| -> Option<()> { idle.extend(a.idle_tab()); None });
        if let Some((_, id)) = idle.into_iter().min() {
            web::push_for(id, Ev::Do(Action::On(id, TabDo::Unload)));
        }
    }

    /// The tab that was left longest ago, of those that can be unloaded without losing anything.
    fn idle_tab(&self) -> Option<(Instant, u32)> {
        let busy = self.busy_tabs();
        self.tabs.iter().filter(|t| !self.in_view(t.id) && !busy.contains(&t.id) && t.typed == Typed::Nothing && !t.player && t.page().is_some_and(|p| !p.playing()))
            .filter(|t| !sites::with(|s| s.has(&t.url, sites::AWAKE))).map(|t| (t.last_used, t.id)).min()
    }

    /// The same for the tabs of the other windows.
    fn elsewhere<R>(&self, f: impl Fn(&Tab) -> Option<R>) -> Vec<R> {
        let mut out = vec![];
        frames::find(|h, a| -> Option<()> {
            if h != self.hwnd {
                out.extend(a.tabs.iter().filter_map(&f));
            }
            None
        });
        out
    }
}

/// Whether two web addresses belong to the same site (ignoring `www.` and subdomain nesting).
fn same_site(a: &str, b: &str) -> bool {
    let (a, b) = (host(a).trim_start_matches("www."), host(b).trim_start_matches("www."));
    let nested = |long: &str, short: &str| long.len() > short.len()
        && long.as_bytes()[long.len() - short.len() - 1] == b'.'
        && long[long.len() - short.len()..].eq_ignore_ascii_case(short);
    !a.is_empty() && !b.is_empty() && (a.eq_ignore_ascii_case(b) || nested(a, b) || nested(b, a))
}

fn command_row(c: &Command) -> Row {
    Row { badge: Some(Badge::Icon(icons::MENU)), right: c.key().into(), ..Row::new(c.name, c.group, Act::Command(c.act)) }
}

fn fill_box(list: HWND, rows: &[Row]) {
    unsafe {
        SendMessageW(list, WM_SETREDRAW, Some(WPARAM(0)), None);
        SendMessageW(list, LB_RESETCONTENT, None, None);
        for r in rows {
            let s = HSTRING::from(r.spoken());
            SendMessageW(list, LB_ADDSTRING, None, Some(LPARAM(s.as_ptr() as isize)));
        }
        SendMessageW(list, WM_SETREDRAW, Some(WPARAM(1)), None);
    }
}

/// The history as a table for a spreadsheet, newest first.
pub(super) fn history_table(list: &[Entry]) -> String {
    let cell = |s: &str| {
        // a title is what a website made up, so it must not work as a formula
        let s = if s.starts_with(['=', '+', '-', '@']) { format!("'{s}") } else { s.into() };
        format!("\"{}\"", s.replace('"', "\"\""))
    };
    let mut out = String::from("\u{feff}Date,Time,Title,Address\r\n");
    for e in list.iter().rev() {
        let d = local(e.time);
        out += &format!("{}-{:02}-{:02},{},{},{}\r\n", d.wYear, d.wMonth, d.wDay, time(e.time), cell(&e.title), cell(&e.url));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_to_continue() {
        let e = |url: &str, title: &str| Entry::new(url, title);
        let all = [e("https://a.com/1", "One"), e("https://a.com/2", "Two"), e("https://b.com/", "Front"), e("https://g.com/search?q=x", "x - Search"), e("https://c.com/open", "Open"), e("https://a.com/3", "Three"), e("https://a.com/2", "Two"), e("https://d.com/x", "")];
        let found = |max| unfinished(&all, |e| e.title == "Open", max).iter().map(|e| e.title.as_str()).collect::<Vec<_>>();
        assert_eq!((found(6), found(1)), (vec!["Two", "Three"], vec!["Two"]));
        assert!(unfinished(&[e("https://a.com/1", "One"), e("https://a.com/1", "One"), e("https://a.com/1", "One")], |_| false, 6).is_empty());
        assert_eq!(["How tides work - YouTube", "YouTube", "A-YouTube", "Tide | News"].map(|t| without_site(&e("https://www.youtube.com/a", t)).to_string()), ["How tides work", "YouTube", "A-YouTube", "Tide | News"]);
        assert_eq!([30, 240, 3700, 7300, 200_000].map(|s| ago(300_000, 300_000 - s)), ["Just now", "4 min ago", "1 hour ago", "2 hours ago", "2 days ago"]);
    }

    #[test]
    fn names_of_sites() {
        for (host, title, name) in [("www.youtube.com", "(3) A video - YouTube", "YouTube"), ("en.wikipedia.org", "Tide - Wikipedia", "Wikipedia"), ("stackoverflow.com", "Newest Questions - Stack Overflow", "Stack Overflow"),
            ("www.theguardian.com", "News | The Guardian", "The Guardian"), ("x.com", "Home / X", "X"), ("www.bbc.co.uk", "BBC - Home", "BBC"), ("news.google.com", "Google News", "news.google"), ("t.evil.com", "YouTube", "t.evil"),
            ("evil.com", "Google", "evil"), ("ynet.co.il", "\u{5d7}\u{5d3}\u{5e9}\u{5d5}\u{5ea}", "ynet.co.il"), ("192.168.1.1", "Router 1", "192.168.1.1"), ("localhost", "localhost", "localhost")] {
            assert_eq!(site_name(host, title), name);
        }
    }

    #[test]
    fn history_as_a_table() {
        let t = history_table(&[Entry { time: 1_700_000_000, ..Entry::new("https://a.com/?q=1,2", "=HYPERLINK(\"x\")") }]);
        assert!(t.contains("2023-11-1") && t.ends_with(",\"'=HYPERLINK(\"\"x\"\")\",\"https://a.com/?q=1,2\"\r\n"), "{t}");
    }

    #[test]
    fn searching() {
        assert!(matches(&words("RUST book"), "The Rust Programming Language", "https://doc.rust-lang.org/book/"));
        assert!(matches(&words("doc.rust"), "x", "https://doc.rust-lang.org/"));
        assert!(!matches(&words("rust python"), "Rust", "https://a.com"));
        assert!(matches(&words(""), "", ""));
        assert!(begins(&words("clo dup"), "Close duplicate tabs", "") && begins(&words("ram"), "Memory", "task ram"));
        assert!(!begins(&words("ose"), "Close tab", ""));
    }

    #[test]
    fn site_matching_for_trim() {
        assert!(same_site("https://www.reddit.com/", "https://reddit.com/r/rust"));
        assert!(same_site("https://x.com/i/flow/login", "https://x.com/"));
        assert!(same_site("https://player.twitch.tv/", "https://www.twitch.tv/"));
        assert!(!same_site("https://notx.com/", "https://x.com/"));
        assert!(!same_site("https://www.youtube.com/", "https://www.reddit.com/"));
        assert!(!same_site("about:blank", "https://x.com/"));
    }

    #[test]
    fn the_same_page() {
        for (a, b) in [("https://www.w3.org/", "https://w3.org"), ("https://W3.org", "https://www.w3.org/"), ("http://localhost:80/a", "http://localhost:80/a/")] {
            assert!(same_page(a, b), "{a} {b}");
        }
        for (a, b) in [("http://w3.org/", "https://w3.org"), ("https://w3.org/A", "https://w3.org/a"), ("https://w3.org/", "https://w3.org/TR"), ("https://www.w3.org", "https://api.w3.org")] {
            assert!(!same_page(a, b), "{a} {b}");
        }
    }

    #[test]
    fn recent_pages() {
        let h: Vec<Entry> = ["https://a.com/", "https://b.com/", "https://a.com/x", "https://b.com/", "https://c.com/"].map(|u| Entry::new(u, "")).into();
        let urls = |here, max| newest(&h, here, max).iter().map(|e| short(&e.url)).collect::<Vec<_>>();
        assert_eq!(urls("https://c.com/", 8), ["b.com", "a.com/x", "a.com"]);
        assert_eq!(urls("", 2), ["c.com", "b.com"]);
        assert!(urls("", 0).is_empty());
    }

    #[test]
    fn likely_pages() {
        let now = 100 * 86_400;
        let at = |u: &str, days: u64| Entry { time: now - days * 86_400, ..Entry::new(u, "") };
        let h = [at("https://old.com/news", 90), at("https://old.com/news", 89), at("https://x.com/news", 2), at("https://x.com/news", 1), at("https://www.news.com/", 50)];
        let urls: Vec<_> = likely(&h, &words("news"), now, 5).iter().map(|e| short(&e.url)).collect();
        assert_eq!(urls, ["www.news.com", "x.com/news", "old.com/news"]);
    }

    #[test]
    fn badges() {
        assert!(initial("https://www.youtube.com/") == Some(Badge::Letter('Y')));
        assert!(initial("https://élan.fr/") == Some(Badge::Letter('É')));
        assert!(initial("file:///C:/x") == Some(Badge::Letter('C')));
        assert!(initial("").is_none());
    }

    #[test]
    fn days() {
        let now = 1_797_964_800;
        assert_eq!(day(now, now), "Today");
        assert_eq!(day(now - 86_400, now), "Yesterday");
        assert_eq!(day(0, now), "Earlier");
        assert!(day(now - 5 * 86_400, now).ends_with("December 2026"));
        assert_eq!((thousands(7).as_str(), thousands(1284).as_str(), thousands(123456).as_str(), thousands(1000000).as_str()), ("7", "1,284", "123,456", "1,000,000"));
    }
}
