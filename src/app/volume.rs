//! Volume of each tab, and the small pop-up under the speaker button to set it in.
use super::{draw::fill_round, icons::Icon, *};
use crate::{frames::{push_to, top}, sound::{Meter, name_sessions, shown}};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};

pub enum Input {
    Playing(u32, bool),
    /// Whether everything a tab plays refuses to go above 100%.
    Limited(u32, bool),
    Tick,
    Key(VIRTUAL_KEY),
    Click(i32),
    Drag(i32),
    /// How far, and where on the screen unless it is the pop-up's.
    Wheel(i32, Option<POINT>),
    Close,
}

const MAX: i32 = 800;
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

/// A list box with a single row, so it takes the keyboard and has a text for screen readers.
#[derive(Default)]
pub(super) struct Sound {
    popup: HWND,
    open: bool,
    drag: bool,
    wheel: i32,
    meter: Meter,
    level: f32,
    ticks: u32,
}

extern "system" fn tick(h: HWND, _: u32, _: usize, _: u32) {
    push_to(top(h), Ev::Sound(Input::Tick));
}

extern "system" fn popup_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    let x = lp.0 as i16 as i32;
    let push = |input| push_to(top(h), Ev::Sound(input));
    push(match msg {
        WM_KEYDOWN => Input::Key(VIRTUAL_KEY(wp.0 as u16)),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            unsafe { SetCapture(h) };
            Input::Click(x)
        }
        WM_MOUSEMOVE if wp.0 & 1 != 0 => Input::Drag(x),
        WM_MOUSEWHEEL => Input::Wheel((wp.0 >> 16) as i16 as i32, None),
        WM_CHAR | WM_MOUSEMOVE => return LRESULT(0),
        WM_ERASEBKGND => return LRESULT(1), // the row covers it all, and Windows would make it white first
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            return LRESULT(0);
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
            Input::Close => drop(self.close_sound()),
            _ if !self.sound.open => {}
            Input::Tick => self.meter_tick(),
            Input::Key(VK_ESCAPE) => drop(self.close_sound()),
            Input::Key(VK_SPACE) => self.change_front(Volume::toggle),
            Input::Key(k @ (VK_LEFT | VK_RIGHT)) => self.change_front(|v| v.step(k == VK_RIGHT)),
            Input::Key(_) => {}
            Input::Click(x) => {
                let end = self.slider().1 + self.px(12);
                self.sound.drag = (self.px(44)..end).contains(&x);
                match self.sound.drag {
                    true => self.slide_to(x),
                    false if x >= end => self.change_front(|v| v.set(100)), // the number
                    false => self.change_front(Volume::toggle),
                }
            }
            Input::Drag(x) if self.sound.drag => self.slide_to(x),
            Input::Drag(_) => {}
        }
    }

    fn slide_to(&mut self, x: i32) {
        let (from, to) = self.slider();
        self.change_front(|v| v.set(from_slider(x - from, to - from)));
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
        if self.sound.open {
            self.show_sound();
        }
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
        if self.sound.open || !self.tabs.get(self.active).is_some_and(|t| t.kind == Kind::Web) {
            return;
        }
        self.handle(Ev::ClosePanel);
        if self.sound.popup.is_invalid() {
            let style = WS_CHILD | WS_BORDER | WINDOW_STYLE((LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT) as u32);
            unsafe {
                let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("LISTBOX"), w!("Sound"), style, 0, 0, 0, 0, Some(self.hwnd), None, None, None) else { return };
                let _ = SetWindowSubclass(h, Some(popup_proc), 1, 0);
                self.sound.popup = h;
            }
        }
        self.sound.open = true;
        self.show_sound();
        unsafe {
            let _ = SetFocus(Some(self.sound.popup));
            SetTimer(Some(self.hwnd), TIMER, 66, Some(tick));
        }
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
        (self.sound.meter, self.sound.level) = (Meter::default(), 0.);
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
        }
    }

    fn show_sound(&self) {
        let Some((_, b)) = self.parts().into_iter().find(|x| x.0 == Part::Sound) else { return };
        let Some(v) = self.tabs.get(self.active).map(|t| &t.sound) else { return };
        let (h, w) = (self.sound.popup, self.px(280));
        let text = HSTRING::from(format!("Volume {}%{}{}", v.percent, if v.muted { ", muted" } else { "" }, if v.limited { ". This site can't go above 100%" } else { "" }));
        unsafe {
            SendMessageW(h, LB_RESETCONTENT, None, None);
            SendMessageW(h, LB_ADDSTRING, None, Some(LPARAM(text.as_ptr() as isize)));
            SendMessageW(h, LB_SETITEMHEIGHT, None, Some(LPARAM(self.px(72) as isize)));
            let _ = SetWindowPos(h, Some(HWND_TOP), b.right - w, b.bottom + self.px(4), w, self.px(72) + 2, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }

    fn meter_tick(&mut self) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        let Some(page) = tab.page() else { return };
        self.sound.ticks += 1;
        if self.sound.ticks % 8 == 0 && tab.sound.percent > 100 {
            page.ask_limited(tab.id);
        }
        let new = shown(self.sound.meter.peak(page.browser()), self.sound.level);
        if (new - self.sound.level).abs() > 0.004 {
            self.sound.level = new;
            let _ = unsafe { InvalidateRect(Some(self.sound.popup), None, false) };
        }
    }

    /// Where the middle of the slider's handle is at 0% and at 800%.
    fn slider(&self) -> (i32, i32) {
        (self.px(55), self.px(280 - 66))
    }

    /// False if `d` belongs to another list box.
    pub fn draw_sound(&self, d: &DRAWITEMSTRUCT) -> bool {
        if d.hwndItem == self.sound.popup {
            self.off_screen(d, |dc, r| self.draw_box(dc, r));
        }
        d.hwndItem == self.sound.popup
    }

    fn draw_box(&self, dc: HDC, r: RECT) {
        let Some(v) = self.tabs.get(self.active).map(|t| &t.sound) else { return };
        let (th, p) = (self.theme, |v| self.px(v));
        let row = RECT { bottom: p(52), ..r };
        let color = if v.silent() { th.dim } else { th.text };
        self.icon(dc, v.icon(), color, RECT { left: p(8), right: p(40), ..row });
        self.label(dc, &format!("{}%", v.percent), self.font, color, RECT { right: r.right - p(12), ..row }, DT_RIGHT);
        let (from, to) = self.slider();
        let (mid, x, y) = (from + to_slider(100, to - from), from + to_slider(v.percent, to - from), p(26));
        let bar = |left, right, half, color| fill_round(dc, RECT { left, right, top: y - half, bottom: y + half }, half, color);
        let color = if v.silent() { th.dim } else { th.accent_text };
        bar(mid - p(1), mid + p(1), p(7), th.dim);
        bar(from - p(7), to + p(7), p(2), th.off);
        bar(from - p(7), x, p(2), color);
        bar(x - p(7), x + p(7), p(7), color);
        if v.limited {
            self.label(dc, "This site can't go above 100%", self.small, th.dim, RECT { left: p(48), top: p(44), bottom: p(68), ..r }, DT_LEFT);
        } else {
            let level = RECT { left: p(48), top: p(54), right: r.right - p(12), bottom: p(57) };
            fill_round(dc, level, p(1), th.hover);
            fill_round(dc, RECT { right: level.left + ((level.right - level.left) as f32 * self.sound.level) as i32, ..level }, p(1), th.accent_text);
        }
    }

    pub(super) fn sound_tip(&self) -> String {
        let Some(v) = self.tabs.get(self.active).map(|t| &t.sound) else { return String::new() };
        if v.muted { "Sound: muted".into() } else { format!("Sound: {}%", v.percent) }
    }

    pub(super) fn mute_text(&self, i: usize) -> &'static str {
        if self.tabs.get(i).is_some_and(|t| t.sound.silent()) { "Unmute tab" } else { "Mute tab" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
