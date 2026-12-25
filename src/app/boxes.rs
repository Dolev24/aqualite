//! Several lives in one browser: containers (tabs with cookies of their own), profiles (everything of its own),
//! and the side panel, a tab that stays beside whichever other tab is in front.
use super::{menus::Item, *};

/// Containers there can be at once: the site list has a word for each, and more than these nobody tells apart.
pub(super) const MOST: usize = 9;
/// "Always open in this container", by number.
pub const WORDS: [&str; MOST + 1] = ["", "in1", "in2", "in3", "in4", "in5", "in6", "in7", "in8", "in9"];
/// Its cookies go when its last tab closes. This one stands for a new one, the numbers after it are used.
pub(super) const FLEETING: u8 = 100;
/// Bookmarks in this folder are offered for the side panel too.
const PANEL_FOLDER: &str = "Side panel";
const PANEL_SITES: [(&str, &str); 10] = [("WhatsApp", "https://web.whatsapp.com/"), ("Telegram", "https://web.telegram.org/"), ("Messenger", "https://www.messenger.com/"), ("Discord", "https://discord.com/app"),
    ("Claude", "https://claude.ai/"), ("ChatGPT", "https://chatgpt.com/"), ("Gemini", "https://gemini.google.com/"), ("YouTube Music", "https://music.youtube.com/"), ("Spotify", "https://open.spotify.com/"), ("Google Translate", "https://translate.google.com/")];

/// In `tabs.txt` the container of a tab comes before the rest.
pub(super) fn with_jar(jar: u8, place: String) -> String {
    if jar == 0 || jar >= FLEETING { place } else { format!("in{jar}|{place}") }
}

pub(super) fn jar_from(place: &str) -> (u8, &str) {
    let split = place.strip_prefix("in").and_then(|p| p.split_once('|'));
    split.and_then(|(n, rest)| Some((n.parse().ok().filter(|n| *n < FLEETING)?, rest))).unwrap_or((0, place))
}

/// Before the engine starts: delete what containers left that are gone, or all of them.
pub(super) fn tidy(dir: &Path, list: &[Entry], private: bool, all: bool) {
    thread_local!(static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if private || DONE.replace(true) {
        return;
    }
    let Ok(found) = std::fs::read_dir(dir.join("web").join("EBWebView")) else { return };
    for f in found.flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        let Some(n) = name.strip_prefix("WV2Profile_box").and_then(|n| n.parse::<u8>().ok()) else { continue };
        if all || !list.iter().any(|e| e.url == n.to_string()) {
            let _ = std::fs::remove_dir_all(f.path());
        }
    }
}

/// Letters that a folder may have in its name.
pub fn profile_name(name: &str) -> Option<String> {
    let name: String = name.trim().chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).take(30).collect();
    Some(name.trim().to_string()).filter(|n| !n.is_empty())
}

thread_local! {
    /// The containers deleted in this run: the engine opens no page in a new one of the same name.
    static GONE: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(vec![]) };
}

/// Whether old cookies are still there under this number. `tidy` deletes those at the next start.
pub(super) fn had_jar(dir: &Path, n: usize) -> bool {
    GONE.with_borrow(|g| g.contains(&(n as u8))) || dir.join(format!("web/EBWebView/WV2Profile_box{n}")).exists()
}

impl App {
    // ---- containers ----

    fn jar_name(&self, jar: u8) -> &str {
        if jar >= FLEETING { "Temporary" } else { self.store.jars.iter().find(|e| e.url == jar.to_string()).map_or("Separate login", |e| &e.title) }
    }

    /// The line under a tab.
    pub(super) fn jar_colour(&self, jar: u8) -> u32 {
        if jar >= FLEETING { self.theme.dim } else { self.theme.hue(jar as usize + 3) }
    }

    pub(super) fn jar_tip(&self, jar: u8) -> Option<String> {
        (jar > 0).then(|| format!("Separate login: {}", self.jar_name(jar)))
    }

    /// The container a website always opens in.
    pub(super) fn jar_for(&self, url: &str) -> Option<u8> {
        if self.store.private { return None }
        self.store.jars.iter().filter_map(|e| e.url.parse::<u8>().ok()).find(|n| sites::with(|s| s.has(url, WORDS[*n as usize % WORDS.len()])))
    }

    /// Give a tab without a page the container it belongs in.
    pub(super) fn settle_jar(&mut self, id: u32, from: u8) {
        let Some(url) = self.tab(id).map(|t| t.url.clone()) else { return };
        let jar = self.jar_for(&url).unwrap_or(from);
        if let Some(t) = self.tab(id).filter(|t| matches!(t.view, View::None)) {
            t.jar = jar;
        }
    }

    /// The same page once more, as somebody else.
    pub(super) fn move_to_jar(&mut self, id: u32, jar: u8) {
        let jar = if jar == FLEETING { self.fleeting() } else { jar };
        self.empty_jar(id);
        let Some(t) = self.tab(id).filter(|t| t.jar != jar) else { return };
        if let Some(popup) = t.drop_page() {
            popup.finish(None);
        }
        t.jar = jar;
        if t.kind == Kind::Web {
            self.start_page(id, None);
        }
        self.layout();
    }

    pub(super) fn new_in_jar(&mut self, jar: u8) {
        let id = self.add_tab(self.new_place(), Kind::Home, String::new());
        if let Some(t) = self.tab(id) {
            t.jar = jar;
        }
        self.select_id(id);
    }

    pub(super) fn fleeting(&self) -> u8 {
        thread_local!(static LAST: std::cell::Cell<u8> = const { std::cell::Cell::new(FLEETING) });
        let used = |a: &App| a.tabs.iter().any(|t| t.jar == LAST.get());
        for _ in FLEETING..u8::MAX {
            LAST.set(LAST.get().checked_add(1).unwrap_or(FLEETING + 1));
            if !used(self) && frames::find(|_, a| used(a).then_some(())).is_none() {
                break;
            }
        }
        LAST.get()
    }

    /// Temporary, or deleted: nothing of it may stay.
    pub(super) fn brief(&self, jar: u8) -> bool {
        jar >= FLEETING || jar > 0 && !self.store.jars.iter().any(|e| e.url == jar.to_string())
    }

    /// None, the containers that stay, and the temporary ones of this window.
    pub(super) fn all_jars(&self) -> Vec<u8> {
        let mut all: Vec<u8> = self.store.jars.iter().filter_map(|e| e.url.parse().ok()).chain(self.tabs.iter().map(|t| t.jar)).chain([0]).collect();
        all.sort();
        all.dedup();
        all
    }

    /// The container of the website in front.
    pub(super) fn jar_here(&self) -> u8 {
        self.front().filter(|t| t.is_site()).map_or(0, |t| t.jar)
    }

    /// The one that this link belongs in, when that is another than `now`.
    pub(super) fn other_jar(&self, url: &str, now: u8) -> bool {
        self.jar_for(url).is_some_and(|j| j != now)
    }

    /// Before a page closes: when it is the last one of a temporary or deleted container, nothing of that stays.
    /// `tidy` deletes at the next start what the engine leaves.
    pub(super) fn empty_jar(&self, id: u32) {
        let Some(t) = self.tabs.iter().find(|t| t.id == id && self.brief(t.jar)) else { return };
        let used = |a: &App| a.tabs.iter().any(|o| o.jar == t.jar && o.id != id);
        if let Some(p) = t.page().filter(|_| !used(self) && frames::find(|_, a| used(a).then_some(())).is_none()) {
            p.drop_profile();
        }
    }

    pub(super) fn add_jar(&mut self, name: String) {
        if let Some(n) = self.make_jar(&name) {
            self.new_in_jar(n);
        }
    }

    fn make_jar(&mut self, name: &str) -> Option<u8> {
        self.store.again("containers.txt");
        if self.store.unread("containers.txt") {
            store::not_saved(&self.store.path("containers.txt"));
            return None; // it could get the number of one that is there
        }
        let Some(n) = (1..=MOST).find(|n| !self.store.jars.iter().any(|e| e.url == n.to_string()) && !had_jar(&self.dir, *n)) else {
            let what = if self.store.jars.len() < MOST { "Restart Aqualite first" } else { "Delete one first" };
            self.say(format!("There can be {MOST} separate logins. {what}."));
            return None;
        };
        self.store.jars.push(Entry::new(n.to_string(), name.trim()));
        self.store.save("containers.txt", &self.store.jars);
        Some(n as u8)
    }

    pub(super) fn rename_jar(&mut self, jar: u8, name: String) {
        self.store.again("containers.txt");
        if let Some(e) = self.store.jars.iter_mut().find(|e| e.url == jar.to_string()) {
            e.title = name.trim().into();
        }
        self.store.save("containers.txt", &self.store.jars);
    }

    pub(super) fn delete_jar(&mut self, jar: u8) {
        self.store.again("containers.txt");
        GONE.with_borrow_mut(|g| g.push(jar));
        self.store.jars.retain(|e| e.url != jar.to_string());
        self.store.save("containers.txt", &self.store.jars);
        let word = WORDS[jar as usize % WORDS.len()];
        for site in sites::with(|s| s.all(word)) {
            sites::with(|s| s.set(&site, word, false));
        }
        self.close_jar(jar);
        frames::push_others(move || Ev::JarGone(jar));
        self.say("Separate login deleted. What is left of its data goes at the next start.".into());
    }

    pub(super) fn close_jar(&mut self, jar: u8) {
        if !self.bare && !self.tabs.is_empty() && self.tabs.iter().all(|t| t.jar == jar) {
            self.add_tab(self.tabs.len(), Kind::Home, String::new()); // or the window would close
        }
        while let Some(i) = self.tabs.iter().position(|t| t.jar == jar) {
            self.remove_tab(i);
        }
        self.closed.retain(|e| several::row_jar(e) != jar);
        self.save_closed();
    }

    /// For one tab: which container it is in.
    pub(super) fn jar_items(&self, i: usize) -> Item {
        let Some(t) = self.tabs.get(i).filter(|_| !self.store.private) else { return Item::With(icons::PERSON, Item::Off("Separate login".into()).into()) };
        let (id, now) = (t.id, t.jar);
        let mut m = vec![Item::Tick(Ev::ToJar(id, 0), "None, the normal login".into(), now == 0)];
        m.extend(self.jar_list().map(|(n, name)| Item::Tick(Ev::ToJar(id, n), name, now == n)));
        m.push(Item::Tick(Ev::ToJar(id, FLEETING), "Temporary".into(), now >= FLEETING));
        if t.is_site() && (1..FLEETING).contains(&now) {
            let (site, word) = (host(&t.url).to_string(), WORDS[now as usize % WORDS.len()]);
            let on = sites::with(|s| s.has(&t.url, word));
            m.extend([Item::Line, Item::Tick(Ev::AlwaysJar(site.clone(), if on { 0 } else { now }), format!("Always open {site} with this one"), on)]);
        }
        m.extend([Item::Line, Item::Do(Ev::AskJar(0), "New separate login...".into())]);
        Item::With(icons::PERSON, Item::More("Separate login".into(), m).into())
    }

    /// The same page with the other login, in a tab next to this one.
    pub(super) fn beside_item(&self, i: usize) -> Item {
        let first = self.jar_list().next();
        match self.tabs.get(i).filter(|t| t.is_site() && !self.store.private) {
            Some(t) if t.jar > 0 => Item::Do(Ev::Beside(t.id, 0), "Open next to this with the normal login".into()),
            Some(t) => Item::Do(Ev::Beside(t.id, first.as_ref().map_or(1, |j| j.0)), format!("Open next to this with {}", first.map_or("a separate login".into(), |j| j.1))),
            None => Item::With(icons::PEOPLE, Item::Off("Open next to this with a separate login".into()).into()),
        }
    }

    pub(super) fn open_beside(&mut self, id: u32, jar: u8) {
        let jar = if jar > 0 && self.store.jars.is_empty() { self.make_jar("Second login") } else { Some(jar) };
        let (Some(jar), Some(i)) = (jar, self.place(id)) else { return };
        let (url, title, group) = (self.tabs[i].url.clone(), self.tabs[i].title.clone(), self.tabs[i].group);
        let new = self.add_tab(if self.tabs[i].pinned { self.pins() } else { i + 1 }, Kind::Web, url);
        if let Some(t) = self.tab(new) {
            (t.jar, t.title, t.group, t.opener) = (jar, title, group, id);
        }
        self.select_id(new);
    }

    fn jar_list(&self) -> impl Iterator<Item = (u8, String)> {
        self.store.jars.iter().filter_map(|e| Some((e.url.parse().ok()?, menus::clip(&e.title))))
    }

    /// For the main menu and the plus button.
    pub(super) fn jars_items(&self) -> Vec<Item> {
        if self.store.private {
            return vec![Item::Off("Not in a private window".into())];
        }
        let mut m: Vec<Item> = self.jar_list().map(|(n, name)| Item::With(icons::PERSON, Item::More(name, vec![
            Item::Do(Ev::NewIn(n), "New tab with it".into()), Item::Do(Ev::AskJar(n), "Rename...".into()), Item::Do(Ev::AskJarGone(n), "Delete...".into())]).into())).collect();
        if m.is_empty() {
            m.push(Item::Off("To be signed in twice on the same site".into()));
        }
        m.extend([Item::Line, self.cmd(Action::NewJar), self.cmd(Action::FleetingTab)]);
        m
    }

    // ---- the side panel ----

    /// The tab in the side panel, if it shows now.
    pub(super) fn docked(&self) -> Option<u32> {
        let id = self.dock.filter(|id| !self.is_active(*id) && !self.beside().contains(id))?;
        let room = self.room();
        (self.bars() && !self.bare && room.right - room.left >= self.px(240) + self.beside_dock()).then_some(id)
    }

    /// What the pages next to it need at least.
    fn beside_dock(&self) -> i32 {
        self.px(if self.beside().is_empty() { 380 } else { 660 })
    }

    /// Where it is: left of the page when the tabs are at the right.
    pub(super) fn dock_rect(&self) -> Option<RECT> {
        self.docked()?;
        let r = self.room();
        let w = self.px(self.dock_wide).clamp(self.px(240), r.right - r.left - self.beside_dock());
        Some(if self.on(Setting::SideRight) { RECT { right: r.left + w, ..r } } else { RECT { left: r.right - w, ..r } })
    }

    pub(super) fn drag_dock(&mut self, x: i32) {
        let r = self.room();
        let w = if self.on(Setting::SideRight) { x - r.left } else { r.right - x };
        self.dock_wide = (w * 100 / self.px(100).max(1)).clamp(240, 1600);
        self.layout();
    }

    pub(super) fn keep_dock(&mut self) {
        if self.store.private {
            return; // private windows leave no address behind
        }
        let url = self.dock.and_then(|id| self.tab(id)).map_or(String::new(), |t| t.url.clone());
        self.store.set_text("dock", &format!("{} {url}", self.dock_wide));
    }

    /// The panel of the last run, if its tab came back.
    pub(super) fn restore_dock(&mut self) {
        let text = self.store.text("dock").to_string();
        let (wide, url) = text.split_once(' ').unwrap_or(("", ""));
        self.dock_wide = wide.parse().unwrap_or(400).clamp(240, 1600);
        self.dock = self.tabs.iter().find(|t| !url.is_empty() && t.url == url).map(|t| t.id);
    }

    /// This page into the panel, or the panel away.
    pub(super) fn toggle_dock(&mut self) {
        if self.dock.take().is_some() {
            self.keep_dock();
            return self.layout();
        }
        let Some(id) = self.front().filter(|t| t.is_site()).map(|t| t.id) else { return self.say("Open a website first, or choose one in the menu under Side panel.".into()) };
        self.unpair(id);
        self.set_dock(id);
        // the panel stands beside something else
        match (0..self.tabs.len()).filter(|i| self.tabs[*i].id != id).max_by_key(|i| self.tabs[*i].last_used) {
            Some(i) => self.select(i),
            None => self.act(Action::NewTab),
        }
    }

    fn set_dock(&mut self, id: u32) {
        self.dock = Some(id);
        self.keep_dock();
        self.wake(id);
        self.layout();
        if self.docked().is_none() && !self.is_active(id) {
            self.say("Make the window wider to see the side panel.".into());
        }
    }

    pub(super) fn dock_site(&mut self, url: String) {
        let there = self.tabs.iter().find(|t| host(&t.url) == host(&url) && !self.is_active(t.id)).map(|t| t.id);
        let id = there.unwrap_or_else(|| {
            let id = self.add_tab(self.tabs.len(), Kind::Web, url);
            self.settle_jar(id, 0);
            id
        });
        self.set_dock(id);
    }

    pub(super) fn dock_items(&self) -> Vec<Item> {
        let mut m = vec![if self.dock.is_some() { menus::act(Action::Dock, "Close the side panel") } else { self.cmd(Action::Dock) }, Item::Line];
        let own: Vec<(String, String)> = self.store.bookmarks.iter().filter(|b| b.place == PANEL_FOLDER).map(|b| (layout::bar_name(b).into(), b.url.clone())).collect();
        m.extend(PANEL_SITES.iter().map(|(n, u)| (n.to_string(), u.to_string())).chain(own).map(|(n, u)| Item::Do(Ev::DockSite(u), menus::clip(&n))));
        m.extend([Item::Line, Item::Off(format!("Bookmarks in a folder \"{PANEL_FOLDER}\" show here too"))]);
        m
    }

    // ---- profiles ----

    /// The name of this one; empty for the first.
    pub(super) fn profile(&self) -> &str {
        let folder = |p: Option<&Path>| p.and_then(|p| p.file_name()).and_then(|n| n.to_str()).map(str::to_string);
        if folder(self.dir.parent()).as_deref() == Some("profiles") { self.dir.file_name().and_then(|n| n.to_str()).unwrap_or("") } else { "" }
    }

    pub(super) fn profile_items(&self) -> Vec<Item> {
        let now = self.profile();
        let root = if now.is_empty() { self.dir.join("profiles") } else { self.dir.with_file_name("") };
        let mut names: Vec<String> = std::fs::read_dir(root).into_iter().flatten().flatten().filter(|f| f.path().is_dir()).map(|f| f.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        let mut m = vec![Item::Tick(Ev::Profile(String::new()), "First profile".into(), now.is_empty())];
        m.extend(names.into_iter().map(|n| Item::Tick(Ev::Profile(n.clone()), menus::clip(&n), n == now)));
        m.extend([Item::Line, self.cmd(Action::NewProfile)]);
        if !now.is_empty() {
            m.push(Item::Do(Ev::ProfileLink, "Desktop shortcut for this one".into()));
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn containers_in_the_tab_list() {
        assert_eq!(jar_from(&with_jar(3, "name|Mail|pin".into())), (3, "name|Mail|pin"));
        assert_eq!(jar_from(&with_jar(0, "pin".into())), (0, "pin"));
        // a temporary one is gone at the next start
        assert_eq!(jar_from(&with_jar(FLEETING, String::new())), (0, ""));
        for odd in ["in", "inx|", "in200|pin", "group|1|0|2|in3|x"] {
            assert_eq!(jar_from(odd), (0, odd));
        }
        assert_eq!(profile_name(" ../Work: a\\b "), Some("Work ab".into()));
        assert_eq!(profile_name("../.."), None);
    }
}
