//! A head start: a site the user knows loads while its address is still being typed in an empty
//! tab, or while the mouse is on its tile or bookmark there. The page is out of sight and silent until then.
//! With the first letter the engine itself starts, on an empty page: `Tab::ahead` has no address then.
use super::{pages::Act, *};

/// Between the last letter and the start, so that not every letter starts a page, nor every tile the mouse passes.
const SETTLE: u32 = 120;
/// Nobody came for it: the page goes again.
const KEEP: u32 = 15_000;

impl App {
    pub(super) fn is_ahead(&self, id: u32) -> bool {
        self.tabs.iter().any(|t| t.id == id && t.ahead.is_some())
    }

    /// What is being typed or pointed at, when that is a site to load now.
    fn wanted(&self) -> Option<String> {
        let t = self.front()?;
        let free = t.kind == Kind::Home && (t.ahead.is_some() || matches!(t.view, View::None));
        if !free || self.store.private || self.bare || !self.on(Setting::Ahead) {
            return None;
        }
        let typed = self.typed_address().filter(|_| unsafe { GetFocus() } == self.edit);
        let (url, enough) = match self.selected_drop().map(|i| &self.drops[i].act) {
            Some(Act::Open(url)) => (url.clone(), 1),
            Some(_) => return None,
            None if typed.is_some() => (typed?, if self.filled_in() { store::OFTEN } else { 1 }),
            None => (self.aim.clone()?, 1),
        };
        let (url, times) = self.store.known(&url);
        // a container needs a page made for it
        (times >= enough && self.jar_for(&url).is_none()).then_some(url)
    }

    /// Whether the user is typing something to open here.
    fn typing_place(&self) -> bool {
        let text = window_text(self.edit);
        !self.bare && unsafe { GetFocus() } == self.edit && !text.trim().is_empty() && !text.trim_start().starts_with('>')
    }

    /// Start the engine now if no page runs: that takes longer than typing the rest.
    pub(super) fn warm_up(&mut self) {
        let runs = |a: &App| !matches!(a.panel, View::None) || a.tabs.iter().any(|t| !matches!(t.view, View::None));
        if self.front().is_none_or(|t| t.kind != Kind::Home) || !self.engine_fault.is_empty() || !self.typing_place() || runs(self) || frames::find(|_, a| runs(a).then_some(())).is_some() {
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
            self.soon_ahead();
        }
    }

    /// After each change of what is typed.
    pub(super) fn soon_ahead(&self) {
        let (want, has) = (self.wanted(), self.front().and_then(|t| t.ahead.clone()));
        if want.is_some() || has.is_some() {
            let stays = want == has || want.is_none() && has.is_some_and(|h| h.is_empty()) && self.typing_place();
            unsafe { SetTimer(Some(self.hwnd), TIMER_AHEAD, if stays { KEEP } else { SETTLE }, None) };
        }
    }

    pub(super) fn look_ahead(&mut self) {
        let (want, has) = (self.wanted(), self.front().and_then(|t| t.ahead.clone()));
        let blank = has.as_ref().is_some_and(|h| h.is_empty());
        if !blank || want.is_none() {
            self.drop_ahead();
        }
        if want.is_none() && has.is_some() && !blank {
            return self.warm_up(); // the user types on, to another address
        }
        let Some(url) = want.filter(|w| Some(w) != has.as_ref()) else { return };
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

    pub(super) fn drop_ahead(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_AHEAD) };
        for t in self.tabs.iter_mut().filter(|t| t.ahead.is_some()) {
            drop(t.drop_page());
            (t.url, t.title, t.visited) = Default::default();
            let _ = unsafe { DestroyIcon(std::mem::take(&mut t.icon)) };
        }
    }

    /// The user goes to `url`. True when it was loading already; what loads for nothing goes.
    pub(super) fn take_ahead(&mut self, url: &str) -> bool {
        // an empty one takes any address, unless that needs a page with other cookies
        let jar = self.jar_for(url);
        if let Some(t) = self.tabs.get_mut(self.active).filter(|t| t.ahead.as_ref().is_some_and(|a| a.is_empty()) && jar.is_none_or(|j| j == t.jar)) {
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_AHEAD) };
            (t.url, t.title, t.ahead) = Default::default();
            if let Some(p) = t.page() {
                p.backdrop_for(url);
            }
            let id = t.id;
            self.apply_sound(id);
            return false; // `open` finds the page there
        }
        let same = |t: &&mut Tab| t.ahead.as_ref().is_some_and(|a| a.trim_end_matches('/') == url.trim_end_matches('/'));
        let Some(t) = self.tabs.get_mut(self.active).filter(same) else {
            self.drop_ahead();
            return false;
        };
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_AHEAD) };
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
