//! What is kept for the user: downloads, notes and bookmarks, with undo, backups and clearing it all.
use crate::{frames::push_others, passwords, web::push_for};
use super::{menus::Item, pages::{Act, Badge, Gone, date, time}, *};
use crate::settings::Settings;
use webview2_com::{BytesReceivedChangedEventHandler, StateChangedEventHandler, Microsoft::Web::WebView2::Win32::*};

/// How far back to clear, in seconds; 0 is everything.
pub(super) const CLEAR_TIMES: [(&str, u64); 4] = [("The last hour", 3600), ("The last day", 86_400), ("The last 7 days", 7 * 86_400), ("The beginning", 0)];
const DOWNS_MAX: usize = 200;
const DOWNS: &str = "downloads.txt";
/// Files that can do anything once opened: they are shown in their folder, where Windows does its own check.
const RISKY: [&str; 20] = ["exe", "msi", "bat", "cmd", "com", "ps1", "js", "jse", "vbs", "vbe", "wsf", "scr", "lnk", "reg", "hta", "msix", "appx", "jar", "iso", "url"];
/// What is in a backup. One from an older version has less.
const BACKUP: [&str; 16] = ["bookmarks.txt", "notes.txt", "settings.txt", "themes.txt", "dark.json", "keys.txt", "engines.txt", "tags.txt", "apps.txt", "follow.txt", "containers.txt",
    "sites.txt", "allowed-sites.txt", "hidden-parts.txt", "my-filters.txt", shield::OWN_LISTS];
/// Of those, the ones where every line stands on its own.
const LINES: [&str; 4] = ["allowed-sites.txt", "hidden-parts.txt", "my-filters.txt", shield::OWN_LISTS];

/// Add the lists of a backup to what there is. Where both have a choice, the user's own stays.
/// `had` tells whether a separate login with this number was there before. Hands back those that no number was left for.
fn add_backup(store: &mut Store, from: &Path, had: impl Fn(usize) -> bool) -> Vec<String> {
    let rows = |f: &str| store::parse(&store::read_file(&from.join(f)).unwrap_or_default());
    // a shortcut of one's own is never taken away for one from the backup
    store.change("keys.txt", |list| rows("keys.txt").into_iter().for_each(|e| if !list.iter().any(|x| x.url == e.url || !e.title.is_empty() && x.title == e.title) { list.push(e) }));
    store.change("engines.txt", |list| rows("engines.txt").into_iter().for_each(|e| if !list.iter().any(|x| x.url == e.url || x.place.eq_ignore_ascii_case(&e.place)) { list.push(e) }));
    for f in ["tags.txt", "apps.txt"] {
        store.change(f, |list| rows(f).into_iter().for_each(|e| if !list.iter().any(|x| x.url == e.url) { list.push(e) }));
    }
    // looked at anew: what changed since the backup is no news
    store.change("follow.txt", |list| rows("follow.txt").into_iter().for_each(|e| if list.len() < extra::MOST && !list.iter().any(|x| x.url == e.url) { list.push(Entry::new(e.url, e.title)) }));

    // the number of a separate login in the backup, and here
    let (mut same, mut no_room) = (vec![], vec![]);
    store.change("containers.txt", |list| for e in rows("containers.txt") {
        let Some(was) = e.url.parse().ok().filter(|n| (1..=boxes::MOST).contains(n)) else { continue };
        let known = list.iter().find(|x| x.title.to_lowercase() == e.title.to_lowercase()).and_then(|x| x.url.parse().ok());
        let free = |n: &usize| !list.iter().any(|x| x.url == n.to_string()) && !had(*n);
        match known.or_else(|| std::iter::once(was).chain(1..=boxes::MOST).find(free)) {
            Some(n) => {
                if known.is_none() {
                    list.push(Entry::new(n.to_string(), &e.title));
                }
                same.push((boxes::WORDS[was], boxes::WORDS[n]));
            }
            None => no_room.push(e.title),
        }
    });
    sites::with(|s| s.add(from, |word| match boxes::WORDS[1..].contains(&word) {
        true => same.iter().find(|w| w.0 == word).map(|w| w.1),
        false => Some(word),
    }, |word| boxes::WORDS[1..].contains(&word)));
    ["engines.txt", "tags.txt", "follow.txt", "containers.txt"].into_iter().for_each(|f| store.reload(f));

    for f in LINES {
        let (Some(mine), Some(more)) = (store::read_file(&store.path(f)), store::read_file(&from.join(f))) else {
            store::not_saved(&store.path(f));
            continue;
        };
        let new: Vec<&str> = more.lines().filter(|l| !mine.lines().any(|m| m == *l) && (f != shield::OWN_LISTS || l.starts_with("https://"))).collect();
        if !new.is_empty() {
            store::save_file(&store.path(f), &format!("{}{}{}\n", mine.trim_end(), if mine.trim().is_empty() { "" } else { "\n" }, new.join("\n")));
        }
    }
    no_room
}

/// The last thing that can be taken back.
pub(super) enum Undo {
    Bookmarks(Vec<Entry>),
    History(Vec<Entry>),
    /// So many closed tabs.
    Tabs(usize),
    Notes(Vec<Entry>),
    /// The themes that were saved.
    Looks(Vec<Entry>),
    Settings((Settings, store::Texts), Option<serde_json::Value>),
    /// What was chosen for the dark reader.
    Dark(serde_json::Value),
}

#[derive(Clone, PartialEq, Debug)]
enum State { Running, Paused, Done, Failed(String) }

pub(super) struct Down {
    id: u32,
    /// The tab it came from; the engine stops it when that closes.
    pub tab: u32,
    url: String,
    file: PathBuf,
    time: u64,
    got: i64,
    /// 0 when the website didn't say.
    size: i64,
    state: State,
    op: Option<ICoreWebView2DownloadOperation>,
    asking: Option<Asking>,
    /// Started in this run.
    new: bool,
    /// For the time that is left: when it (re)started, and how much there was then.
    since: (Instant, i64),
    shown: Instant,
    /// Its file is no longer there, as far as `look_for_files` saw.
    lost: bool,
}

/// How a download ends that was running when the program ended.
const CUT: &str = "Stopped when Aqualite closed";

impl Down {
    /// The list, read from the disk by the first window that asks.
    pub fn shared(store: &Store) -> Rc<RefCell<Vec<Down>>> {
        thread_local!(static DOWNS: std::cell::OnceCell<Rc<RefCell<Vec<Down>>>> = const { std::cell::OnceCell::new() });
        DOWNS.with(|d| d.get_or_init(|| Rc::new(RefCell::new(Down::load(store)))).clone())
    }

    fn load(store: &Store) -> Vec<Down> {
        if store.private {
            return vec![];
        }
        let now = Instant::now();
        store.read(DOWNS).into_iter().zip(1..).map(|(e, id)| {
            let (size, state) = match e.place.split_once(' ') {
                Some((n, why)) => (n, State::Failed(why.into())),
                None => (e.place.as_str(), State::Done),
            };
            let size = size.parse().unwrap_or(0);
            Down { id, tab: 0, url: e.url, file: e.title.into(), time: e.time, got: size, size, state, op: None, asking: None, new: false, since: (now, 0), shown: now, lost: false }
        }).collect()
    }

    pub fn running(&self) -> bool {
        matches!(self.state, State::Running | State::Paused)
    }

    pub fn name(&self) -> String {
        self.file.file_name().map_or_else(|| host(&self.url).into(), |n| n.to_string_lossy().into_owned())
    }

    pub fn is_new(&self) -> bool {
        self.new
    }

    /// "pdf"
    fn kind(&self) -> String {
        self.file.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase())
    }

    /// Anyone on the way could have changed it.
    fn open_road(&self) -> bool {
        self.url.starts_with("http://") && !web::at_home(&self.url)
    }

    fn risky(&self) -> bool {
        RISKY.contains(&self.kind().as_str())
    }

    /// Thousandths, when it is known.
    fn share(&self) -> Option<u16> {
        (self.size > 0).then(|| (self.got * 1000 / self.size).clamp(0, 1000) as u16)
    }

    fn note(&self) -> String {
        let of = if self.size > 0 { format!("{} of {}", bytes(self.got), bytes(self.size)) } else { bytes(self.got) };
        match &self.state {
            State::Running => match left(self.got - self.since.1, self.size - self.got, self.since.0.elapsed().as_secs_f64()) {
                Some(t) if self.size > 0 => format!("{of}, {t} left"),
                _ => format!("{of} so far"),
            },
            State::Paused => format!("Paused at {of}"),
            State::Failed(why) => why.clone(),
            State::Done if self.lost => "Moved or deleted".into(),
            State::Done => format!("{}, {}, {} {}{}", bytes(self.got), host(&self.url), date(self.time), time(self.time), if self.open_road() { ", not a secure connection" } else { "" }),
        }
    }
}

/// The icon for a kind of file, by its ending.
fn file_icon(kind: &str) -> icons::Icon {
    match kind {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "avif" | "bmp" | "svg" | "ico" | "heic" | "tif" | "tiff" => icons::PICTURE,
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" | "wmv" | "ts" => icons::PLAY,
        "mp3" | "wav" | "flac" | "m4a" | "ogg" | "opus" | "aac" | "wma" => icons::MUSIC,
        "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "iso" => icons::ARCHIVE,
        "pdf" | "doc" | "docx" | "txt" | "rtf" | "odt" | "epub" | "md" => icons::PAPER,
        "xls" | "xlsx" | "csv" | "ods" => icons::TABLE,
        "exe" | "msi" | "msix" | "appx" | "bat" | "cmd" => icons::WINDOW,
        _ => icons::FILE,
    }
}

/// "12 MB". Counted as Windows does.
fn bytes(n: i64) -> String {
    let (mut v, mut unit) = (n.max(0) as f64, 0);
    while v >= 1000. && unit < 4 {
        (v, unit) = (v / 1024., unit + 1);
    }
    let name = ["bytes", "KB", "MB", "GB", "TB"][unit];
    if v < 10. && unit > 1 { format!("{v:.1} {name}") } else { format!("{v:.0} {name}") }
}

/// How long `rest` takes when `got` took `secs`.
fn left(got: i64, rest: i64, secs: f64) -> Option<String> {
    if got <= 0 || secs < 2. {
        return None;
    }
    let s = (rest.max(0) as f64 / (got as f64 / secs)) as usize;
    Some(match s {
        0..60 => many(s.max(1), "second"),
        60..3600 => many((s + 30) / 60, "minute"),
        _ => many((s + 1800) / 3600, "hour"),
    })
}

/// Why a download stopped, in words that help.
fn reason(r: COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON) -> &'static str {
    match r {
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED => "Cancelled",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => "Disk is full",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED => "No permission to write in that folder",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED => "Blocked because it looks harmful",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNAUTHORIZED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FORBIDDEN => "The website refused it. Sign in and try again",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_BAD_CONTENT => "The file isn't there any more",
        _ => "Connection lost",
    }
}

/// A file name Windows takes, made from a title.
fn file_name(title: &str) -> String {
    let s: String = title.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).collect();
    let s: String = s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    let s = s.trim_matches(['.', ' ']);
    let base = s.split('.').next().unwrap_or("").to_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str()) || base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT"));
    if s.is_empty() || device { "Page".into() } else { s.into() }
}

impl App {
    // ---- downloads ----

    pub(super) fn download_started(&mut self, tab: u32, op: ICoreWebView2DownloadOperation, asking: Option<Asking>) {
        let id = self.downs.borrow().iter().map(|d| d.id).max().unwrap_or(0) + 1;
        let (url, file) = unsafe { (web::text(|p| op.Uri(p)), PathBuf::from(web::text(|p| op.ResultFilePath(p)))) };
        let mut size = 0;
        let mut t = 0i64;
        unsafe {
            let _ = op.TotalBytesToReceive(&mut size);
            let _ = op.add_StateChanged(&StateChangedEventHandler::create(Box::new(move |_, _| {
                push_for(tab, Ev::DownloadNews(id));
                Ok(())
            })), &mut t);
            let _ = op.add_BytesReceivedChanged(&BytesReceivedChangedEventHandler::create(Box::new(move |_, _| {
                push_for(tab, Ev::DownloadNews(id));
                Ok(())
            })), &mut t);
        }
        if let Some(t) = self.tab(tab).filter(|t| !t.is_site()) {
            t.title = "Download".into(); // the page itself stays empty
        }
        let waits = asking.is_some();
        let now = Instant::now();
        let mut downs = self.downs.borrow_mut();
        // After a broken connection the engine starts again by itself, and reports that as a new download. The old one never ends.
        // shortcut: the same file asked for twice at once from one tab shows once, compare the engine's own ids if it ever gives them
        let again = |d: &Down| d.running() && d.asking.is_none() && d.tab == tab && d.url == url;
        downs.extract_if(.., |d| again(d)).for_each(|d| std::mem::forget(d.op)); // letting go of it silences the new one too
        downs.push(Down { id, tab, url, file: file.clone(), time: pages::now(), got: 0, size: size.max(0), state: State::Running, op: Some(op), asking, new: true, since: (now, 0), shown: now, lost: false });
        if downs.len() > DOWNS_MAX {
            if let Some(i) = downs.iter().position(|d| !d.running()) {
                downs.remove(i);
            }
        }
        drop(downs);
        if waits {
            let name = file.file_name().map_or_else(|| "download".into(), |n| n.to_string_lossy().into_owned());
            ask(Ask::Save { name, folder: file.parent().map(Into::into), then: Box::new(move |p| Ev::SaveTo(id, Some(p))), other: Some(Ev::SaveTo(id, None)) });
        }
        self.keep_downs(); // in case the program never gets to the end
        self.downs_moved(); // the button appears
    }

    /// The list of downloads changed, and every window shows it.
    fn downs_moved(&mut self) {
        self.layout();
        self.refill();
        push_others(|| Ev::Changed(DOWNS.into()));
    }

    /// The user chose where it goes, or that it doesn't.
    pub(super) fn download_place(&mut self, id: u32, to: Option<PathBuf>) {
        let mut downs = self.downs.borrow_mut();
        let Some(i) = downs.iter().position(|d| d.id == id) else { return };
        let asking = downs[i].asking.take();
        match &to {
            Some(p) => downs[i].file = p.clone(),
            None => drop(downs.remove(i)),
        }
        drop(downs); // the engine can call back from here
        if let Some(a) = asking {
            a.answer(to.as_deref());
        }
        self.downs_moved();
    }

    pub(super) fn download_news(&mut self, id: u32) {
        let mut downs = self.downs.borrow_mut();
        let Some(d) = downs.iter_mut().find(|d| d.id == id) else { return };
        let Some(op) = d.op.clone() else { return };
        let (mut state, mut why) = (COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE);
        unsafe {
            let _ = op.State(&mut state);
            let _ = op.InterruptReason(&mut why);
            let _ = op.BytesReceived(&mut d.got);
            let _ = op.TotalBytesToReceive(&mut d.size);
        }
        let file = web::text(|p| unsafe { op.ResultFilePath(p) });
        if !file.is_empty() && d.asking.is_none() {
            d.file = file.into(); // "keep" in the engine's own list can give it another name
        }
        let new = match state {
            COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => State::Done,
            COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED if why == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED => State::Paused,
            COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED => State::Failed(reason(why).into()),
            _ => State::Running,
        };
        if new == d.state {
            // these come many times a second
            if d.shown.elapsed() > Duration::from_millis(300) {
                d.shown = Instant::now();
                drop(downs);
                self.show_downs();
            }
            return;
        }
        if new == State::Running {
            d.since = (Instant::now(), d.got);
        }
        d.state = new.clone();
        let (name, kind, risky, open_road, cancelled) = (d.name(), d.kind(), d.risky(), d.open_road(), why == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED);
        let tab = d.tab;
        if new == State::Done {
            (d.op, d.size, d.lost) = (None, d.got, !d.file.exists());
        }
        drop(downs);
        match new {
            State::Done => {
                // a tab that was only opened for this has nothing to show
                if let Some(i) = self.place(tab).filter(|i| self.tabs.len() > 1 && !self.tabs[*i].is_site() && !self.downloads_in(tab)) {
                    self.remove_tab(i);
                }
                if !risky && !kind.is_empty() && self.opens(&kind) {
                    self.download_do(id, DownDo::Open);
                }
                let doubt = if risky && open_road { " Its website isn't secure, so others could have changed it." } else { "" };
                self.say_with(format!("{name} is ready.{doubt}"), if risky { "Show in folder" } else { "Open" }, Ev::DownloadDo(id, DownDo::Press));
            }
            State::Failed(why) if !cancelled => self.say_with(format!("{name} stopped. {why}."), "Downloads", Ev::Do(Action::Downloads)),
            _ => {}
        }
        self.keep_downs();
        self.show_downs();
    }

    /// When the list opens: on a slow disk this is too much to do each time it is drawn.
    pub(super) fn look_for_files(&self) {
        self.downs.borrow_mut().iter_mut().filter(|d| d.state == State::Done).for_each(|d| d.lost = !d.file.exists());
    }

    fn show_downs(&mut self) {
        if self.front().is_some_and(|t| t.kind == Kind::Downloads) {
            self.refill();
        }
        self.repaint();
        push_others(|| Ev::Repaint);
        let (running, share, _) = self.download_state();
        system::taskbar(self.hwnd, if running > 0 { Some(share) } else { None });
    }

    fn keep_downs(&self) {
        if self.store.private {
            return;
        }
        if self.store.unread(DOWNS) {
            // the list of before couldn't be read at the start
            let mut downs = self.downs.borrow_mut();
            let next = downs.iter().map(|d| d.id).max().unwrap_or(0);
            let mut old = Down::load(&self.store);
            old.iter_mut().for_each(|d| d.id += next);
            downs.splice(0..0, old);
        }
        let rows: Vec<Entry> = self.downs.borrow().iter().filter(|d| d.asking.is_none()).map(|d| Entry {
            url: tools::clean_url(&d.url), title: d.file.to_string_lossy().into(), time: d.time,
            place: match &d.state { State::Failed(why) => format!("{} {why}", d.got), State::Done => d.got.to_string(), _ => format!("{} {CUT}", d.got) },
        }).collect();
        self.store.save(DOWNS, &rows);
    }

    /// Their page is gone, or all pages are.
    pub(super) fn downs_died(&mut self, tab: Option<u32>) {
        let mut any = false;
        for d in self.downs.borrow_mut().iter_mut().filter(|d| d.running() && tab.is_none_or(|t| t == d.tab)) {
            (d.op, d.asking, d.state) = (None, None, State::Failed(if self.leaving { CUT } else { "Stopped because its tab was closed" }.into()));
            any = true;
        }
        if any {
            self.keep_downs();
            self.show_downs();
        }
    }

    pub(super) fn download_do(&mut self, id: u32, what: DownDo) {
        let downs = self.downs.borrow();
        let Some(d) = downs.iter().find(|d| d.id == id) else { return };
        let (state, op, file, url, name, risky) = (d.state.clone(), d.op.clone(), d.file.clone(), d.url.clone(), d.name(), d.risky());
        drop(downs);
        let missing = |app: &mut App| {
            app.look_for_files();
            app.refill();
            app.say("The file was moved or deleted.".into());
        };
        match what {
            DownDo::Press => match (&state, &op) {
                (State::Running, Some(op)) => drop(unsafe { op.Pause() }),
                (State::Paused, Some(op)) => drop(unsafe { op.Resume() }),
                (State::Done, _) if !file.exists() => self.download_do(id, DownDo::Again),
                (State::Done, _) => self.download_do(id, if risky { DownDo::Show } else { DownDo::Open }),
                _ => self.download_do(id, DownDo::Again),
            },
            DownDo::Open if !system::open(&file.to_string_lossy()) => missing(self),
            DownDo::Show if !system::show_file(&file) => missing(self),
            DownDo::Open | DownDo::Show => {}
            DownDo::Always => {
                let kind = file.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
                let (on, mut all) = (self.opens(&kind), self.store.text("opens").split(' ').map(String::from).collect::<Vec<_>>());
                all.retain(|k| !k.is_empty() && *k != kind);
                if !on {
                    all.push(kind.clone());
                }
                self.store.set_text("opens", &all.join(" "));
                self.say(if on { format!(".{kind} files no longer open by themselves.") } else { format!("From now on .{kind} files open as soon as they are here.") });
            }
            DownDo::Clean => {
                let (title, kind) = (format!("{} clean", file.file_stem().unwrap_or_default().to_string_lossy()), file.extension().unwrap_or_default().to_string_lossy().into_owned());
                let clean = std::fs::read(&file).ok().and_then(|b| crate::clean::clean(&b));
                let to = self.free_name(&file.parent().map(Into::into), &title, &kind);
                let saved = clean.zip(to).filter(|(b, to)| std::fs::write(to, b).is_ok()).map(|x| x.1);
                self.saved(saved, "Saved a copy without place, time and camera.");
            }
            DownDo::Copy => self.handle(Ev::Copy(url, "Address copied")),
            DownDo::Again => {
                if let Some(op) = op.filter(|op| web::flag(|b| unsafe { op.CanResume(b) })) {
                    let _ = unsafe { op.Resume() };
                } else if url.starts_with("http") {
                    self.downs.borrow_mut().retain(|d| d.id != id);
                    self.open_at(url, How::Back);
                } else {
                    self.say("Start this one again on its website.".into());
                }
            }
            DownDo::Cancel => {
                if let Some(op) = &op {
                    let _ = unsafe { op.Cancel() };
                }
            }
            DownDo::Remove if matches!(state, State::Running | State::Paused) => self.say("Cancel it first.".into()),
            DownDo::Remove => {
                self.downs.borrow_mut().retain(|d| d.id != id);
                self.keep_downs();
                self.downs_moved();
            }
            DownDo::Bin => {
                if system::to_bin(&file) {
                    self.say(format!("{name} is in the recycle bin."));
                    self.download_do(id, DownDo::Remove);
                } else {
                    missing(self);
                }
            }
        }
    }

    /// Whether files of this kind open by themselves.
    fn opens(&self, kind: &str) -> bool {
        self.store.text("opens").split(' ').any(|k| k == kind)
    }

    /// What can be dragged from this row to another program.
    pub(super) fn draggable(&self, row: usize) -> Option<String> {
        let r = self.rows.get(row)?;
        match (&r.gone, &r.act) {
            (Some(Gone::Down(id)), _) => self.downs.borrow().iter().find(|d| d.id == *id && d.state == State::Done && d.file.exists()).map(|d| d.file.to_string_lossy().into()),
            (_, Act::Open(url)) if url.starts_with("http") => Some(url.clone()),
            _ => None,
        }
    }

    /// The program ended while these were running.
    pub(super) fn offer_cut_downs(&mut self) {
        let mut ids = vec![];
        for d in self.downs.borrow_mut().iter_mut().filter(|d| d.state == State::Failed(CUT.into())) {
            d.state = State::Failed("Not finished".into());
            ids.push(d.id);
        }
        if !ids.is_empty() {
            self.keep_downs();
            self.say_with(format!("{} didn't finish last time.", many(ids.len(), "download")), "Start again", Ev::DownsAgain(ids));
        }
    }

    /// Everything that was downloaded in private windows, to the recycle bin.
    pub(super) fn bin_downs(&self) {
        self.downs.borrow().iter().filter(|d| d.state == State::Done && d.file.exists()).for_each(|d| _ = system::to_bin(&d.file));
    }

    /// How many are running, how far they are together, and whether the last one failed.
    pub(super) fn download_state(&self) -> (usize, Option<u16>, bool) {
        let downs = self.downs.borrow();
        let running: Vec<&Down> = downs.iter().filter(|d| d.running()).collect();
        let known = running.iter().all(|d| d.size > 0);
        let (got, size) = running.iter().fold((0, 0), |a, d| (a.0 + d.got, a.1 + d.size));
        let failed = running.is_empty() && downs.last().is_some_and(|d| d.new && matches!(&d.state, State::Failed(why) if why != "Cancelled"));
        (running.len(), (known && size > 0).then(|| (got * 1000 / size).clamp(0, 1000) as u16), failed)
    }

    pub(super) fn downloads_tip(&self) -> String {
        match self.download_state() {
            (0, _, true) => "A download stopped".into(),
            (0, ..) => hint(Action::Downloads),
            (n, Some(s), _) => format!("{}, {}% done", many(n, "download"), s / 10),
            (n, None, _) => many(n, "download"),
        }
    }

    pub(super) fn down_rows(&self, w: &[String]) -> Vec<Row> {
        let mut out: Vec<Row> = self.downs.borrow().iter().rev().filter(|d| pages::matches(w, &d.name(), &d.url)).map(|d| {
            let gone = d.state == State::Done && d.lost;
            let button = match &d.state {
                State::Running => "Pause",
                State::Paused => "Resume",
                State::Done if gone => "Again",
                State::Done if d.risky() => "Show in folder",
                State::Done => "Open",
                State::Failed(_) => "Try again",
            };
            Row { badge: Some(Badge::Icon(file_icon(&d.kind()))), right: button.into(), pill: true, more: true, gone: Some(Gone::Down(d.id)), bar: d.share().filter(|_| d.running()), ..Row::new(format!("{}{}", draw::FROM_LEFT, d.name()), d.note(), Act::Down(d.id)) }
        }).collect();
        if !out.is_empty() && w.is_empty() {
            out.insert(0, Row::button("Downloads folder", "", "Open", Action::OpenFolder));
        }
        out
    }

    pub(super) fn down_items(&self, id: u32) -> Vec<Item> {
        let downs = self.downs.borrow();
        let Some(d) = downs.iter().find(|d| d.id == id) else { return vec![] };
        let on = |what, name: &str, can: bool| if can { Item::Do(Ev::DownloadDo(id, what), name.into()) } else { menus::unable(Ev::DownloadDo(id, what), name.into()) };
        let there = d.state == State::Done && d.file.exists();
        vec![
            on(DownDo::Open, "Open", there), on(DownDo::Show, "Show in folder", there), on(DownDo::Copy, "Copy download address", true),
            if d.risky() || d.kind().is_empty() { Item::Off("Always open files like this".into()) } else { Item::Tick(Ev::DownloadDo(id, DownDo::Always), format!("Always open .{} files", d.kind()), self.opens(&d.kind())) },
            on(DownDo::Clean, "Save a copy without hidden details", there && ["jpg", "jpeg", "png"].contains(&&*d.kind())), Item::Line,
            if d.running() { on(DownDo::Cancel, "Cancel", true) } else { on(DownDo::Again, "Download again", true) },
            on(DownDo::Remove, "Remove from list", !d.running()), on(DownDo::Bin, "Delete file", there),
        ]
    }

    // ---- notes and bookmarks ----

    /// False when it isn't kept.
    pub(super) fn add_note(&mut self, text: &str, from: &str) -> bool {
        if self.store.private {
            self.say("Notes are off in private windows.".into());
            return false;
        }
        let note = Entry { url: from.into(), title: text.split_whitespace().collect::<Vec<_>>().join(" "), time: pages::now(), place: String::new() };
        if !self.change_notes(|list| list.push(note), None) {
            return false;
        }
        if !self.front().is_some_and(|t| t.kind == Kind::Notes) {
            self.say_with("Saved to Notes.".into(), "Show", Ev::Do(Action::Notes));
        }
        true
    }

    /// With the old list, the user can take it back. False when nothing changed, because the notes can't be read.
    pub(super) fn change_notes(&mut self, f: impl FnOnce(&mut Vec<Entry>), old: Option<Vec<Entry>>) -> bool {
        if self.store.private {
            return false;
        }
        let Some((_, new)) = self.store.change("notes.txt", f) else { return false }; // another window may have added some
        self.notes = new;
        self.refill();
        if let Some(old) = old {
            self.undo = Some(Undo::Notes(old));
            self.say_with("Note removed.".into(), "Undo", Ev::Undo);
        }
        true
    }

    pub(super) fn marks_changed(&mut self) {
        self.measure_bar();
        self.layout();
        self.refill();
    }

    pub(super) fn import(&mut self, name: &str, file: &Path) {
        let Some(done) = self.store.import(file) else {
            return tell(format!("No bookmarks found in {name}. Choose a file that a browser made with \"Export bookmarks\"."));
        };
        let Some(old) = done else { return };
        match self.store.bookmarks.len() - old.len() {
            0 => self.say(format!("You already have all bookmarks from {name}.")),
            n => {
                self.undo = Some(Undo::Bookmarks(old));
                self.marks_changed();
                self.say_with(format!("Added {}.", many(n, "bookmark")), "Undo", Ev::Undo);
            }
        }
    }

    pub(super) fn import_passwords(&mut self, file: &Path) {
        match passwords::import(&self.dir, file) {
            Err(why) => tell(why.into()),
            Ok((n, left)) => {
                let left = if left > 0 { format!(" {} left out: no website or no password in it.", many(left, "row")) } else { String::new() };
                tell(format!("{} ready. Close Aqualite and open it again to add them.{left}\n\nDelete the file once they are in: anyone who opens it can read your passwords.", many(n, "password")));
            }
        }
    }

    /// Before the engine starts, the only time its list can be changed.
    pub(super) fn add_passwords(&mut self) {
        thread_local!(static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
        if self.store.private || DONE.replace(true) {
            return;
        }
        match passwords::add_waiting(&self.dir) {
            None => {}
            Some(Ok((n, 0))) => self.say(format!("{} added. You can delete the file they came from.", many(n, "password"))),
            Some(Ok((n, had))) => self.say(format!("{} added, {had} left as they were: that site and user name had one already.", many(n, "password"))),
            Some(Err(why)) => tell(format!("Your imported passwords are not in yet. They wait, because {why}.")),
        }
    }

    pub(super) fn undo(&mut self) {
        let Some(undo) = self.undo.take() else { return };
        self.say(String::new());
        match undo {
            Undo::Bookmarks(old) => {
                self.store.change_bookmarks(|list| *list = old);
                self.marks_changed();
            }
            Undo::History(old) => {
                self.store.change_history(|list| *list = old);
                self.refill();
            }
            Undo::Notes(old) => drop(self.change_notes(|list| *list = old, None)),
            Undo::Looks(old) => self.change_looks(|list| *list = old, None),
            Undo::Tabs(n) => (0..n).for_each(|_| self.reopen()),
            Undo::Dark(old) => {
                crate::dark::with(|p| p.swap(Some(old)));
                self.dark_changed();
            }
            Undo::Settings(old, look) => {
                self.store.swap_settings(Some(old));
                if let Some(look) = look {
                    crate::dark::with(|p| p.swap(Some(look)));
                }
                self.load_theme();
                self.apply_settings();
                self.refill();
            }
        }
    }

    pub fn writes_note(&self) -> bool {
        self.front().is_some_and(|t| t.kind == Kind::Notes)
    }

    /// Enter in the search box only goes to the setting that was found, or it would change it unseen.
    pub fn found_setting(&self) -> bool {
        self.front().is_some_and(|t| t.kind == Kind::Settings) && self.has_row()
    }

    // ---- files ----

    pub(super) fn saved(&mut self, file: Option<PathBuf>, text: &str) {
        match file {
            Some(p) => self.say_with(text.into(), "Show", Ev::ShowFile(p)),
            None => self.say("The file could not be saved.".into()),
        }
    }

    /// A name that isn't taken yet, in a folder that is made if needed.
    pub(super) fn free_name(&self, dir: &Option<PathBuf>, title: &str, ext: &str) -> Option<PathBuf> {
        let dir = dir.as_ref()?;
        std::fs::create_dir_all(dir).ok()?;
        let name = file_name(title);
        (1..1000).map(|i| dir.join(if i == 1 { format!("{name}.{ext}") } else { format!("{name} ({i}).{ext}") })).find(|p| !p.exists())
    }

    pub(super) fn backup(&mut self, to: &Path) {
        let name = format!("Aqualite backup {}", date(pages::now()));
        let Some(dir) = (1..1000).map(|i| to.join(if i == 1 { name.clone() } else { format!("{name} ({i})") })).find(|p| !p.exists()) else { return };
        let copy = |f: &str| {
            let from = self.dir.join(f);
            !from.exists() || std::fs::copy(from, dir.join(f)).is_ok()
        };
        let ok = std::fs::create_dir_all(&dir).is_ok() && BACKUP.into_iter().all(copy);
        self.saved(ok.then_some(dir), "Backup saved. Passwords and cookies are not in it.");
    }

    /// Adds to what there is; only the settings are replaced.
    pub(super) fn restore_backup(&mut self, from: &Path) {
        if self.store.private {
            return self.say("Do this in a normal window.".into());
        }
        if !BACKUP.iter().any(|f| from.join(f).exists()) {
            return tell("There is no backup in this folder. Choose the folder named \"Aqualite backup\" and a date.".into());
        }
        if let Some(f) = BACKUP.iter().find(|f| store::read_file(&from.join(f)).is_none()) {
            return tell(format!("The backup could not be restored. Aqualite can't read {f} in it. Nothing has changed."));
        }
        let other = Store::load(from.into(), true);
        let notes = other.read("notes.txt");
        self.add_looks(other.read("themes.txt"));
        let marks = other.bookmarks.clone();
        self.store.change_bookmarks(|list| marks.into_iter().for_each(|b| if !list.iter().any(|x| x.url == b.url) { list.push(b) }));
        self.change_notes(|list| notes.into_iter().for_each(|n| if !list.contains(&n) { list.push(n) }), None);
        let no_room = add_backup(&mut self.store, from, |n| boxes::had_jar(&self.dir, n));
        commands::set_own(&self.store.read("keys.txt"));
        shield::with(|s| s.read_choices());
        if from.join("dark.json").exists() {
            crate::dark::with(|p| p.restore(from));
        }
        if from.join("settings.txt").exists() {
            self.store.swap_settings(Some(other.into_settings()));
        }
        self.load_theme();
        self.apply_settings();
        self.marks_changed();
        self.look_at_followed();
        crate::update_filters(false); // the lists and rules of the backup
        if !no_room.is_empty() {
            tell(format!("There was no room for every separate login. These were left out: {}.", no_room.join(", ")));
        }
        if self.tabs.iter().any(|t| t.page().is_some()) {
            self.say_with("Restored. Open pages change when they are loaded again.".into(), "Reload all", Ev::Do(Action::ReloadAll));
        } else {
            self.say("Restored.".into());
        }
    }

    // ---- clearing ----

    pub(super) fn clear_menu(&mut self) {
        let items = CLEAR_TIMES.iter().enumerate().map(|(i, t)| Item::Tick(Ev::ClearFrom(i), t.0.into(), i == self.clear_from)).collect();
        self.menu_at_row(items);
    }

    pub(super) fn ask_clear(&mut self) {
        let [_, cookies, .., passwords] = self.clear;
        let what = if self.clear_from == 3 { "everything you chose".to_string() } else { format!("what you chose from {}", CLEAR_TIMES[self.clear_from].0.to_lowercase()) };
        let mut more = String::new();
        if cookies {
            more += "You will be signed out of most websites. ";
        }
        if passwords {
            more += "Saved passwords go too and can't be brought back. ";
        }
        ask(Ask::Confirm { main: format!("Delete {what}?"), more: more + "This can't be undone.", yes: "Delete", no: "Cancel", then: Ev::ClearNow, other: None });
    }

    pub(super) fn clear_now(&mut self) {
        let from = match CLEAR_TIMES[self.clear_from].1 {
            0 => 0,
            secs => pages::now().saturating_sub(secs),
        };
        // what could bring it back
        (self.undo, self.used) = (None, vec![]);
        if self.clear[0] {
            self.store.change_history(|list| list.retain(|e| e.time < from));
            self.closed.retain(|e| e.time < from);
            self.save_closed();
            self.last_tabs.clear();
            self.tidy_files();
            for t in &mut self.tabs {
                t.trail.clear();
            }
        }
        if self.clear[3] {
            self.downs.borrow_mut().retain(|d| d.running() || d.time < from);
            self.keep_downs();
        }
        let keep = sites::with(|s| s.all(sites::STAY));
        let kinds = web::CLEAR_KINDS.iter().zip(self.clear).filter(|k| k.1).fold(0, |a, k| a | k.0);
        for jar in self.all_jars() {
            let keep = keep.clone();
            self.clearing += 1;
            self.in_jar(jar, move |p| p.clear_data(from, kinds, keep));
        }
        if self.clear[5] {
            passwords::forget(&self.dir);
        }
        self.clear[5] = false; // never by accident the next time
        self.layout();
        self.refill();
    }

    pub(super) fn cleared(&mut self, ok: bool) {
        if ok {
            let _ = std::fs::remove_file(self.dir.join("clear-at-start"));
        }
        if self.leaving {
            return self.handle(Ev::Leave);
        }
        self.job_done();
        self.clearing = self.clearing.saturating_sub(1);
        if self.front().is_some_and(|t| t.kind == Kind::Clear) && self.clearing == 0 || !ok {
            self.say(if ok { "Deleted." } else { "Some data could not be deleted. Close other tabs and try again." }.into());
        }
    }

    /// Cookies that should have gone at the last exit.
    pub(super) fn clear_leftovers(&mut self) {
        if !self.store.private && self.dir.join("clear-at-start").exists() {
            // shortcut: the first page may still be loaded with them, start pages from here if that matters
            self.with_page(|p| p.clear_data(0, web::CLEAR_KINDS[1], sites::with(|s| s.all(sites::STAY))));
        }
    }

    // ---- the clock ----

    /// Only runs while something on the screen needs it.
    pub(super) fn set_clock(&self) {
        let wait = match self.front().map(|t| t.kind) {
            _ if self.minimised() => 0,
            Some(Kind::Memory) => 2000,
            Some(Kind::Home) if self.on(Setting::Clock) => (60 - pages::now() % 60) as u32 * 1000 + 50,
            _ => 0,
        };
        unsafe {
            if wait > 0 { SetTimer(Some(self.hwnd), TIMER_CLOCK, wait, None); } else { let _ = KillTimer(Some(self.hwnd), TIMER_CLOCK); }
        }
    }

    pub(super) fn tick(&mut self) {
        if self.front().is_some_and(|t| t.kind == Kind::Memory) {
            match &web::engine() {
                Some(env) => drop(web::processes(&env)),
                None => self.processes_known(vec![]),
            }
        }
        if self.at_home() {
            self.refill(); // how long ago pages were read
        }
        self.repaint();
        self.set_clock();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_times() {
        assert_eq!((bytes(0).as_str(), bytes(2048).as_str(), bytes(12 << 20).as_str(), bytes(1_610_612_736).as_str()), ("0 bytes", "2 KB", "12 MB", "1.5 GB"));
        assert_eq!(left(10, 60, 10.).as_deref(), Some("1 minute"));
        assert_eq!(left(10, 5, 10.).as_deref(), Some("5 seconds"));
        assert!(left(0, 5, 10.).is_none() && left(5, 5, 0.5).is_none());
    }

    #[test]
    fn a_backup_adds() {
        let dir = std::env::temp_dir().join(format!("aqualite-restore-{}", std::process::id()));
        let (mine, from) = (dir.join("mine"), dir.join("backup"));
        let write = |d: &Path, files: &[(&str, &str)]| files.iter().for_each(|(f, t)| std::fs::write(d.join(f), t).unwrap());
        for d in [&mine, &from] {
            std::fs::create_dir_all(d).unwrap();
        }
        write(&mine, &[("keys.txt", "Mute\tF8\n"), ("engines.txt", "https://a.com/?q=%s\ta\t0\ta\n"), ("tags.txt", "https://a.com/\tmy note\n"),
            ("containers.txt", "1\tWork\n2\tHome\n"), ("sites.txt", "a.com\tin2 popups\n"), ("allowed-sites.txt", "a.com\n"), ("my-lists.txt", "https://l.com/1")]);
        // one is Home here, two is another one, and only four is still free
        write(&from, &[("keys.txt", "Mute\tF9\nPin\tF8\nUnload\tF7\n"), ("engines.txt", "https://b.com/?q=%s\tb\t0\tA\nhttps://c.com/?q=%s\tc\t0\tc\n"),
            ("tags.txt", "https://a.com/\ttheirs\nhttps://b.com/\tb\n"), ("apps.txt", "https://app.com/\tapp\n"), ("follow.txt", "https://f.com/\tf\t5\t00ff\n"),
            ("containers.txt", "1\thome\n2\tBank\n3\tShop\n"), ("sites.txt", "a.com\tin1 in2 muted\nb.com\tin1\nc.com\tin2\nd.com\tin3\n"),
            ("allowed-sites.txt", "a.com\nb.com\n"), ("hidden-parts.txt", "a.com\t.x\n"), ("my-lists.txt", "https://l.com/1\nhttps://l.com/2\nhttp://bad.com/\n")]);
        let mut s = Store::load(mine.clone(), false);
        sites::with(|x| x.init(&mine, false));
        let text = |f: &str| std::fs::read_to_string(mine.join(f)).unwrap();
        assert_eq!(add_backup(&mut s, &from, |n| n != 4), ["Shop"]);
        let once: Vec<String> = BACKUP.iter().filter(|f| mine.join(f).exists()).map(|f| text(f)).collect();
        assert_eq!(s.read("keys.txt").iter().map(|e| (e.url.as_str(), e.title.as_str())).collect::<Vec<_>>(), [("Mute", "F8"), ("Unload", "F7")]);
        assert_eq!(s.engines.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["a", "c"]);
        assert_eq!((s.tag("https://a.com/"), s.tag("https://b.com/"), s.read("apps.txt").len()), ("my note", "b", 1));
        assert_eq!((s.followed[0].time, s.followed[0].place.as_str()), (0, ""));
        assert_eq!(s.jars.iter().map(|e| (e.url.as_str(), e.title.as_str())).collect::<Vec<_>>(), [("1", "Work"), ("2", "Home"), ("4", "Bank")]);
        assert_eq!(text("sites.txt"), "a.com\tin2 muted popups\nb.com\tin2\nc.com\tin4\n");
        assert_eq!((text("allowed-sites.txt"), text("hidden-parts.txt"), text("my-lists.txt")), ("a.com\nb.com\n".into(), "a.com\t.x\n".into(), "https://l.com/1\nhttps://l.com/2\n".into()));
        // the same one again, and one of an older version, change nothing
        add_backup(&mut s, &from, |n| n != 4);
        BACKUP[5..].iter().for_each(|f| drop(std::fs::remove_file(from.join(f))));
        assert!(add_backup(&mut s, &from, |_| false).is_empty());
        assert_eq!(BACKUP.iter().filter(|f| mine.join(f).exists()).map(|f| text(f)).collect::<Vec<_>>(), once);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn names() {
        assert_eq!(file_name("a/b: c?\n d."), "a b c d");
        assert_eq!((file_name("..."), file_name("con"), file_name("LPT1.x")), ("Page".into(), "Page".into(), "Page".into()));
    }
}
