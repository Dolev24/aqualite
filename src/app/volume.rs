//! Volume of each tab, and the small pop-up under the speaker button to set it in: the open tab, and all others below
//! it on request.
use super::{draw::{fill, fill_round, ring}, icons::Icon, *};
use crate::{frames::{push_to, top}, sound::{Meter, name_sessions, shown}};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};

pub enum Input {
    Open,
    Playing(u32, bool),
    /// Whether everything a tab plays refuses to go above 100%.
    Limited(u32, bool),
    /// For a tab in any window, from the pop-up.
    Set(u32, Change),
    /// The same while its slider is held: the page hears of it a moment later, with `Set`.
    Slide(u32, i32),
    /// Another window changed a volume.
    Changed,
    Tick,
    Key(VIRTUAL_KEY),
    Click(POINT),
    Drag(i32),
    Drop,
    /// The mouse is on this row.
    Over(usize),
    /// How far, and where on the screen unless it is the pop-up's.
    Wheel(i32, Option<POINT>),
    Close,
}

#[derive(Clone, Copy)]
pub enum Change {
    To(i32),
    Step(bool),
    Toggle,
}

const MAX: i32 = 800;
/// Among the ids of tabs in `Sound::rows`: the row that shows or hides the other tabs. Id 0 is the panel's.
const ALL: u32 = 0;
/// The pop-up, at 100% scaling.
const WIDE: i32 = 320;
const TIMER: usize = 6; // the others are in main.rs

/// Lasts as long as the tab, also while its page is shut down.
#[derive(Clone, Copy)]
pub(super) struct Volume {
    pub playing: bool,
    muted: bool,
    limited: bool,
    percent: i32,
    /// Which of `TONES`.
    pub tone: u8,
}

/// The order is that in `volume.js`.
pub(super) const TONES: [&str; 5] = ["As it is", "More bass", "Clear voices", "More treble", "Softer, for the night"];

impl Default for Volume {
    fn default() -> Self {
        Self { playing: false, muted: false, limited: false, percent: 100, tone: 0 }
    }
}

impl Volume {
    fn silent(&self) -> bool {
        self.muted || self.percent == 0
    }

    /// Worth a button on the tab.
    pub fn shows(&self) -> bool {
        self.playing || self.muted
    }

    /// The only place that picks the speaker icons.
    pub fn icon(&self) -> Icon {
        if self.silent() { icons::MUTED } else { icons::SPEAKER }
    }

    pub fn muted(&self) -> bool {
        self.silent()
    }

    pub fn mute(&mut self, on: bool) {
        self.muted = on;
    }

    fn set(&mut self, percent: i32) {
        (self.percent, self.muted) = (percent.clamp(0, MAX), false);
        self.limited &= self.percent >= 100;
    }

    /// Steps of 5%, above 100% of 25%. Always stops at 100% first.
    fn step(&mut self, up: bool) {
        self.set(match (up, self.percent) {
            (true, v @ ..100) => (v + 5).min(100),
            (true, v) => v + 25,
            (false, v @ ..=100) => v - 5,
            (false, v) => (v - 25).max(100),
        });
    }

    fn change(&mut self, how: Change) {
        match how {
            Change::To(percent) => self.set(percent),
            Change::Step(up) => self.step(up),
            Change::Toggle => self.toggle(),
        }
    }

    pub fn toggle(&mut self) {
        if self.percent == 0 {
            self.set(20); // there is nothing to go back to, so something quiet
        } else {
            self.muted = !self.muted;
        }
    }
}

/// How far along a slider `len` long the handle is: 100% is in the middle.
fn to_slider(percent: i32, len: i32) -> i32 {
    if percent <= 100 { percent * (len / 2) / 100 } else { len / 2 + (percent - 100) * (len - len / 2) / (MAX - 100) }
}

fn from_slider(x: i32, len: i32) -> i32 {
    let (x, half) = (x.clamp(0, len), len / 2);
    if (x - half).abs() <= len / 40 {
        100
    } else if x < half {
        (x * 100 + half / 2) / half
    } else {
        100 + (x - half) * (MAX - 100) / (len - half) / 10 * 10
    }
}

/// A list box, so it takes the keyboard and has texts for screen readers.
#[derive(Default)]
pub(super) struct Sound {
    popup: HWND,
    open: bool,
    /// The other tabs are listed too.
    wide: bool,
    /// The tab of each row: the open one, `ALL`, then the others. Fixed while it is open, so nothing moves under the mouse.
    rows: Vec<u32>,
    /// What the list box holds now.
    texts: Vec<String>,
    /// How many other tabs there are, listed or not.
    others: usize,
    /// Wide and high, without the scroll bar.
    size: (i32, i32),
    /// The row that has the keyboard, or that the mouse went to since.
    at: usize,
    /// The tab whose slider is held.
    drag: Option<u32>,
    /// What its page wasn't told yet.
    slid: Option<i32>,
    told: Option<Instant>,
    wheel: i32,
    meter: Meter,
    level: f32,
    ticks: u32,
}

extern "system" fn tick(h: HWND, _: u32, _: usize, _: u32) {
    push_to(top(h), Ev::Sound(Input::Tick));
}

/// The row of the pop-up at a place in it, or `on_screen`.
fn row_at(h: HWND, mut p: POINT, on_screen: bool) -> Option<usize> {
    unsafe {
        if on_screen {
            let _ = ScreenToClient(h, &mut p);
        }
        let hit = SendMessageW(h, LB_ITEMFROMPOINT, None, Some(LPARAM((p.y << 16 | p.x & 0xffff) as isize))).0;
        (hit >> 16 == 0).then_some(hit as usize & 0xffff)
    }
}

extern "system" fn popup_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    let at = POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
    let push = |input| push_to(top(h), Ev::Sound(input));
    push(match msg {
        WM_SETCURSOR if crate::cursor::show(h, wp, lp) => return LRESULT(1),
        WM_KEYDOWN => Input::Key(VIRTUAL_KEY(wp.0 as u16)),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            unsafe { SetCapture(h) };
            Input::Click(at)
        }
        WM_MOUSEMOVE if wp.0 & 1 != 0 => {
            // at once: Windows only paints when no more messages wait, and a moving mouse keeps sending them
            push(Input::Drag(at.x));
            frames::drain();
            let _ = unsafe { UpdateWindow(h) };
            return LRESULT(0);
        }
        // over the other tabs it scrolls
        WM_VSCROLL | WM_MOUSEWHEEL if msg == WM_VSCROLL || row_at(h, at, true).is_some_and(|i| i > 0) => return unsafe {
            let done = DefSubclassProc(h, msg, wp, lp);
            let _ = InvalidateRect(Some(h), None, false); // the frame stays where it is
            done
        },
        WM_MOUSEWHEEL => Input::Wheel((wp.0 >> 16) as i16 as i32, None),
        WM_MOUSEMOVE if let Some(i) = row_at(h, at, false) => Input::Over(i),
        WM_CHAR | WM_MOUSEMOVE => return LRESULT(0),
        WM_ERASEBKGND => return LRESULT(1), // the row covers it all, and Windows would make it white first
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            Input::Drop
        }
        _ => {
            if msg == WM_KILLFOCUS {
                push(Input::Close);
            }
            return unsafe { DefSubclassProc(h, msg, wp, lp) };
        }
    });
    LRESULT(0)
}

/// Goes to the window that has the tab.
fn set(id: u32, how: Change) {
    frames::push(Ev::Sound(Input::Set(id, how)));
}

impl App {
    pub(super) fn sound_event(&mut self, input: Input) {
        match input {
            Input::Playing(id, on) => {
                if let Some(t) = self.tab(id) {
                    t.sound.playing = on;
                    t.sound.limited &= on;
                    if on && let Some(p) = t.page() {
                        // again, for speakers that were connected since
                        name_sessions(p.browser());
                    }
                }
                self.repaint();
            }
            Input::Limited(id, on) => self.change_sound(id, |v| {
                if v.percent > 100 {
                    v.limited = on;
                    if on {
                        v.percent = 100; // no number that does nothing
                    }
                }
            }),
            Input::Wheel(by, at) => self.sound_wheel(by, at),
            Input::Set(id, how) => self.change_sound(id, |v| v.change(how)),
            Input::Slide(id, percent) => {
                if let Some(t) = self.tab(id) {
                    t.sound.set(percent);
                }
                // only its row: the list's own text follows with `Set`
                if let Some(i) = self.sound.rows.iter().position(|r| *r == id) {
                    self.redraw_sound(i);
                }
                frames::push_others(|| Ev::Sound(Input::Changed));
            }
            Input::Open => self.open_sound(),
            Input::Close => drop(self.close_sound()),
            _ if !self.sound.open => {}
            Input::Tick => {
                self.tell_slid();
                self.meter_tick();
            }
            Input::Key(VK_ESCAPE) => drop(self.close_sound()),
            Input::Changed => self.show_sound(),
            Input::Key(k @ (VK_UP | VK_DOWN)) => self.sound_row(if k == VK_UP { self.sound.at.saturating_sub(1) } else { self.sound.at + 1 }),
            Input::Key(k) => match (self.sound.rows.get(self.sound.at), k) {
                (Some(&ALL), VK_SPACE | VK_RETURN) => self.widen_sound(),
                (Some(&ALL), _) => {}
                (Some(&id), VK_SPACE) => set(id, Change::Toggle),
                (Some(&id), VK_LEFT | VK_RIGHT) => set(id, Change::Step(k == VK_RIGHT)),
                _ => {}
            },
            Input::Click(p) => {
                let Some((i, id)) = row_at(self.sound.popup, p, false).and_then(|i| Some((i, *self.sound.rows.get(i)?))) else { return };
                self.sound_row(i);
                let on_title = p.y < self.sound_rect(i).top + self.px(10) + self.tx(20);
                match p.x {
                    _ if id == ALL => self.widen_sound(),
                    x if on_title && x >= self.sound_wide() - self.px(64) => set(id, Change::To(100)), // the number
                    _ if on_title => {}
                    x if x < self.px(40) => set(id, Change::Toggle),
                    x => {
                        self.sound.drag = Some(id);
                        self.slide_to(x);
                    }
                }
            }
            Input::Drag(x) => self.slide_to(x),
            Input::Drop => {
                self.tell_slid();
                self.sound.drag = None;
            }
            Input::Over(i) if i == self.sound.at || i >= self.sound.rows.len() => {}
            Input::Over(i) => {
                let old = std::mem::replace(&mut self.sound.at, i);
                [old, i].into_iter().for_each(|i| self.redraw_sound(i));
            }
        }
    }

    fn slide_to(&mut self, x: i32) {
        let (from, to) = self.slider();
        if let Some(id) = self.sound.drag {
            let percent = from_slider(x - from, to - from);
            self.sound.slid = Some(percent);
            frames::push(Ev::Sound(Input::Slide(id, percent)));
            // a fast mouse leaves the timer no turn
            if self.sound.told.is_none_or(|t| t.elapsed().as_millis() >= 66) {
                self.tell_slid();
            }
        }
    }

    /// The page and the rest of the window follow a held slider 15 times a second: telling a page takes far longer than
    /// drawing the slider.
    fn tell_slid(&mut self) {
        if let (Some(id), Some(percent)) = (self.sound.drag, self.sound.slid.take()) {
            self.sound.told = Some(Instant::now());
            set(id, Change::To(percent));
        }
    }

    fn sound_wheel(&mut self, by: i32, at: Option<POINT>) {
        if let Some(mut p) = at {
            let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
            if self.part_at(p) != Some(Part::Sound) {
                return;
            }
        }
        // touchpads send small bits of a notch
        self.sound.wheel += by;
        while self.sound.wheel.abs() >= 120 {
            let up = self.sound.wheel > 0;
            self.sound.wheel -= if up { 120 } else { -120 };
            self.change_front(|v| v.step(up));
        }
        if let Some(p) = at.filter(|_| !self.sound.open) {
            // the new number, right away and until the mouse leaves the button
            self.hover = Some(Part::Sound);
            let mut text: Vec<u16> = self.sound_tip().encode_utf16().chain([0]).collect();
            let info = TTTOOLINFOW { cbSize: size_of::<TTTOOLINFOW>() as u32, uFlags: TTF_TRACK | TTF_ABSOLUTE, hwnd: self.hwnd, uId: 1, lpszText: PWSTR(text.as_mut_ptr()), ..Default::default() };
            let l = Some(LPARAM(&info as *const _ as isize));
            unsafe {
                SendMessageW(self.tip, TTM_TRACKACTIVATE, Some(WPARAM(0)), l);
                SendMessageW(self.tip, TTM_DELTOOLW, None, l);
                SendMessageW(self.tip, TTM_ADDTOOLW, None, l);
                SendMessageW(self.tip, TTM_TRACKPOSITION, None, Some(LPARAM(((p.y + self.px(20)) as isize) << 16 | p.x as isize & 0xffff)));
                SendMessageW(self.tip, TTM_TRACKACTIVATE, Some(WPARAM(1)), l);
            }
        }
    }

    pub(super) fn change_front(&mut self, change: impl FnOnce(&mut Volume)) {
        if let Some(id) = self.tabs.get(self.active).filter(|t| t.kind == Kind::Web).map(|t| t.id) {
            self.change_sound(id, change);
        }
    }

    pub(super) fn change_sound(&mut self, id: u32, change: impl FnOnce(&mut Volume)) {
        if let Some(t) = self.tab(id) {
            change(&mut t.sound);
        }
        self.apply_sound(id);
        self.hover = None; // so the tooltip is made again
        self.show_sound();
        frames::push_others(|| Ev::Sound(Input::Changed));
        self.repaint();
    }

    /// Pass a tab's volume on to its page.
    pub(super) fn apply_sound(&self, id: u32) {
        let Some(t) = self.tabs.iter().find(|t| t.id == id) else { return };
        if let Some(p) = t.page() {
            // the engine does the silence; the page stays just loud enough for `playing` to notice it,
            // so a silenced tab stays awake like any other that plays
            p.set_sound(t.sound.percent.max(5) as f64 / 100., t.sound.tone, t.sound.silent() || t.site_muted || t.ahead.is_some() || self.hushed());
        }
    }

    // ---- the pop-up ----

    pub(super) fn open_sound(&mut self) {
        if self.sound.open {
            return;
        }
        self.sound.wide = false; // one slider until somebody asks for more
        self.sound.rows = self.sound_rows();
        if self.sound.rows.is_empty() {
            return;
        }
        self.handle(Ev::ClosePanel);
        if self.sound.popup.is_invalid() {
            let style = WS_CHILD | WS_VSCROLL | WINDOW_STYLE((LBS_OWNERDRAWVARIABLE | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT) as u32);
            unsafe {
                let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("LISTBOX"), w!("Sound"), style, 0, 0, 0, 0, Some(self.hwnd), None, None, None) else { return };
                let _ = SetWindowSubclass(h, Some(popup_proc), 1, 0);
                self.sound.popup = h;
            }
        }
        (self.sound.open, self.sound.at) = (true, 0);
        self.show_sound();
        unsafe {
            let _ = SetWindowTheme(self.sound.popup, if self.theme.dark { w!("DarkMode_Explorer") } else { w!("Explorer") }, None);
            let _ = SetFocus(Some(self.sound.popup));
            SetTimer(Some(self.hwnd), TIMER, 66, Some(tick));
        }
    }

    /// The open tab first. The others, of all windows, only when asked for, and those that play before the rest.
    fn sound_rows(&mut self) -> Vec<u32> {
        let front = self.front().filter(|t| t.kind == Kind::Web).map(|t| t.id);
        let mut others = vec![];
        let mut add = |a: &App| others.extend(a.tabs.iter().filter(|t| t.kind == Kind::Web && Some(t.id) != front).map(|t| (!t.sound.shows(), t.id)));
        add(self);
        // leaves out this window, which is busy
        let _ = frames::find(|_, a| { add(a); None::<()> });
        others.sort_by_key(|o| o.0);
        self.sound.others = others.len();
        let mut rows = Vec::from_iter(front);
        if !others.is_empty() {
            rows.push(ALL);
            rows.extend(others.iter().filter(|_| self.sound.wide).map(|o| o.1));
        }
        rows
    }

    fn widen_sound(&mut self) {
        self.sound.wide = !self.sound.wide;
        self.sound.rows = self.sound_rows();
        self.show_sound();
    }

    /// Give a row the keyboard.
    fn sound_row(&mut self, i: usize) {
        self.sound.at = i.min(self.sound.rows.len().saturating_sub(1));
        unsafe {
            SendMessageW(self.sound.popup, LB_SETCURSEL, Some(WPARAM(self.sound.at)), None); // scrolls there, and tells screen readers
            let _ = InvalidateRect(Some(self.sound.popup), None, false);
        }
    }

    /// Something of a tab in any window.
    fn of_tab<R>(&self, id: u32, f: impl Fn(&Tab) -> R) -> Option<R> {
        let look = |a: &App| a.tabs.iter().find(|t| t.id == id).map(&f);
        look(self).or_else(|| frames::find(|_, a| look(a)))
    }

    /// The window hands the keyboard to the page when it comes to the front; not while the pop-up is open.
    pub(super) fn keep_sound_focus(&self) -> bool {
        if self.sound.open {
            let _ = unsafe { SetFocus(Some(self.sound.popup)) };
        }
        self.sound.open
    }

    /// True if it was open.
    pub(super) fn close_sound(&mut self) -> bool {
        if !std::mem::take(&mut self.sound.open) {
            return false;
        }
        self.tell_slid();
        (self.sound.meter, self.sound.level, self.sound.drag) = (Meter::default(), 0., None);
        (self.sound.rows, self.sound.texts) = (vec![], vec![]);
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER);
            if GetFocus() == self.sound.popup {
                let _ = SetFocus(Some(self.hwnd)); // which passes it on to the page
            }
            let _ = ShowWindow(self.sound.popup, SW_HIDE);
        }
        true
    }

    /// The window changed: keep the pop-up under its button, which full screen doesn't have.
    pub(super) fn place_sound(&mut self) {
        if self.restore.is_some() {
            self.close_sound();
        } else if self.sound.open {
            self.show_sound();
            let _ = unsafe { InvalidateRect(Some(self.sound.popup), None, false) }; // the colours can be new
        }
    }

    fn row_high(&self, i: usize) -> i32 {
        match self.sound.rows.get(i) {
            Some(&ALL) => self.tx(20) + self.px(20),
            _ if i == 0 => self.tab_high() + self.px(16), // for the meter
            _ => self.tab_high(),
        }
    }

    /// A title with a slider below it.
    fn tab_high(&self) -> i32 {
        self.tx(20) + self.px(36)
    }

    fn sound_wide(&self) -> i32 {
        self.px(WIDE).min(self.client().right - self.px(32))
    }

    fn sound_rect(&self, i: usize) -> RECT {
        let mut r = RECT::default();
        unsafe { SendMessageW(self.sound.popup, LB_GETITEMRECT, Some(WPARAM(i)), Some(LPARAM(&mut r as *mut _ as isize))) };
        r
    }

    fn redraw_sound(&self, i: usize) {
        let _ = unsafe { InvalidateRect(Some(self.sound.popup), Some(&self.sound_rect(i)), false) };
    }

    /// Up to date and in its place, if it is open.
    fn show_sound(&mut self) {
        // a narrow toolbar has no such button
        let Some(b) = self.rect_of(Part::Sound).or(self.rect_of(Part::Menu)).filter(|_| self.sound.open) else { return };
        // a tab can close while it is listed
        let mut rows = std::mem::take(&mut self.sound.rows);
        let mut texts = vec![];
        rows.retain(|id| {
            let text = match *id {
                ALL => Some(format!("All tabs, {}", if self.sound.wide { "shown" } else { "hidden" })),
                id => self.of_tab(id, |t| {
                    let v = &t.sound;
                    let end = format!("{}%{}{}", v.percent, if v.muted { ", muted" } else { "" }, if v.limited { ". This site can't go above 100%" } else { "" });
                    if texts.is_empty() { format!("Volume {end}") } else { format!("{}: {end}{}", t.label(), if v.playing { ", playing" } else { "" }) }
                }),
            };
            texts.extend(text.clone());
            text.is_some()
        });
        self.sound.rows = rows;
        self.sound.at = self.sound.at.min(texts.len().saturating_sub(1));
        let high: Vec<i32> = (0..texts.len()).map(|i| self.row_high(i)).collect();
        let (h, w, room) = (self.sound.popup, self.sound_wide(), self.client().bottom - b.bottom - self.px(16));
        let (all, other) = (high.iter().sum::<i32>(), self.tab_high());
        // whole rows of the other tabs, so that none is cut off at the end of the list
        let (tall, bar) = if all <= room { (all, 0) } else { ((room / other).max(2) * other, unsafe { GetSystemMetricsForDpi(SM_CXVSCROLL, GetDpiForWindow(self.hwnd)) }) };
        unsafe {
            if texts != self.sound.texts {
                let top = SendMessageW(h, LB_GETTOPINDEX, None, None).0 as usize;
                let old = std::mem::take(&mut self.sound.texts);
                let same = old.len() == texts.len();
                SendMessageW(h, WM_SETREDRAW, Some(WPARAM(0)), None);
                if !same {
                    SendMessageW(h, LB_RESETCONTENT, None, None);
                }
                let new: Vec<usize> = (0..texts.len()).filter(|&i| !same || old[i] != texts[i]).collect();
                for &i in &new {
                    if same {
                        SendMessageW(h, LB_DELETESTRING, Some(WPARAM(i)), None);
                    }
                    SendMessageW(h, LB_INSERTSTRING, Some(WPARAM(i)), Some(LPARAM(HSTRING::from(&texts[i]).as_ptr() as isize)));
                    SendMessageW(h, LB_SETITEMHEIGHT, Some(WPARAM(i)), Some(LPARAM(high[i] as isize)));
                }
                SendMessageW(h, LB_SETCURSEL, Some(WPARAM(self.sound.at)), None);
                SendMessageW(h, LB_SETTOPINDEX, Some(WPARAM(top)), None);
                SendMessageW(h, WM_SETREDRAW, Some(WPARAM(1)), None);
                if same {
                    // a slider that moves is one row to draw, not all of them
                    let _ = ValidateRect(Some(h), None);
                    new.iter().for_each(|&i| self.redraw_sound(i));
                }
                self.sound.texts = texts;
            }
            let _ = SetWindowPos(h, Some(HWND_TOP), (b.right - w - bar).max(self.px(8)), b.bottom + self.px(8), w + bar, tall, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            if std::mem::replace(&mut self.sound.size, (w, tall)) != (w, tall) {
                // Windows owns the region from here on
                SetWindowRgn(h, Some(CreateRoundRectRgn(0, 0, w + bar + 1, tall + 1, self.px(20), self.px(20))), true);
            }
        }
    }

    fn meter_tick(&mut self) {
        self.sound.ticks += 1;
        if self.sound.ticks % 8 == 0 {
            for &id in &self.sound.rows {
                self.of_tab(id, |t| if let Some(p) = t.page().filter(|_| t.sound.percent > 100 && !t.suspended) { p.ask_limited(id) });
            }
            // titles change and tabs close
            if self.sound.wide {
                self.show_sound();
            }
        }
        let front = self.front().filter(|t| t.kind == Kind::Web).and_then(|t| t.page()).map(|p| p.browser());
        let Some(browser) = front else { return };
        let new = shown(self.sound.meter.peak(browser), self.sound.level);
        if (new - self.sound.level).abs() > 0.004 {
            self.sound.level = new;
            self.redraw_sound(0); // the others have no meter
        }
    }

    /// Where the middle of the slider's handle is at 0% and at 800%.
    fn slider(&self) -> (i32, i32) {
        (self.px(51), self.sound_wide() - self.px(22))
    }

    /// False if `d` belongs to another list box.
    pub fn draw_sound(&self, d: &DRAWITEMSTRUCT) -> bool {
        if d.hwndItem == self.sound.popup {
            self.off_screen(d, |dc, r| {
                self.draw_box(dc, r, d.itemID as usize);
                // this row's part of the frame around them all
                let (top, (w, tall)) = (d.rcItem.top, self.sound.size);
                ring(dc, RECT { left: 0, top: -top, right: w, bottom: tall - top }, self.px(10), self.px(1).max(1), self.theme.control);
            });
        }
        d.hwndItem == self.sound.popup
    }

    fn draw_box(&self, dc: HDC, r: RECT, i: usize) {
        let Some(&id) = self.sound.rows.get(i) else { return };
        let (th, p) = (self.theme, |v| self.px(v));
        if i > 0 && i == self.sound.at {
            fill_round(dc, RECT { left: p(5), top: p(3), right: r.right - p(5), bottom: r.bottom - p(3) }, p(8), th.hover);
        }
        let start = RECT { left: p(12), right: p(32), ..r };
        // between two tabs, and above "All tabs"
        if i > 0 && self.sound.rows[i - 1] != ALL {
            fill(dc, RECT { left: p(12), right: r.right - p(12), bottom: p(1).max(1), ..r }, th.control);
        }
        if id == ALL {
            self.icon(dc, icons::TABS, th.dim, start);
            self.label(dc, "All tabs", self.font, th.text, RECT { left: p(42), right: r.right - p(80), ..r }, DT_LEFT);
            self.label(dc, &self.sound.others.to_string(), self.small, th.dim, RECT { left: r.right - p(80), right: r.right - p(38), ..r }, DT_RIGHT);
            return self.icon(dc, if self.sound.wide { icons::UP } else { icons::DOWN }, th.dim, RECT { left: r.right - p(34), right: r.right - p(12), ..r });
        }
        let Some((v, title, url, icon)) = self.of_tab(id, |t| (t.sound, t.label().to_string(), t.url.clone(), t.icon)) else { return };
        let ink = if v.silent() { th.dim } else { th.text };
        // whose sound it is
        let line = RECT { top: p(8), bottom: p(8) + self.tx(20), ..r };
        // one that wasn't opened since the start has no picture of its own yet
        let kept = || self.face(pages::short(&url), p(16)).map(|f| f.icon);
        match Some(icon).filter(|i| !i.is_invalid()).or_else(kept) {
            Some(icon) => drop(unsafe { DrawIconEx(dc, p(14), (line.top + line.bottom - p(16)) / 2, icon, p(16), p(16), 0, None, DI_NORMAL) }),
            None => self.icon(dc, icons::GLOBE, th.dim, RECT { top: line.top, bottom: line.bottom, ..start }),
        }
        let name = RECT { left: p(42), right: r.right - p(68), ..line };
        if v.limited {
            self.label(dc, "This site can't go above 100%", self.small, th.dim, name, DT_LEFT);
        } else {
            self.label(dc, &title, if i == 0 { self.font } else { self.small }, th.text, name, DT_LEFT);
        }
        self.label(dc, &format!("{}%", v.percent), self.font, ink, RECT { left: name.right, right: r.right - p(14), ..line }, DT_RIGHT);
        // how loud it is
        let y = line.bottom + p(14);
        self.icon(dc, v.icon(), ink, RECT { top: y - p(10), bottom: y + p(10), ..start });
        let (from, to) = self.slider();
        let (mid, x) = (from + to_slider(100, to - from), from + to_slider(v.percent, to - from));
        let bar = |left, right, half, color| fill_round(dc, RECT { left, right, top: y - half, bottom: y + half }, half, color);
        let color = if v.silent() { th.dim } else { th.accent_text };
        bar(mid - p(1), mid + p(1), p(6), th.dim);
        bar(from - p(7), to + p(7), p(2), th.off);
        bar(from - p(7), x, p(2), color);
        bar(x - p(7), x + p(7), p(7), color);
        if i == 0 {
            let level = RECT { left: from - p(7), top: y + p(17), right: to + p(7), bottom: y + p(20) };
            fill_round(dc, level, p(1), th.hover);
            fill_round(dc, RECT { right: level.left + ((level.right - level.left) as f32 * self.sound.level) as i32, ..level }, p(1), th.accent_text);
        }
    }

    pub(super) fn sound_tip(&self) -> String {
        let Some(v) = self.front().filter(|t| t.kind == Kind::Web).map(|t| &t.sound) else { return "Volume of all tabs".into() };
        if v.muted { "Sound: muted".into() } else { format!("Sound: {}%", v.percent) }
    }

    pub(super) fn mute_text(&self, i: usize) -> &'static str {
        if self.tabs.get(i).is_some_and(|t| t.sound.silent()) { "Unmute tab" } else { "Mute tab" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
use std::time::Instant;

    #[test]
    fn volume() {
        let mut v = Volume::default();
        assert!(!v.shows() && !v.silent());
        v.set(70);
        v.toggle();
        assert!(v.muted && v.percent == 70);
        v.set(-5); // moving the slider unmutes
        assert!(v.silent() && !v.muted);
        v.toggle();
        assert!(!v.silent() && v.percent == 20);
        let mut go = |from, up| {
            v.set(from);
            v.step(up);
            v.percent
        };
        assert_eq!((go(98, true), go(100, true), go(790, true)), (100, 125, 800));
        assert_eq!((go(110, false), go(100, false), go(3, false)), (100, 95, 0));
    }

    #[test]
    fn slider() {
        for len in [120, 159, 318] {
            assert_eq!((from_slider(-9, len), from_slider(len / 2, len), from_slider(len + 9, len)), (0, 100, 800));
            assert_eq!((to_slider(0, len), to_slider(100, len), to_slider(800, len)), (0, len / 2, len));
            assert!((1..=len).all(|x| from_slider(x, len) >= from_slider(x - 1, len)));
        }
    }
}
