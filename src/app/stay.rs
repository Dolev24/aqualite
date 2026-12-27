//! While a new tab in front has nothing to show, the page it came from stays in view, and answers to nothing.
//! Chromium does the same when a tab goes to another page. Between tabs it shows an empty page instead, as Brave does.
use super::*;

/// From the click on. A website that takes longer gets the colour of the window.
const LIMIT: u32 = 5_000;
/// A page that is there draws within this, or has nothing to draw.
const LAST: u32 = 150;

pub(super) struct Stay { new: u32, old: u32, since: Instant }

impl Stay {
    pub(super) fn is_for(&self, id: u32) -> bool {
        self.new == id
    }
}

impl App {
    /// Go to a tab that was just made.
    pub(super) fn select_new(&mut self, id: u32) {
        let old = self.stay.as_ref().map(|s| s.old).or(self.front().map(|t| t.id));
        let shows = |t: &Tab| t.kind == Kind::Web && t.page().is_some_and(Page::is_there);
        let empty = |t: &Tab| t.kind == Kind::Web && !t.page().is_some_and(Page::is_drawn);
        let old = old.filter(|old| self.tabs.iter().any(|t| t.id == *old && shows(t)) && self.tabs.iter().any(|t| t.id == id && empty(t)));
        self.end_stay();
        if let Some(old) = old {
            self.stay = Some(Stay { new: id, old, since: Instant::now() });
            unsafe {
                SetTimer(Some(self.hwnd), TIMER_STAY, LIMIT, None);
                let _ = SetFocus(Some(self.hwnd)); // what is typed now isn't for the old page
            }
            self.deaf(old, true);
        }
        self.select_id(id);
    }

    fn deaf(&self, id: u32, on: bool) {
        if let Some(p) = self.tabs.iter().find(|t| t.id == id).and_then(Tab::page) {
            p.command("Input.setIgnoreInputEvents", &format!(r#"{{"ignore":{on}}}"#));
        }
    }

    pub(super) fn stays(&self) -> bool {
        self.stay.as_ref().is_some_and(|s| self.is_active(s.new))
    }

    /// Which tab's page is in view instead of the front one's. Ends when one of the two is gone, or the user went elsewhere.
    pub(super) fn staying(&mut self) -> Option<usize> {
        let (new, old) = self.stay.as_ref().map(|s| (s.new, s.old))?;
        let at = self.place(old).filter(|i| self.tabs[*i].page().is_some() && self.is_active(new) && !self.shows_list());
        if at.is_none() {
            self.end_stay();
        }
        at
    }

    /// The window has to be laid out after this.
    pub(super) fn end_stay(&mut self) {
        if let Some(s) = self.stay.take() {
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_STAY) };
            self.deaf(s.old, false);
            if unsafe { GetFocus() } != self.edit {
                self.show_address();
            }
        }
    }

    /// This one starts loading, maybe once more, or has finished. True when it is waited for.
    pub(super) fn stay_on(&self, id: u32, loading: bool) -> bool {
        let Some(s) = self.stay.as_ref().filter(|s| s.new == id) else { return false };
        let left = LIMIT.saturating_sub(s.since.elapsed().as_millis() as u32);
        unsafe { SetTimer(Some(self.hwnd), TIMER_STAY, if loading { left } else { left.min(LAST) }, None) };
        true
    }

    /// Time is up.
    pub(super) fn stay_over(&mut self) {
        let done = self.stay.as_ref().map(|s| s.new).filter(|id| self.tab(*id).is_some_and(|t| !t.loading && t.page().is_some_and(|p| !p.is_blank())));
        if let Some(id) = done {
            return self.drawn(id); // which ends it
        }
        self.end_stay();
        self.layout();
    }

    /// The answer was that there is no page. One that says what went wrong is still drawn.
    pub(super) fn stay_for_nothing(&mut self, id: u32) {
        if self.stay.as_ref().is_some_and(|s| s.new == id) && self.tab(id).and_then(|t| t.page()).is_some_and(Page::is_blank) {
            self.end_stay();
            self.layout();
        }
    }

    /// Show the page of this tab, whatever it is.
    pub(super) fn show_now(&mut self, id: u32) {
        if self.stay.as_ref().is_some_and(|s| s.new == id) {
            self.end_stay();
        }
        if let Some(p) = self.tab(id).and_then(|t| t.page()) {
            p.arrive();
        }
        self.layout();
    }

    /// What a tab came for was a file: back to the page with the link. It closes when the file is there.
    pub(super) fn stay_for_file(&mut self, id: u32) {
        if let Some(old) = self.stay.as_ref().filter(|s| s.new == id && self.is_active(id)).map(|s| s.old) {
            self.select_id(old);
        }
    }
}
