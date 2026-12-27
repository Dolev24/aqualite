//! What belongs to one website: its menu, zoom, permissions and blocking, and the tools that work on a page.
use super::{menus::{Item, clip}, *};

/// Steps of the zoom, in percent.
const STEPS: [i32; 17] = [25, 33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500];

/// The step after this one, or before.
fn next_step(now: i32, up: bool) -> i32 {
    if up { STEPS.into_iter().find(|s| *s > now).unwrap_or(500) } else { STEPS.into_iter().rev().find(|s| *s < now).unwrap_or(25) }
}

/// The word in `sites` for a zoom.
fn zoom_word(z: i32) -> String {
    format!("zoom{z}")
}

/// "https://example.com" of an address, or of a bare name.
pub(super) fn origin(at: &str) -> String {
    match at.split_once("://") {
        Some((scheme, _)) => format!("{scheme}://{}", at.split_once("://").map_or("", |x| x.1.split(['/', '?', '#']).next().unwrap_or("").rsplit('@').next().unwrap_or(""))),
        None => format!("https://{at}"),
    }
}

/// Text that fake "prove you are human" pages put on the clipboard, for the user to paste into Windows' Run box.
fn is_trap(text: &str) -> bool {
    let t = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    let shell = has(&["powershell", "pwsh", "cmd /", "cmd.exe", "mshta", "wscript", "cscript", "rundll32", "regsvr32", "msiexec", "bitsadmin", "certutil", "conhost"]);
    let fetches = has(&["http:", "https:", "\\\\", "iex", "invoke-", "irm ", "iwr ", "curl", "downloadstring", "frombase64", "-enc", "-e ", "-w h", "hidden"]);
    shell && fetches
}

/// A colour as pages want it.
fn css(c: u32) -> String {
    format!("#{c:06x}")
}

impl App {
    // ---- one site ----

    pub(super) fn site_do(&mut self, site: String, what: SiteDo) {
        let name = host(&if site.contains("://") { site.clone() } else { format!("https://{site}/") }).to_string();
        match what {
            SiteDo::Word(word, on) => {
                sites::with(|s| s.set(&name, word, on));
                match word {
                    sites::POPUPS => {
                        self.tabs.iter().filter_map(Tab::page).for_each(Page::apply);
                        self.reload_for(&name);
                    }
                    sites::NO_SCRIPTS | sites::NO_PICTURES | sites::PHONE | sites::CHROME => self.reload_for(&name),
                    // the user knows there is no secure address and wants the page anyway
                    sites::HTTP if on => {
                        for t in self.tabs.iter_mut().filter(|t| t.insecure.as_ref().is_some_and(|u| host(u) == name)) {
                            if let (Some(url), View::Live(p)) = (t.insecure.take(), &t.view) {
                                p.open(&url);
                            }
                        }
                    }
                    _ => {
                        let ids: Vec<u32> = self.tabs.iter().filter(|t| host(&t.url) == name).map(|t| t.id).collect();
                        ids.into_iter().for_each(|id| self.fit_site(id));
                    }
                }
                self.refill();
                self.repaint();
            }
            SiteDo::Dark => self.darken_site(&origin(&site)),
            SiteDo::Permit(kind, state) => {
                let at = origin(&site);
                self.in_jar(self.jar_here(), move |p| p.permit(kind, &at, state));
            }
            SiteDo::Ads => {
                let url = origin(&site);
                shield::with(|s| s.toggle(&url));
                let on = shield::with(|s| s.is_on(&url));
                self.reload_for(&name);
                self.say_with(format!("Ads are {} on {name}.", if on { "blocked" } else { "allowed" }), "Undo", Ev::Site(site, SiteDo::Ads));
                self.repaint();
            }
            SiteDo::Unhide => {
                shield::with(|s| s.unhide(&origin(&site)));
                self.reload_for(&name);
                self.say_with(format!("Everything shows again on {name}."), "Undo", Ev::Site(site, SiteDo::UndoHide));
            }
            SiteDo::UndoHide => {
                if shield::with(|s| s.undo()) {
                    self.reload_for(&name);
                }
            }
            SiteDo::AskForget => ask(Ask::Confirm {
                main: format!("Delete the cookies and data of {name}?"), more: "You will be signed out there.".into(), yes: "Delete", no: "Cancel", then: Ev::Site(site, SiteDo::Forget), other: None,
            }),
            SiteDo::Forget => {
                let at = origin(&site);
                self.in_jar(self.jar_here(), move |p| p.forget_site(&at));
                self.reload_for(&name);
                self.say(format!("Deleted the data of {name}."));
            }
            SiteDo::Marked => {
                if let Some(b) = self.store.bookmarks.iter().find(|b| b.url == site).cloned() {
                    let items = self.mark_items(&b);
                    self.menu_under(Part::Star, false, items);
                }
            }
            SiteDo::AppGone => self.keep_app(&site, None),
            SiteDo::Shortcut => {
                let title = self.tabs.iter().find(|t| t.url == site).map_or(name, |t| t.label().to_string());
                let ok = system::site_shortcut(&title, &site).is_ok();
                if ok {
                    self.keep_app(&site, Some(&title));
                }
                self.say(if ok { "There is a shortcut on the desktop now." } else { "The shortcut could not be made." }.into());
            }
        }
    }

    /// Load the page in front again if it is of this site, but never throw away what was typed into it.
    fn reload_for(&mut self, name: &str) {
        let Some(t) = self.front().filter(|t| t.page().is_some() && host(&t.url) == name) else { return };
        if t.typed == Typed::Nothing {
            self.act(Action::Reload);
        } else {
            self.say_with("Reload the page to use this.".into(), "Reload", Ev::Do(Action::Reload));
        }
    }

    /// The menu of the button at the left end of the address bar. `permits` are known by now.
    pub(super) fn show_site_menu(&mut self, url: &str) {
        let name = host(url).to_string();
        let mut m = vec![Item::Off(clip(&name))];
        if url.starts_with("http") {
            m.push(Item::Off(if url.starts_with("https:") { "Secure connection" } else if web::at_home(url) { "On your own network" } else { "Not secure: others can read what you send" }.into()));
        }
        m.push(Item::Line);
        for (i, (kind, what)) in web::PERMITS.iter().enumerate() {
            let now = self.permits.iter().find(|p| p.kind == kind.0 && host(&p.site) == name).map(|p| p.allowed);
            if i >= 4 && now.is_none() {
                continue; // the rare ones only if this site has an answer
            }
            let choice = |state: Option<bool>, name: &str| Item::Tick(Ev::Site(url.into(), SiteDo::Permit(kind.0, state)), name.into(), state == now);
            let state = match now { None => "ask", Some(true) => "allowed", Some(false) => "blocked" };
            m.push(Item::More(format!("{what}: {state}"), vec![choice(None, "Ask"), choice(Some(true), "Allow"), Item::Do(Ev::Lend(url.into(), kind.0), "Allow for one hour".into()), choice(Some(false), "Block")]));
        }
        m.push(Item::Line);
        // some are kept as what is off, and shown as what is on. What few people change is under More, until it is changed
        let mut rest = vec![];
        for (word, text, off) in [(sites::NO_SCRIPTS, "Allow scripts", true), (sites::MUTED, "Allow sound", true), (sites::NO_PICTURES, "Show pictures", true), (sites::POPUPS, "Allow pop-ups", false), (sites::AWAKE, "Keep this site loaded", false), (sites::STAY, "Stay signed in when clearing", false), (sites::FORGET, "Forget this site when I close it", false), (sites::READER, "Open articles in reader view", false), (sites::PHONE, "Phone version of this site", false), (sites::CHROME, "Tell this site I use Chrome", false)] {
            let on = sites::with(|s| s.has(url, word));
            let list = if on || matches!(word, sites::MUTED | sites::POPUPS) { &mut m } else { &mut rest };
            list.push(Item::Tick(Ev::Site(name.clone(), SiteDo::Word(word, !on)), text.into(), on != off));
        }
        let dark = self.is_dark(url);
        m.push(Item::Tick(Ev::Site(url.into(), SiteDo::Dark), "Dark mode on this site".into(), dark));
        if !rest.is_empty() {
            m.push(Item::With(icons::DOTS, Item::More("More".into(), rest).into()));
        }
        let more = |what, text: &str| Item::Do(Ev::Site(url.into(), what), text.into());
        if url.starts_with("https:") && self.front().is_some_and(|t| t.url == url) {
            m.insert(2, Item::Do(Ev::Do(Action::Certificate), "Certificate...".into()));
        }
        m.extend([Item::Line, more(SiteDo::AskForget, "Delete this site's cookies..."), more(SiteDo::Shortcut, "Make a desktop shortcut"), Item::Do(Ev::Do(Action::Permissions), "All site permissions".into())]);
        if self.front().is_some_and(|t| t.url == url) { self.menu_under(Part::Site, false, m) } else { self.menu_at_row(m) }
    }

    /// A middle click on the shield: block or allow ads on this site, without its menu.
    pub(super) fn flip_shield(&mut self) {
        let Some(url) = self.front().filter(|t| t.is_site()).map(|t| t.url.clone()) else { return };
        if shield::with(|s| s.state(&url)) == shield::State::OffEverywhere {
            return self.say_with("Blocking is off in Settings.".into(), "Switch on", Ev::Do(Action::Set(Setting::Ads, 1)));
        }
        self.handle(Ev::Site(url, SiteDo::Ads));
    }

    pub(super) fn shield_menu(&mut self) {
        let Some(t) = self.front().filter(|t| t.is_site()) else { return };
        let (url, n) = (t.url.clone(), shield::with(|s| s.blocked(t.id)));
        let (state, hidden) = shield::with(|s| (s.state(&url), s.hidden(&url).len()));
        let mut m = vec![Item::Off(match (state, n) {
            (shield::State::Loading, _) => "The lists are being loaded".into(),
            (shield::State::OffEverywhere, _) => "Blocking is off in Settings".into(),
            (shield::State::OffHere, _) => format!("Ads are allowed on {}", clip(host(&url))),
            (_, 0) => "Nothing blocked on this page".into(),
            _ => format!("{n} blocked on this page"),
        }), Item::Line];
        m.push(if state == shield::State::OffEverywhere {
            Item::Do(Ev::Do(Action::Set(Setting::Ads, 1)), "Switch blocking on".into())
        } else {
            Item::Tick(Ev::Site(url.clone(), SiteDo::Ads), "Block ads and trackers here".into(), state != shield::State::OffHere)
        });
        if state != shield::State::OffEverywhere {
            let id = t.id;
            m.push(Item::Tick(Ev::Do(Action::FreeTab), "Allow ads in this tab for now".into(), shield::with(|s| s.is_free(id))));
        }
        let who = shield::with(|s| s.who(t.id));
        if !who.is_empty() {
            let rest = who.len().saturating_sub(25);
            let mut list: Vec<Item> = who.into_iter().take(25).map(|(h, n)| Item::Off(format!("{}\t{n}", clip(&h)))).collect();
            if rest > 0 {
                list.push(Item::Off(format!("and {rest} more")));
            }
            m.push(Item::More("Who was blocked".into(), list));
        }
        m.push(Item::Off(format!("{} blocked in the last 7 days", pages::thousands(shield::with(|s| s.week())))));
        let cookies = self.on(Setting::Cookies);
        m.push(Item::Tick(Ev::Do(Action::Set(Setting::Cookies, !cookies as usize)), "Block cookie notices on all sites".into(), cookies));
        m.push(Item::Do(Ev::Do(Action::HidePart), "Block something on this page...".into()));
        if hidden > 0 {
            m.push(Item::Do(Ev::Site(url, SiteDo::Unhide), format!("Show blocked parts again ({hidden})")));
        }
        m.extend([Item::Line, Item::Do(Ev::FindSetting("Blocking"), "Blocking settings".into())]);
        self.menu_under(Part::Shield, true, m);
    }

    // ---- zoom ----

    /// The zoom that belongs to this address, in percent.
    pub(super) fn wanted_zoom(&self, url: &str) -> i32 {
        let own = sites::with(|s| STEPS.into_iter().find(|z| s.has(url, &zoom_word(*z))));
        own.unwrap_or((ZOOMS[self.setting(Setting::Zoom).min(ZOOMS.len() - 1)] * 100.).round() as i32)
    }

    fn keep_zoom(&self, url: &str, to: i32) {
        let site = host(url);
        sites::with(|s| STEPS.into_iter().filter(|z| s.has(url, &zoom_word(*z))).collect::<Vec<_>>().into_iter().for_each(|z| s.set(site, &zoom_word(z), false)));
        if to != self.wanted_zoom(url) {
            sites::with(|s| s.set(site, &zoom_word(to), true));
        }
    }

    /// The engine reports a zoom: ours, or the user's with Ctrl and the wheel.
    pub(super) fn zoomed(&mut self, id: u32, z: f64) {
        let front = self.is_active(id);
        let Some(t) = self.tab(id) else { return };
        t.zoom = z;
        let (url, loading, site) = (t.url.clone(), t.loading, t.is_site());
        let to = (z * 100.).round() as i32;
        if front && site && !loading && STEPS.contains(&to) && to != self.wanted_zoom(&url) {
            self.keep_zoom(&url, to);
        }
        if front {
            self.layout(); // the number comes or goes in the address bar
        }
    }

    pub(super) fn step_zoom(&mut self, a: Action) {
        let Some(t) = self.front() else { return };
        let (id, url, now) = (t.id, t.url.clone(), (t.zoom * 100.).round() as i32);
        let to = match a {
            Action::ZoomReset => (ZOOMS[self.setting(Setting::Zoom).min(ZOOMS.len() - 1)] * 100.).round() as i32,
            _ => next_step(now, a == Action::ZoomIn),
        };
        self.keep_zoom(&url, to);
        let ids: Vec<u32> = self.tabs.iter().filter(|t| t.id == id || host(&t.url) == host(&url)).map(|t| t.id).collect();
        ids.into_iter().for_each(|id| self.fit_site(id));
    }

    /// Bring a page in line with what was chosen for its site.
    pub(super) fn fit_site(&mut self, id: u32) {
        let Some(t) = self.tabs.iter().find(|t| t.id == id) else { return };
        let (url, silent) = (t.url.clone(), sites::with(|s| s.has(&t.url, sites::MUTED)));
        let zoom = if t.is_site() || t.ahead.is_some() { self.wanted_zoom(&url) as f64 / 100. } else { 1. };
        let Some(t) = self.tab(id) else { return };
        let changed = std::mem::replace(&mut t.site_muted, silent) != silent;
        if let Some(p) = t.page() {
            p.backdrop();
            if (t.zoom - zoom).abs() > 0.004 {
                p.zoom(zoom);
                t.zoom = zoom; // the engine says so too, but not while a menu is open
            }
        }
        if changed {
            self.apply_sound(id);
        }
    }

    // ---- loading ----

    /// The page asked for an address that we have a better one for.
    pub(super) fn go_instead(&mut self, id: u32, from: String, to: String) {
        let Some(t) = self.tab(id) else { return };
        if web::secure(&from).is_some() && to.starts_with("https:") {
            t.insecure = Some(from);
        }
        if let Some(p) = t.page() {
            p.open(&to);
        }
    }

    pub(super) fn load_failed(&mut self, id: u32, code: i32) {
        let front = self.is_active(id);
        self.stay_for_nothing(id);
        if code == 0 && front {
            self.look_alike(id);
            let file = self.tab(id).map(|t| t.url.clone()).filter(|u| self.has_copy(u)).map(|u| self.copy_file(&u));
            if let Some(file) = file {
                self.say_with("You kept a copy of this page.".into(), "Open it", Ev::OpenAt(store::file_url(&file.to_string_lossy()), How::Here));
            }
        }
        let Some(t) = self.tab(id) else { return };
        if let Some(url) = t.insecure.clone().filter(|u| code == 0 && host(u) == host(&t.url)) {
            let name = host(&url).to_string();
            if front {
                ask(Ask::Confirm {
                    main: format!("{name} has no secure connection"), more: "Others on the network can read what you send there and change what you see.".into(), yes: "Open anyway", no: "Stay",
                    then: Ev::Site(name, SiteDo::Word(sites::HTTP, true)), other: None,
                });
            }
        } else if front && (code == 404 || code == 410) {
            self.say_with("This page doesn't exist any more.".into(), "Find an old copy", Ev::Do(Action::Archive));
        }
    }

    // ---- tools ----

    pub(super) fn use_tool(&mut self, a: Action) {
        let th = self.theme;
        let keep = self.reader_choice();
        let Some(t) = self.tabs.get_mut(self.active) else { return };
        let (tool, js) = match a {
            Action::Reader => (Tool::Reader, tools::reader(&css(th.page), &css(th.text), &css(th.accent_text), keep, false)),
            Action::ReadAloud => (Tool::Aloud, tools::read_aloud(None, keep)),
            Action::Pip => (Tool::Pip, tools::pip()),
            Action::Seek(by) => (Tool::Seek, tools::seek(by)),
            Action::PickColour => (Tool::Colour, tools::colour()),
            Action::ShotPart => (Tool::Area(false), tools::area("Draw a box around what you want. Esc: stop")),
            Action::ReadPart => (Tool::Area(true), tools::area("Draw a box around the text to copy. Esc: stop")),
            Action::AllowCopy => (Tool::AllowCopy, tools::allow_copy()),
            Action::Unstick => (Tool::Unstick, tools::unstick()),
            Action::PageInfo => (Tool::Info, tools::page_info()),
            Action::HidePart => {
                t.picking = true;
                (Tool::Pick, tools::picker())
            }
            Action::Speed(by) => {
                t.speed = (t.speed + by as f64 * 0.05).clamp(0.25, 4.);
                (Tool::Speed, tools::video_speed(t.speed))
            }
            _ => return,
        };
        if let Some(p) = t.page() {
            p.ask(t.id, tool, &js);
        }
    }

    fn reader_choice(&self) -> [u32; 8] {
        tools::reader_options(self.store.text("reader")).unwrap_or([19, 0, 0, 0, 0, 0, 100, 0])
    }

    /// What a tool said. It may come from the page itself, so it is only ever shown.
    pub(super) fn tool_answer(&mut self, id: u32, tool: Tool, v: serde_json::Value) {
        if tool == Tool::Sample {
            return self.live_sample(id, &v);
        }
        if !self.is_active(id) {
            return;
        }
        if tool == Tool::Offers {
            let offers = (v[0] == true, v[1] == true);
            if let Some(t) = self.tab(id).filter(|t| t.offers != offers) {
                t.offers = offers;
                self.layout();
            }
            if offers.0 && self.front().is_some_and(|t| sites::with(|s| s.has(&t.url, sites::READER))) {
                let (th, keep) = (self.theme, self.reader_choice());
                if let Some(p) = self.front().and_then(|t| t.page()) {
                    p.ask(id, Tool::Quiet, &tools::reader(&css(th.page), &css(th.text), &css(th.accent_text), keep, true));
                }
            }
            return;
        }
        let word = v.as_str().unwrap_or("");
        if tool == Tool::Search {
            return self.found_search(id, word);
        }
        if let Tool::Area(read) = tool {
            return self.part_drawn(read, &v);
        }
        if tool == Tool::Colour && word.len() == 7 && word.starts_with('#') && word[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
            self.handle(Ev::Copy(word.into(), "Colour copied"));
            return self.say(format!("Copied the colour {word}."));
        }
        let text = match (tool, word) {
            (Tool::Colour, "none") => "This works only on pages with a secure address.".into(),
            (Tool::Seek, "none") | (Tool::Play, "none") => "Nothing to play on this page.".into(),
            (Tool::Seek, "live") => "This video is live, so it has no end.".into(),
            (Tool::Reader, "none") => "No article found on this page.".into(),
            (Tool::Reader, "on") => "Reader view. Press F9 to leave it.".into(),
            (Tool::Aloud, "none") => "Nothing to read on this page.".into(),
            (Tool::Aloud, "on") => "Reading. Press Ctrl+Shift+U to stop.".into(),
            (Tool::Pip, "none") => "No video on this page.".into(),
            (Tool::Speed, "none") => "No video on this page.".into(),
            (Tool::Speed, _) => match v.as_f64() {
                Some(s) => format!("Speed {:.0}%.", s * 100.),
                None => return,
            },
            (Tool::AllowCopy, _) => "You can copy and right-click here now.".into(),
            (Tool::Unstick, _) => match v.as_u64().unwrap_or(0) {
                0 => "No floating bars found.".into(),
                n => format!("Removed {}. Reload to bring them back.", many(n as usize, "floating part")),
            },
            (Tool::Pick, _) => "Click what you want to hide. Esc stops.".into(),
            (Tool::Info, _) => {
                let s = |k: &str| clip(v[k].as_str().unwrap_or(""));
                let n = |k: &str| pages::thousands(v[k].as_u64().unwrap_or(0));
                let words = v["words"].as_u64().unwrap_or(0);
                let mut lines = vec![s("address"), format!("{} words, about {} to read", n("words"), many((words / 230).max(1) as usize, "minute")), format!("{} pictures, {} links", n("images"), n("links"))];
                for (k, name) in [("modified", "Changed"), ("language", "Language"), ("description", "About")] {
                    if !s(k).is_empty() {
                        lines.push(format!("{name}: {}", s(k)));
                    }
                }
                return ask(Ask::Confirm { main: s("title"), more: lines.join("\n"), yes: "Copy address", no: "Close", then: Ev::Do(Action::CopyClean), other: None });
            }
            _ => return,
        };
        self.say(text);
    }

    /// The user clicked something to hide. Any page can say so, so it only counts while they are choosing.
    pub(super) fn hide_part(&mut self, id: u32, from: &str, part: &str) {
        let Some(t) = self.tab(id).filter(|t| t.picking && host(&t.url) == host(from)) else { return };
        t.picking = false;
        let url = t.url.clone();
        if shield::with(|s| s.hide(&url, part)) {
            self.say_with(format!("Hidden on {}.", host(&url)), "Undo", Ev::Site(url, SiteDo::UndoHide));
        }
    }

    /// A page put something on the clipboard by itself.
    pub(super) fn check_clipboard(&mut self, id: u32) {
        if !self.on(Setting::Guard) || !self.in_view(id) {
            return;
        }
        if let Some(text) = system::pasted(self.hwnd).filter(|t| is_trap(t)) {
            system::clear_clipboard(self.hwnd);
            self.say_with("This page copied a Windows command, so it was removed. Never paste one a website asks for.".into(), "Put back", Ev::Copy(text, "Copied"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_steps() {
        assert_eq!((next_step(100, true), next_step(100, false), next_step(103, true), next_step(500, true), next_step(25, false)), (110, 90, 110, 500, 25));
        assert!(ZOOMS.iter().all(|z| STEPS.contains(&((z * 100.).round() as i32))));
    }

    #[test]
    fn origins() {
        assert_eq!(origin("https://a.com:8080/x?y"), "https://a.com:8080");
        assert_eq!(origin("http://u:p@a.com/x"), "http://a.com");
        assert_eq!(origin("a.com"), "https://a.com");
    }

    #[test]
    fn traps() {
        assert!(is_trap("cmd /c start https://example.com"));
        assert!(!is_trap("npm install react") && !is_trap("I like PowerShell") && !is_trap("https://example.com"));
    }
}
