//! A head start: a site the user knows loads while its address is still being typed, or while the
//! mouse is on its tile or bookmark — both in an empty tab and over a live web tab (via a single
//! transient off-screen `Scout` page that is adopted on click/Enter or dropped immediately if unused).
//! With the first letter on an empty tab the engine itself starts on an empty page (`Tab::ahead` = "").
use super::{pages::Act, *};

/// Short settle timers so fast typing and bookmark hovers start preloading promptly without thrashing.
const SETTLE_HOVER: u32 = 40;
const SETTLE_TYPE: u32 = 65;
const SETTLE_DROP: u32 = 120;
/// Nobody came for it: the page goes again.
const KEEP: u32 = 15_000;
/// Transient scout over a live web tab is released sooner so resting memory stays untouched.
const KEEP_SCOUT: u32 = 10_000;

/// One transient off-screen page preloading a bookmark or typed site while a web tab is active.
pub(super) struct Scout {
    pub id: u32,
    /// Originally requested address (used for matching even if the site redirects `url`).
    pub target: String,
    pub url: String,
    pub view: View,
    pub loading: bool,
    pub visited: bool,
    pub can_back: bool,
    pub can_forward: bool,
    pub zoom: f64,
    pub title: String,
    pub icon: HICON,
    pub jar: u8,
}

impl Scout {
    pub(super) fn page(&self) -> Option<&Page> {
        if let View::Live(p) = &self.view { Some(p) } else { None }
    }

    pub(super) fn close(mut self) {
        if let View::Live(p) = std::mem::replace(&mut self.view, View::None) {
            p.close();
        }
        shield::with(|s| s.forget(self.id));
        let _ = unsafe { DestroyIcon(std::mem::take(&mut self.icon)) };
    }
}

/// Whether two addresses point to the same target (ignoring trailing `/` and `www.` host prefix).
pub(super) fn same_target(a: &str, b: &str) -> bool {
    fn parts(u: &str) -> (&str, &str, &str) {
        let (scheme, rest) = u.split_once("://").unwrap_or(("", u));
        let (site, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        (scheme, site.strip_prefix("www.").unwrap_or(site), path.trim_end_matches('/'))
    }
    let (a, b) = (parts(a), parts(b));
    a.0.eq_ignore_ascii_case(b.0) && a.1.eq_ignore_ascii_case(b.1) && a.2 == b.2
}

impl App {
    pub(super) fn is_ahead(&self, id: u32) -> bool {
        self.scout.as_ref().is_some_and(|s| s.id == id) || self.tabs.iter().any(|t| t.id == id && t.ahead.is_some())
    }

    /// The page in this tab, or the one that loads ahead, has something to show.
    pub(super) fn drawn(&mut self, id: u32) {
        if let Some(p) = self.scout.as_ref().filter(|s| s.id == id).and_then(Scout::page) {
            p.drawn();
        } else {
            self.arrived(id, Page::drawn);
        }
    }

    /// The page in this tab can be shown, if `how` says that it couldn't before.
    pub(super) fn arrived(&mut self, id: u32, how: fn(&Page) -> bool) {
        if self.tab(id).and_then(|t| t.page()).is_some_and(how) && self.in_view(id) {
            if self.is_active(id) && unsafe { GetFocus() } != self.edit {
                self.show_address(); // of what is really there
            }
            self.layout();
        }
    }

    /// Off-screen full-size viewport where `Scout` renders so layout and paints finish before click.
    pub(super) fn scout_rect(&self) -> Option<RECT> {
        if self.minimised() {
            return None;
        }
        let area = self.content();
        Some(RECT { left: area.left - area.right - 8, right: -8, ..area })
    }

    /// What is being typed or pointed at, when that is a site to load now, and whether it comes from hover.
    fn wanted(&self) -> Option<(String, bool)> {
        let t = self.front()?;
        if self.store.private || self.bare || !self.on(Setting::Ahead) {
            return None;
        }
        let home_free = t.kind == Kind::Home && (t.ahead.is_some() || matches!(t.view, View::None));
        let web_ready = t.kind == Kind::Web && t.page().is_some() && !t.closing && t.typed == Typed::Nothing && !self.downloads_in(t.id);
        if !home_free && !web_ready {
            return None;
        }
        let focused = unsafe { GetFocus() } == self.edit;
        let typed = self.typed_address().filter(|_| focused && (t.kind == Kind::Home || self.typing()));
        let (url, enough, hover) = match self.selected_drop().map(|i| &self.drops[i].act) {
            Some(Act::Open(url)) => (url.clone(), 1, true),
            Some(_) => return None,
            None if typed.is_some() => (typed?, if self.filled_in() { store::OFTEN } else { 1 }, false),
            None => (self.aim.clone()?, 1, true),
        };
        let (url, times) = self.store.known(&url);
        if times < enough {
            return None;
        }
        if t.kind == Kind::Web && same_target(&url, &t.url) {
            return None;
        }
        // a container needs a page made for it (or the tab's own container)
        let jar_ok = if t.kind == Kind::Web { self.jar_for(&url).is_none_or(|j| j == t.jar) } else { self.jar_for(&url).is_none() };
        jar_ok.then_some((url, hover))
    }

    /// Whether the user is typing something to open here.
    fn typing_place(&self) -> bool {
        let text = window_text(self.edit);
        !self.bare && unsafe { GetFocus() } == self.edit && !text.trim().is_empty() && !text.trim_start().starts_with('>')
    }

    /// Start the engine now if no page runs: that takes longer than typing the rest.
    pub(super) fn warm_up(&mut self) {
        if self.typing_place() {
            self.warm_up_if_idle();
        }
    }

    fn warm_up_if_idle(&mut self) {
        let runs = |a: &App| !matches!(a.panel, View::None) || a.scout.is_some() || a.tabs.iter().any(|t| !matches!(t.view, View::None));
        if self.front().is_none_or(|t| t.kind != Kind::Home) || !self.engine_fault.is_empty() || self.bare || runs(self) || frames::find(|_, a| runs(a).then_some(())).is_some() {
            return;
        }
        let t = &mut self.tabs[self.active];
        t.ahead = Some(String::new());
        let id = t.id;
        self.start_page(id, None);
        unsafe { SetTimer(Some(self.hwnd), TIMER_AHEAD, KEEP, None) };
    }

    /// Whether the end of the address is only a guess, see `autocomplete`.
    fn filled_in(&self) -> bool {
        let sel = unsafe { SendMessageW(self.edit, EM_GETSEL, None, None) }.0 as usize;
        sel & 0xffff < sel >> 16
    }

    pub(super) fn aim_at(&mut self, url: Option<String>) {
        if self.aim != url {
            self.aim = url;
            if self.aim.is_some() && self.front().is_some_and(|t| t.kind == Kind::Home) && self.wanted().is_some() {
                self.warm_up_if_idle();
            }
            self.soon_ahead();
        }
    }

    /// On mouse-down over a bookmark or Home tile: start preloading immediately without waiting for mouse-up.
    pub(super) fn rush_ahead(&mut self, url: &str) {
        self.aim = Some(url.to_string());
        let Some((want, _)) = self.wanted() else { return };
        let already = self.scout.as_ref().is_some_and(|s| same_target(&s.target, &want))
            || self.front().and_then(|t| t.ahead.as_deref()).is_some_and(|a| !a.is_empty() && same_target(a, &want));
        if !already {
            self.look_ahead();
        }
    }

    /// After each change of what is typed or pointed at.
    pub(super) fn soon_ahead(&self) {
        let wanted = self.wanted();
        let want = wanted.as_ref().map(|w| w.0.as_str());
        let home_has = self.front().and_then(|t| t.ahead.as_deref());
        let scout_has = self.scout.as_ref().map(|s| s.target.as_str());
        let has_any = home_has.is_some() || scout_has.is_some();
        if want.is_none() && !has_any {
            self.ahead_want.replace(None);
            return;
        }
        let matches_live = match (want, home_has, scout_has) {
            (Some(w), Some(h), _) if !h.is_empty() => same_target(w, h),
            (Some(w), _, Some(s)) => same_target(w, s),
            _ => false,
        };
        if matches_live {
            self.ahead_want.replace(want.map(String::from));
            let keep = if scout_has.is_some() { KEEP_SCOUT } else { KEEP };
            unsafe { SetTimer(Some(self.hwnd), TIMER_AHEAD, keep, None) };
            return;
        }
        if want.is_none() && home_has.is_some_and(str::is_empty) && self.typing_place() {
            self.ahead_want.replace(None);
            unsafe { SetTimer(Some(self.hwnd), TIMER_AHEAD, KEEP, None) };
            return;
        }
        // Keep the running settle timer when keystrokes continue confirming the same target!
        if let Some(w) = want && self.ahead_want.borrow().as_deref().is_some_and(|prev| same_target(prev, w)) {
            return;
        }
        self.ahead_want.replace(want.map(String::from));
        let delay = match wanted {
            Some((_, true)) => SETTLE_HOVER,
            Some((_, false)) => SETTLE_TYPE,
            None => SETTLE_DROP,
        };
        unsafe { SetTimer(Some(self.hwnd), TIMER_AHEAD, delay, None) };
    }

    pub(super) fn look_ahead(&mut self) {
        let want = self.wanted().map(|w| w.0);
        if self.front().is_some_and(|t| t.kind == Kind::Web && t.page().is_some()) {
            let had = self.scout.as_ref().map(|s| s.target.clone());
            self.drop_ahead();
            let Some(url) = want.filter(|w| !had.as_deref().is_some_and(|h| same_target(w, h))) else { return };
            let (id, jar) = (next_id(), self.tabs[self.active].jar);
            self.ahead_want.replace(Some(url.clone()));
            self.scout = Some(Scout {
                id, target: url.clone(), url, view: View::Starting(None), loading: true, visited: false,
                can_back: false, can_forward: false, zoom: 1., title: String::new(), icon: HICON::default(), jar,
            });
            self.launch(id);
            unsafe { SetTimer(Some(self.hwnd), TIMER_AHEAD, KEEP_SCOUT, None) };
            return;
        }
        self.drop_scout();
        let has = self.front().and_then(|t| t.ahead.clone());
        let blank = has.as_ref().is_some_and(|h| h.is_empty());
        if !blank || want.is_none() {
            self.drop_ahead();
        }
        if want.is_none() && has.is_some() && !blank {
            return self.warm_up(); // the user types on, to another address
        }
        let Some(url) = want.filter(|w| !has.as_deref().is_some_and(|h| !h.is_empty() && same_target(w, h))) else { return };
        self.ahead_want.replace(Some(url.clone()));
        let t = &mut self.tabs[self.active];
        (t.url, t.ahead) = (url.clone(), Some(url.clone()));
        let id = t.id;
        match &t.view {
            View::Live(p) => {
                p.backdrop_for(&url);
                p.open(&url);
            }
            View::Starting(_) => {} // opens it once it is up
            View::None => self.start_page(id, None),
        }
        unsafe { SetTimer(Some(self.hwnd), TIMER_AHEAD, KEEP, None) };
    }

    pub(super) fn drop_scout(&mut self) {
        if let Some(scout) = self.scout.take() {
            scout.close();
        }
    }

    pub(super) fn drop_ahead(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_AHEAD) };
        self.ahead_want.replace(None);
        self.drop_scout();
        for t in self.tabs.iter_mut().filter(|t| t.ahead.is_some()) {
            drop(t.drop_page());
            (t.url, t.title, t.visited) = Default::default();
            let _ = unsafe { DestroyIcon(std::mem::take(&mut t.icon)) };
        }
    }

    /// Take a preloaded `Scout` for a newly opened tab (e.g. middle-click or Ctrl+click on a hovered bookmark).
    pub(super) fn take_scout_for_tab(&mut self, url: &str, jar: u8) -> Option<Scout> {
        let fits = self.scout.as_ref().is_some_and(|s| s.jar == jar && same_target(&s.target, url));
        if !fits {
            self.drop_scout();
            return None;
        }
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_AHEAD) };
        self.ahead_want.replace(None);
        self.scout.take()
    }

    /// A tab takes the page of the `Scout`, whose id comes with it: everything that knew the tab by its old one follows.
    pub(super) fn rename_tab(&mut self, old: u32, new: u32) {
        self.tabs.iter_mut().filter(|t| t.id == old).for_each(|t| t.id = new);
        self.tabs.iter_mut().filter(|t| t.opener == old).for_each(|t| t.opener = new);
        self.picked.iter_mut().filter(|id| **id == old).for_each(|id| *id = new);
        if let Some(pair) = &mut self.pair {
            pair.ids.iter_mut().filter(|id| **id == old).for_each(|id| *id = new);
        }
        for known in [&mut self.dock, &mut self.cross] {
            known.iter_mut().filter(|id| **id == old).for_each(|id| *id = new);
        }
        self.offered.take_if(|o| o.0 == old);
        if let Some(Part::Tab(id) | Part::CloseTab(id) | Part::Mute(id)) = &mut self.focus && *id == old as usize {
            *id = new as usize;
        }
        if let Some(s) = &mut self.slide {
            s.rename(old, new);
        }
    }

    /// The user goes to `url`. True when it was loading already; what loads for nothing goes.
    pub(super) fn take_ahead(&mut self, url: &str) -> bool {
        // an empty one takes any address, unless that needs a page with other cookies
        let jar = self.jar_for(url);
        if let Some(t) = self.tabs.get_mut(self.active).filter(|t| t.ahead.as_ref().is_some_and(|a| a.is_empty()) && jar.is_none_or(|j| j == t.jar)) {
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_AHEAD) };
            self.ahead_want.replace(None);
            (t.url, t.title, t.ahead) = Default::default();
            if let Some(p) = t.page() {
                p.backdrop_for(url);
            }
            let id = t.id;
            self.apply_sound(id);
            return false; // `open` finds the page there
        }
        // Adopt a live Scout over an active web tab: if still Starting, direct Navigate on the live tab is faster.
        let can_adopt_scout = self.tabs.get(self.active).is_some_and(|t| {
            t.kind == Kind::Web && !t.closing && t.typed == Typed::Nothing && !self.downloads_in(t.id)
                && jar.is_none_or(|j| j == t.jar)
                && self.scout.as_ref().is_some_and(|s| s.jar == t.jar && matches!(s.view, View::Live(_)) && same_target(&s.target, url))
        });
        if can_adopt_scout && let Some(scout) = self.scout.take() {
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_AHEAD) };
            self.ahead_want.replace(None);
            let old_id = self.tabs[self.active].id;
            let new_id = scout.id;
            let visited = scout.visited;
            {
                let t = &mut self.tabs[self.active];
                t.leave(&scout.url);
                drop(t.drop_page());
                t.view = scout.view;
                t.url = scout.url;
                t.title = scout.title;
                t.loading = scout.loading;
                t.can_back = scout.can_back;
                t.can_forward = scout.can_forward;
                t.zoom = scout.zoom;
                (t.insecure, t.waiting, t.live, t.original, t.offers) = (None, false, None, None, (false, false));
                t.visited.clear();
                let old_icon = std::mem::replace(&mut t.icon, scout.icon);
                let _ = unsafe { DestroyIcon(old_icon) };
            }
            self.rename_tab(old_id, new_id);
            self.fit_site(new_id);
            self.apply_sound(new_id);
            if visited {
                self.handle(Ev::Visited(new_id));
            }
            return true;
        }
        let same = |t: &&mut Tab| t.ahead.as_ref().is_some_and(|a| !a.is_empty() && same_target(a, url));
        let Some(t) = self.tabs.get_mut(self.active).filter(same) else {
            self.drop_ahead();
            return false;
        };
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_AHEAD) };
        self.ahead_want.replace(None);
        (t.kind, t.ahead) = (Kind::Web, None);
        // an empty tab can have a way back
        let to = std::mem::take(&mut t.url);
        t.leave(&to);
        t.url = to;
        let (id, there) = (t.id, !t.loading);
        self.apply_sound(id);
        if there {
            self.handle(Ev::Visited(id));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_matching() {
        assert!(same_target("https://www.reddit.com/", "https://reddit.com"));
        assert!(same_target("https://youtube.com/", "https://www.youtube.com"));
        assert!(same_target("https://X.COM", "https://x.com/"));
        assert!(same_target("https://www.twitch.tv/directory", "https://twitch.tv/directory/"));
        assert!(!same_target("https://www.youtube.com/", "https://www.youtube.com/watch?v=1"));
        assert!(!same_target("http://x.com/", "https://x.com/"));
    }
}
