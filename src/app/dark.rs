//! The moon button, and the pop-up under it: how pages are lit. The same choices as Dark Reader's, and sliders that work without
//! dark mode too, in the look of our own pages. What happens in a page is in `src/dark.rs`.
use super::{draw::{blend, fill, fill_round, mix, ring}, icons::Icon, menus::clip, *};
use crate::{dark, frames::{push_to, read_at, top}};
use serde_json::{Value, json};
use std::sync::Once;
use windows::Win32::{Graphics::GdiPlus::{GdipAddPathBezier, GdipAddPathLine, GdipClosePathFigure, GdipFillEllipse, GpBrush}, System::LibraryLoader::GetModuleHandleW, UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass}};

/// At 100% scaling. Everything else is measured from the left and top of it.
const SIZE: (i32, i32) = (300, 542);
/// How far the sky reaches down, with the waves.
const SKY: i32 = 88;
/// From the edge to what is in it, and how wide that is.
const LEFT: i32 = 12;
const WIDE: i32 = SIZE.0 - 2 * LEFT;

struct Slide { key: &'static str, name: &'static str, min: f64, max: f64, step: f64, usual: f64 }

const SLIDES: [Slide; 6] = [
    Slide { key: "brightness", name: "Brightness", min: 50., max: 150., step: 5., usual: 100. },
    Slide { key: "contrast", name: "Contrast", min: 50., max: 150., step: 5., usual: 100. },
    Slide { key: "vibrance", name: "Vibrance", min: 0., max: 200., step: 5., usual: 100. },
    Slide { key: "sepia", name: "Sepia", min: 0., max: 100., step: 5., usual: 0. },
    Slide { key: "grayscale", name: "Grayscale", min: 0., max: 100., step: 5., usual: 0. },
    Slide { key: "textStroke", name: "Text stroke", min: 0., max: 1., step: 0.1, usual: 0. },
];

/// Where in `SLIDES` the one for the text is, on a tab of its own.
const TEXT: usize = 5;

impl Slide {
    /// The nearest step.
    fn fit(&self, v: f64) -> f64 {
        let v = (v.clamp(self.min, self.max) / self.step).round() * self.step;
        (v * 10.).round() / 10.
    }

    fn text(&self, v: f64) -> String {
        match () {
            _ if self.usual == 0. && v == 0. => "Off".into(),
            _ if self.step < 1. => format!("{v} px"),
            _ => format!("{v}%"),
        }
    }

    fn json(&self, v: f64) -> Value {
        if self.step < 1. { v.into() } else { (v as i64).into() }
    }
}

const ENGINES: [(&str, &str); 4] = [("dynamicTheme", "Dynamic"), ("cssFilter", "Filter"), ("svgFilter", "Filter+"), ("staticTheme", "Static")];

/// Everything in the pop-up that can be pressed or typed in.
#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    /// For all websites, and for the one in front, and the look at its own colours.
    Power, Site, Peek,
    /// Pages dark or light, or none of it: their own colours.
    Tab(usize), Go(Panel), Back, Mode(Option<bool>),
    /// Of `SLIDES`: one step less or more, and the bar itself.
    Less(usize), More(usize), Bar(usize),
    Only, Invert(bool), Sites(bool), UseFont, Font, Fonts, Engine(usize),
    /// A choice that is on or off, by its name in dark.json.
    Tick(&'static str),
    /// The same for one of the theme.
    ThemeTick(&'static str),
    /// By the clock, the place or Windows.
    Auto(&'static str),
    Key(Action), Time(&'static str), Place(&'static str), Color(&'static str), Reset,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Panel { Sites, Auto, All }

/// How a control looks.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    /// A line with a switch at its end, and small words under its name. `true`: always on a card.
    Switch(bool),
    /// One of several that belong together, of which one is chosen.
    Part,
    /// A page in the colours it would have.
    Page,
    Tab,
    /// A line that leads somewhere, with what is chosen there.
    Line(Icon),
    /// Small words that can be clicked.
    Link,
    Round(Icon),
    Bar,
    /// Opens a list.
    Pick,
    Button,
    Box,
}

pub enum Input {
    Press(HWND),
    Drag(HWND, i32),
    Drop,
    Step(HWND, i32),
    /// Back to where nothing is changed.
    Usual(HWND),
    /// The colours of the website itself, while a button is held.
    Peek(bool),
    Left(HWND),
    Hot(HWND),
    FontPicked,
    Escape,
    Close,
}

#[derive(Clone)]
struct Control {
    what: What,
    look: Look,
    at: [i32; 4],
    /// The grey words of an empty box.
    name: String,
    /// Under the name, or at the end of the line.
    note: String,
    /// Chosen, or switched on.
    on: bool,
    off: bool,
    h: HWND,
}

impl What {
    /// What a screen reader says for a box to type in: that has no words of its own.
    fn said(self) -> Option<&'static str> {
        Some(match self {
            What::Sites(true) => "Only these websites, one on each line",
            What::Sites(false) => "All websites but these, one on each line",
            What::Fonts => "Fonts",
            What::Time("activation") => "Dark from",
            What::Time(_) => "Dark until",
            What::Place("latitude") => "Latitude",
            What::Place(_) => "Longitude",
            What::Color("darkSchemeBackgroundColor" | "lightSchemeBackgroundColor") => "Background colour",
            What::Color(_) => "Text colour",
            _ => return None,
        })
    }
}

impl Control {
    /// For a screen reader.
    fn said(&self) -> String {
        match self.look {
            Look::Switch(_) => format!("{}, {}", self.name, if self.on { "on" } else { "off" }),
            Look::Part | Look::Page | Look::Tab if self.on => format!("{}, chosen", self.name),
            Look::Link => format!("When pages are dark: {}", self.name),
            Look::Bar | Look::Line(_) => format!("{}: {}", self.name, self.note),
            _ => self.name.clone(),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Ink { Title, Name, Value, Note }

struct Text { at: [i32; 4], text: String, ink: Ink }

/// `boxes`: behind something, with round corners, and what can be typed or picked there. `spots`: colours to show.
#[derive(Default)]
struct Layout { controls: Vec<Control>, texts: Vec<Text>, boxes: Vec<([i32; 4], Option<What>)>, spots: Vec<([i32; 4], u32)> }

#[derive(Default)]
pub(super) struct DarkMenu {
    popup: HWND,
    layout: Layout,
    tab: usize,
    panel: Option<Panel>,
    drag: Option<(usize, f64)>,
    peek: bool,
    hot: HWND,
    picks_font: bool,
    /// For names, small words and the title.
    pub(super) fonts: [HFONT; 3],
    /// A click on the button closes it too, and must not open it again.
    closed: Option<Instant>,
}

fn rect(at: [i32; 4], z: impl Fn(i32) -> i32) -> RECT {
    RECT { left: z(at[0]), top: z(at[1]), right: z(at[0] + at[2]), bottom: z(at[1] + at[3]) }
}

/// An entry of the list of websites that can mean something.
fn is_entry(s: &str) -> bool {
    !s.is_empty() && !s.contains(char::is_whitespace) && !s.starts_with('.') && !s.contains("..")
}

/// "9", "9:5" and "09:05 pm" are all fine.
fn read_time(s: &str) -> Option<String> {
    let s = s.trim().to_lowercase();
    let digits: Vec<u32> = s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.parse().unwrap_or(99)).collect();
    let (h, m) = match digits[..] { [h] => (h, 0), [h, m, ..] => (h, m), _ => return None };
    let h = if s.contains('p') && h < 12 { h + 12 } else if s.contains('a') && h == 12 { 0 } else { h };
    (h < 24 && m < 60).then(|| format!("{h}:{m:02}"))
}

fn read_color(s: &str) -> Option<String> {
    let s = s.trim().trim_start_matches('#').to_lowercase();
    (s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("#{s}"))
}

/// The fonts on this PC, without the sideways ones.
fn fonts() -> Vec<String> {
    extern "system" fn each(f: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, to: LPARAM) -> i32 {
        let (name, all) = unsafe { (&(*f).lfFaceName, &mut *(to.0 as *mut std::collections::BTreeSet<String>)) };
        let name = String::from_utf16_lossy(&name[..name.iter().position(|c| *c == 0).unwrap_or(name.len())]);
        if !name.starts_with('@') {
            all.insert(name);
        }
        1
    }
    let mut all = std::collections::BTreeSet::new();
    unsafe {
        let dc = GetDC(None);
        EnumFontFamiliesExW(dc, &LOGFONTW { lfCharSet: DEFAULT_CHARSET, ..Default::default() }, Some(each), LPARAM(&mut all as *mut _ as isize), 0);
        ReleaseDC(None, dc);
    }
    all.into_iter().collect()
}

fn say(h: HWND, input: Input) {
    push_to(top(h), Ev::DarkMenu(input));
}

extern "system" fn popup_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_SETCURSOR if crate::cursor::show(h, wp, lp) => return LRESULT(1),
            WM_ACTIVATE if wp.0 & 0xffff == 0 => say(h, Input::Close),
            WM_CLOSE => {
                say(h, Input::Close);
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                read_at(top(h), |a| a.draw_dark_back(dc, h));
                let _ = EndPaint(h, &ps);
                return LRESULT(0);
            }
            WM_DRAWITEM => {
                read_at(top(h), |a| a.draw_dark(&*(lp.0 as *const DRAWITEMSTRUCT)));
                return LRESULT(1);
            }
            WM_COMMAND => match (wp.0 >> 16) as u32 {
                BN_CLICKED | BN_DOUBLECLICKED if lp.0 != 0 => say(h, Input::Press(HWND(lp.0 as _))),
                // the frame around a box shows that it has the keyboard
                EN_SETFOCUS => drop(InvalidateRect(Some(h), None, false)),
                EN_KILLFOCUS => say(h, Input::Left(HWND(lp.0 as _))),
                _ => {}
            },
            // Windows fills them with this before they are drawn. Nothing for a button, which draws all of itself, or it
            // flashes; nor for a box while `App` is busy, or it is white for a moment.
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN => {
                let brush = if msg == WM_CTLCOLORBTN { None } else { read_at(top(h), |a| a.control_colors(HDC(wp.0 as _), true)) };
                return LRESULT(brush.map_or_else(|| GetStockObject(NULL_BRUSH).0, |b| b.0) as isize);
            }
            _ => {}
        }
        DefWindowProcW(h, msg, wp, lp)
    }
}

const MOONLIGHT: u32 = 0xfff1cc;
const SUNLIGHT: u32 = 0xf0a020;

/// Where they are in the sky, how large and how bright.
const STARS: [(f32, f32, f32, u32); 13] = [
    (9., 11., 0.9, 200), (56., 8., 0.8, 150), (88., 10., 1.2, 230), (134., 7., 0.8, 140), (168., 11., 1., 200), (199., 21., 1.3, 240), (213., 8., 0.8, 150),
    (221., 45., 0.9, 170), (243., 11., 1., 190), (270., 9., 1.3, 240), (291., 24., 0.9, 180), (289., 53., 1., 150), (186., 45., 0.8, 130),
];

/// Half as wide as the handle of a slider.
const KNOB: i32 = 8;

const BUTTON: usize = 0;
const BAR: usize = 1;
const LINE_BOX: usize = 2;
const LINES_BOX: usize = 3;
const LIST: usize = 4;
const HOLD: usize = 5;

extern "system" fn control_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, kind: usize) -> LRESULT {
    let x = lp.0 as i16 as i32;
    let default = || unsafe { DefSubclassProc(h, msg, wp, lp) };
    unsafe {
        match msg {
            WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
                VK_ESCAPE => say(h, Input::Escape),
                VK_TAB => {
                    let popup = GetParent(h).unwrap_or_default();
                    let _ = SetFocus(GetNextDlgTabItem(popup, Some(h), GetKeyState(VK_SHIFT.0 as i32) < 0).ok());
                    SendMessageW(popup, WM_CHANGEUISTATE, Some(WPARAM((UISF_HIDEFOCUS << 16 | UIS_CLEAR) as usize)), None);
                }
                // it comes again and again while held
                VK_SPACE | VK_RETURN if kind == HOLD && lp.0 & 1 << 30 == 0 => {
                    say(h, Input::Peek(true));
                    return default();
                }
                VK_RETURN if kind == BUTTON => drop(SendMessageW(h, BM_CLICK, None, None)),
                VK_RETURN if kind == LINE_BOX => say(h, Input::Left(h)),
                VK_RETURN if kind == LIST => say(h, Input::FontPicked),
                k @ (VK_LEFT | VK_DOWN | VK_RIGHT | VK_UP) if kind == BAR => say(h, Input::Step(h, if k == VK_LEFT || k == VK_DOWN { -1 } else { 1 })),
                _ => return default(),
            },
            // else a box beeps
            WM_CHAR if matches!(wp.0, 9 | 27) || wp.0 == 13 && kind != LINES_BOX => {}
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if kind == HOLD => {
                say(h, Input::Peek(true));
                return default();
            }
            WM_LBUTTONUP | WM_KEYUP | WM_KILLFOCUS | WM_CAPTURECHANGED if kind == HOLD => {
                say(h, Input::Peek(false));
                return default();
            }
            WM_LBUTTONDBLCLK if kind == BAR => say(h, Input::Usual(h)),
            WM_LBUTTONDOWN if kind == BAR => {
                let _ = SetFocus(Some(h));
                SetCapture(h);
                say(h, Input::Drag(h, x));
            }
            WM_MOUSEMOVE if kind == LIST => {
                let at = SendMessageW(h, LB_ITEMFROMPOINT, None, Some(lp)).0;
                if at >> 16 == 0 && at != SendMessageW(h, LB_GETCURSEL, None, None).0 {
                    SendMessageW(h, LB_SETCURSEL, Some(WPARAM(at as usize)), None);
                }
                return default();
            }
            WM_MOUSEMOVE => {
                if kind == BAR && GetCapture() == h {
                    say(h, Input::Drag(h, x));
                }
                if read_at(top(h), |a| a.dark.hot == h) == Some(false) {
                    say(h, Input::Hot(h));
                    let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                }
                return default();
            }
            WM_MOUSELEAVE => {
                say(h, Input::Hot(HWND::default()));
                return default();
            }
            WM_LBUTTONUP if kind == BAR => {
                let _ = ReleaseCapture();
                say(h, Input::Drop);
            }
            // something else took the mouse
            WM_CAPTURECHANGED if kind == BAR => say(h, Input::Drop),
            WM_LBUTTONUP if kind == LIST => {
                let out = default();
                say(h, Input::FontPicked);
                return out;
            }
            WM_PAINT if kind == LINE_BOX || kind == LINES_BOX => {
                let out = default();
                read_at(top(h), |a| a.draw_dark_hint(h));
                return out;
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(h, Some(control_proc), 1);
                return default();
            }
            _ => return default(),
        }
    }
    LRESULT(0)
}

/// The label of a box, that nobody sees. A screen reader takes the one right before the box as its name.
fn label_of(h: HWND) -> HWND {
    HWND(unsafe { GetWindowLongPtrW(h, GWLP_USERDATA) } as _)
}

impl App {
    /// Whether dark mode is on at this moment.
    pub(super) fn darkens(&self) -> bool {
        dark::with(|p| p.flag("lighting")) && self.dark_hour()
    }

    /// The same, when lighting as a whole is on again.
    fn dark_hour(&self) -> bool {
        dark::with(|p| p.auto(crate::system::dark(), dark::minutes(&pages::time(now())), now())).unwrap_or(self.on(Setting::Darken))
    }

    /// Whether a website looks other than it is made.
    pub(super) fn is_lit(&self, url: &str) -> bool {
        self.is_dark(url) || dark::with(|p| p.flag("lighting") && p.allows(url) && p.is_tuned(url))
    }

    /// Whether a website is dark because of it. `url` need not be open.
    pub(super) fn is_dark(&self, url: &str) -> bool {
        self.darkens() && dark::with(|p| p.takes(url, self.own_dark(url)))
    }

    /// Whether it was seen to have a dark theme of its own.
    fn own_dark(&self, url: &str) -> bool {
        self.tabs.iter().any(|t| host(&t.url) == host(url) && t.page().is_some_and(|p| p.dark.own.get()))
    }

    /// On or off for all websites. From now on by hand.
    fn switch_dark(&mut self, on: bool) {
        self.change_setting(Setting::Darken, on as usize);
        self.dark_changed();
    }

    pub(super) fn darken_all(&mut self) {
        let on = !self.darkens();
        self.switch_dark(on);
        self.say(if on { "Dark mode is on." } else { "Websites have their own colours again." }.into());
    }

    pub(super) fn darken_site(&mut self, url: &str) {
        if !self.darkens() {
            return self.say_with("Dark mode is off.".into(), "Turn on", Ev::Do(Action::DarkAll));
        }
        self.light_site(url, true);
    }

    /// This website is changed or not: by dark mode, or only by the sliders.
    fn light_site(&mut self, url: &str, dark: bool) {
        let own = self.own_dark(url);
        dark::with(|p| p.switch_site(url, own, dark));
        self.dark_changed();
        self.refill();
    }

    /// A middle click on the moon: this site dark or not, without the menu.
    pub(super) fn flip_dark(&mut self) {
        let url = self.dark_url();
        if url.is_empty() {
            return;
        }
        if !self.darkens() {
            return self.say_with("Dark mode is off.".into(), "Turn on", Ev::Do(Action::DarkAll));
        }
        let was = self.is_dark(&url);
        self.darken_site(&url);
        if self.is_dark(&url) == was {
            return self.say("Dark mode can't change this page.".into());
        }
        self.say_with(format!("Dark mode is {} on {}.", if was { "off" } else { "on" }, host(&url)), "Undo", Ev::Site(url, SiteDo::Dark));
    }

    /// Something was chosen here or in another window.
    pub(super) fn dark_changed(&mut self) {
        self.sync_pages();
        self.repaint();
        self.show_dark();
    }

    // ---- the pop-up ----

    /// The website it is about, if any.
    fn dark_url(&self) -> String {
        self.front().filter(|t| t.is_site()).map_or(String::new(), |t| t.url.clone())
    }

    /// 100% scaling to that of the screen, and a bit more for who has large text in Windows.
    fn dz(&self, v: i32) -> i32 {
        self.px(v * self.scale.min(140)) / 100
    }

    pub(super) fn dark_menu(&mut self) {
        if !self.dark.popup.is_invalid() {
            return self.close_dark(true);
        }
        if self.dark.closed.take().is_some_and(|t| t.elapsed() < Duration::from_millis(250)) {
            return;
        }
        self.close_sound();
        unsafe { SendMessageW(self.tip, TTM_POP, None, None) };
        static CLASS: Once = Once::new();
        let class = w!("Aqualite dark mode");
        let (w, h) = (self.dz(SIZE.0) + 2, self.dz(SIZE.1) + 2);
        let mut at = POINT { x: self.client().right - self.px(8), y: self.px(80) };
        let mut above = at.y;
        if let Some(b) = self.rect_of(Part::Dark) {
            (at, above) = (POINT { x: b.right, y: b.bottom + self.px(4) }, b.top - self.px(4));
        }
        unsafe {
            let inst = GetModuleHandleW(None).map(|m| HINSTANCE(m.0)).ok();
            CLASS.call_once(|| {
                RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, style: CS_DROPSHADOW, lpfnWndProc: Some(popup_proc), hInstance: inst.unwrap_or_default(), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), lpszClassName: class, ..Default::default() });
            });
            let mut top = POINT { x: 0, y: above };
            let _ = ClientToScreen(self.hwnd, &mut at);
            let _ = ClientToScreen(self.hwnd, &mut top);
            at.x -= w;
            // tests are off the screen, and stay there
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !several::quiet() && GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() {
                if at.y + h > m.rcWork.bottom {
                    at.y = (top.y - h).max(m.rcWork.top);
                }
                at.x = at.x.min(m.rcWork.right - w).max(m.rcWork.left);
            }
            let Ok(popup) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_CONTROLPARENT, class, w!("Lighting"), WS_POPUP | WS_CLIPCHILDREN, at.x, at.y, w, h, Some(self.hwnd), None, inst, None) else { return };
            let font = |size: i32, name| CreateFontW(-self.dz(size), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, name);
            self.dark = DarkMenu { popup, tab: self.dark.tab, fonts: [font(14, w!("Segoe UI Semibold")), font(12, w!("Segoe UI")), font(16, w!("Segoe UI Semibold"))], ..Default::default() };
            self.show_dark();
            let _ = ShowWindow(popup, if several::quiet() { SW_SHOWNOACTIVATE } else { SW_SHOW });
            if let Some(c) = self.dark.layout.controls.iter().find(|c| !c.off) {
                let _ = SetFocus(Some(c.h));
            }
        }
    }

    /// `back`: the page gets the keyboard again.
    pub(super) fn close_dark(&mut self, back: bool) {
        if self.dark.popup.is_invalid() {
            return;
        }
        self.keep_dark_text(|_| true);
        self.dark_event(Input::Drop); // the page shows it already
        self.dark_event(Input::Peek(false));
        let old = std::mem::replace(&mut self.dark, DarkMenu { closed: Some(Instant::now()), ..Default::default() });
        self.dark.tab = old.tab;
        unsafe {
            if back && !several::quiet() {
                let _ = SetFocus(Some(self.hwnd)); // which passes it on to the page
            }
            let _ = DestroyWindow(old.popup);
            for f in old.fonts {
                let _ = DeleteObject(f.into());
            }
        }
    }

    fn dark_layout(&self) -> Layout {
        let url = self.dark_url();
        let (closed, own, hour, lit) = (dark::is_closed(&url), self.own_dark(&url), self.dark_hour(), self.is_lit(&url));
        let mut l = Layout::default();
        dark::with(|p| {
            let (theme, on) = (p.theme(&url), p.flag("lighting"));
            let site = if closed && !url.contains("://") { "This page".into() } else { clip(dark::name_of(&url).trim_start_matches("www.")) };
            let mode = if p.flag_at("automation/enabled") { p.get("automation/mode").as_str().unwrap_or("") } else { "" };
            let auto = match mode { "time" => "By the clock", "location" => "Sunset to sunrise", "system" => "Like Windows", _ => "By hand" };

            // all of it, and this website
            l.texts.push(Text { at: [58, 11, 170, 23], text: "Lighting".into(), ink: Ink::Title });
            l.add(What::Power, Look::Switch(false), [232, 17, 50, 34], "All websites").on = on;
            let look = if theme["mode"] == 1 { "Dark" } else { "Light" };
            l.add(What::Go(Panel::Auto), Look::Link, [54, 34, 170, 24], &match (mode, hour) {
                _ if !on => "Off".into(),
                ("", true) => format!("{look} pages"), ("", false) => "Original pages".into(),
                ("time", true) => format!("{look} until the morning"), ("time", false) => format!("{look} from the evening"),
                ("location", true) => format!("{look} until sunrise"), ("location", false) => format!("{look} from sunset"),
                (_, true) => format!("{look}, like Windows"), (_, false) => "Original, like Windows".into(),
            });
            let (allows, takes, tuned) = (p.allows(&url), p.takes(&url, own), p.is_tuned(&url));
            if lit {
                // above the card, so before it
                l.add(What::Peek, Look::Round(icons::EYE), [LEFT + WIDE - 90, 104, 30, 30], "Hold to see the original colours");
            }
            let c = l.add(What::Site, Look::Switch(true), [LEFT, 94, WIDE, 50], &site);
            (c.on, c.off) = (if hour { takes } else { allows }, closed);
            c.note = match () {
                _ if self.dark.peek => "Its own colours",
                _ if closed => "Always keeps its own colours",
                _ if !allows => "Keeps its own colours",
                _ if !on => "Changed while this is on",
                _ if hour && takes => if theme["mode"] == 0 { "In calmer light colours" } else { "Darkened" },
                _ if hour => if tuned { "Dark by itself, adjusted" } else { "Dark by itself, sliders work" },
                _ if tuned => "Adjusted by the sliders",
                _ => "In its own colours",
            }.into();

            if let Some(panel) = self.dark.panel {
                l.add(What::Back, Look::Round(icons::BACK), [LEFT, 152, 32, 32], "Back");
                l.texts.push(Text { at: [50, 152, 200, 32], text: match panel { Panel::Sites => "Websites", Panel::Auto => "When pages are dark", Panel::All => "Colours and more" }.into(), ink: Ink::Name });
                return match panel {
                    Panel::Sites => {
                        l.switch(192, What::Tick("enabledByDefault"), "For every website", "Off: only for those in your list", p.flag("enabledByDefault"));
                        l.switch(244, What::Tick("detectDarkTheme"), "Don't darken dark websites", "Those with a dark look of their own", p.flag("detectDarkTheme"));
                        l.line(298, What::Key(Action::DarkPage), icons::COMMAND, "Shortcut key", key(Action::DarkPage));
                    }
                    Panel::Auto => {
                        l.switch(188, What::Auto("time"), "By the clock", "Dark between these hours", mode == "time");
                        l.write(What::Time("activation"), [LEFT, 238, 134, 32], "18:00");
                        l.write(What::Time("deactivation"), [LEFT + 142, 238, 134, 32], "9:00");
                        l.switch(280, What::Auto("location"), "Sunset to sunrise", "For the place below", mode == "location");
                        l.write(What::Place("latitude"), [LEFT, 330, 134, 32], "Latitude");
                        l.write(What::Place("longitude"), [LEFT + 142, 330, 134, 32], "Longitude");
                        l.switch(372, What::Auto("system"), "Like Windows", "While Windows is set to dark", mode == "system");
                        l.line(430, What::Key(Action::DarkAll), icons::COMMAND, "Shortcut key", key(Action::DarkAll));
                    }
                    Panel::All => {
                        l.switch(188, What::Tick("enableForPDF"), "PDF files", "Give them a dark background too", p.flag("enableForPDF"));
                        l.switch(240, What::ThemeTick("styleSystemControls"), "Plain buttons and boxes", "Darken those that have no style", theme["styleSystemControls"] == true);
                        for (x, key, name) in [(LEFT, colors(theme).0, "Background"), (LEFT + 142, colors(theme).1, "Text")] {
                            l.texts.push(Text { at: [x + 12, 298, 120, 18], text: name.into(), ink: Ink::Note });
                            l.write(What::Color(key), [x, 318, 134, 32], "#181a1b");
                            let edit = l.controls.last_mut().unwrap();
                            edit.at = [x + 24, 318, 110, 32];
                            let color = theme[key].as_str().and_then(|c| u32::from_str_radix(c.trim_start_matches('#'), 16).ok()).unwrap_or(0);
                            l.spots.push(([x + 10, 326, 16, 16], color));
                        }
                        l.add(What::Reset, Look::Button, [LEFT, 364, WIDE, 34], "Set everything back");
                    }
                };
            }

            for (i, name) in ["Filter", "Site list", "More"].into_iter().enumerate() {
                l.add(What::Tab(i), Look::Tab, [LEFT + 92 * i as i32, 150, 92, 34], name).on = i == self.dark.tab;
            }
            let slide = |l: &mut Layout, y, i: usize| {
                let s = &SLIDES[i];
                let v = self.dark.drag.filter(|d| d.0 == i).map_or(theme[s.key].as_f64().unwrap_or(s.usual), |d| d.1);
                l.texts.push(Text { at: [LEFT + 12, y, 150, 20], text: s.name.into(), ink: Ink::Name });
                l.texts.push(Text { at: [LEFT + 164, y, WIDE - 176, 20], text: s.text(v), ink: Ink::Value });
                l.add(What::Less(i), Look::Round(icons::MINUS), [LEFT + 5, y + 20, 26, 26], &format!("{}: less", s.name)).off = v <= s.min;
                let bar = l.add(What::Bar(i), Look::Bar, [LEFT + 32, y + 20, WIDE - 64, 26], s.name);
                bar.note = s.text(v);
                l.add(What::More(i), Look::Round(icons::PLUS), [LEFT + WIDE - 31, y + 20, 26, 26], &format!("{}: more", s.name)).off = v >= s.max;
            };
            match self.dark.tab {
                0 => {
                    let now = hour.then(|| theme["mode"] == 1);
                    for (i, (look, name)) in [(None, "Original"), (Some(true), "Dark"), (Some(false), "Light")].into_iter().enumerate() {
                        l.add(What::Mode(look), Look::Page, [LEFT + 94 * i as i32, 194, 88, 58], name).on = look == now;
                    }
                    (0..TEXT).for_each(|i| slide(&mut l, 260 + 46 * i as i32, i));
                    let c = l.add(What::Only, Look::Switch(false), [LEFT, 492, WIDE, 40], &format!("Only for {}", if closed { "this page" } else { &site }));
                    (c.on, c.off) = (p.has_own_theme(&url), closed);
                }
                1 => {
                    let listed = !p.flag("enabledByDefault");
                    l.parts(192, &["All but these", "Only these"], listed as usize, |i| What::Invert(i == 1));
                    l.write(What::Sites(listed), [LEFT, 234, WIDE, 266], "google.com/maps");
                    l.texts.push(Text { at: [LEFT + 12, 508, WIDE - 16, 18], text: if hour { format!("One on each line. {} adds this one", key(Action::DarkPage)) } else { "One on each line".into() }, ink: Ink::Note });
                }
                _ => {
                    l.add(What::UseFont, Look::Switch(false), [LEFT, 184, WIDE, 36], "Another font").on = theme["useFont"] == true;
                    l.add(What::Font, Look::Pick, [LEFT, 222, WIDE, 34], theme["fontFamily"].as_str().unwrap_or("")).on = theme["useFont"] == true;
                    if self.dark.picks_font {
                        l.boxes.push(([LEFT, 260, WIDE, 220], Some(What::Fonts)));
                        l.add(What::Fonts, Look::Box, [LEFT + 5, 266, WIDE - 10, 208], "Fonts");
                        return;
                    }
                    slide(&mut l, 262, TEXT);
                    l.texts.push(Text { at: [LEFT + 12, 324, WIDE - 24, 18], text: "How pages are darkened".into(), ink: Ink::Note });
                    let room = self.dz(26);
                    l.shares(345, &ENGINES.map(|e| e.1), &ENGINES.map(|e| self.width_of(e.1, self.dark.fonts[0]) + room), ENGINES.iter().position(|e| theme["engine"] == e.0).unwrap_or(0), What::Engine);
                    l.line(394, What::Go(Panel::Auto), icons::CLOCK, "When pages are dark", auto);
                    l.line(430, What::Go(Panel::Sites), icons::GLOBE, "Websites", if p.flag("enabledByDefault") { "All" } else { "Only my list" });
                    l.line(466, What::Go(Panel::All), icons::SLIDERS, "Colours and more", "");
                }
            }
        });
        l
    }

    /// What a box says when it is new.
    fn dark_text(&self, what: What) -> String {
        dark::with(|p| match what {
            What::Sites(listed) => p.list(if listed { "enabledFor" } else { "disabledFor" }).join("\r\n"),
            What::Time(key) => p.get(&format!("time/{key}")).as_str().unwrap_or("").into(),
            What::Place(key) => p.get(&format!("location/{key}")).as_f64().map_or(String::new(), |v| format!("{v}°")),
            What::Color(key) => p.theme(&self.dark_url())[key].as_str().unwrap_or("").into(),
            _ => String::new(),
        })
    }

    /// Bring the pop-up in line with the choices, if it is open. What is still there stays, and keeps the keyboard.
    pub(super) fn show_dark(&mut self) {
        let popup = self.dark.popup;
        if popup.is_invalid() {
            return;
        }
        let mut new = self.dark_layout();
        self.keep_dark_text(|c| !new.controls.iter().any(|n| n.what == c.what));
        for old in std::mem::take(&mut self.dark.layout.controls) {
            // two of them can lead to the same panel
            match new.controls.iter_mut().find(|n| n.what == old.what && n.at[2..] == old.at[2..]) {
                Some(n) => {
                    n.h = old.h;
                    if n.at != old.at {
                        let r = rect(n.at, |v| self.dz(v)); // no box to type in does that
                        let _ = unsafe { SetWindowPos(n.h, None, r.left + 1, r.top + 1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
                    }
                }
                None => unsafe {
                    let _ = DestroyWindow(label_of(old.h));
                    let _ = DestroyWindow(old.h);
                },
            }
        }
        for c in &mut new.controls {
            let (class, style, kind) = match c.what {
                What::Sites(listed) => (w!("EDIT"), if dark::with(|p| p.list(if listed { "enabledFor" } else { "disabledFor" }).len()) > 11 { WS_VSCROLL.0 } else { 0 } | (ES_MULTILINE | ES_WANTRETURN | ES_AUTOVSCROLL | ES_AUTOHSCROLL) as u32, LINES_BOX),
                What::Time(_) | What::Place(_) | What::Color(_) => (w!("EDIT"), (ES_CENTER | ES_AUTOHSCROLL) as u32, LINE_BOX),
                What::Fonts => (w!("LISTBOX"), WS_VSCROLL.0 | (LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT | LBS_OWNERDRAWFIXED) as u32, LIST),
                What::Bar(_) => (w!("BUTTON"), BS_OWNERDRAW as u32, BAR),
                What::Peek => (w!("BUTTON"), BS_OWNERDRAW as u32, HOLD),
                _ => (w!("BUTTON"), BS_OWNERDRAW as u32, BUTTON),
            };
            let is_box = kind == LINE_BOX || kind == LINES_BOX;
            unsafe {
                if c.h.is_invalid() {
                    let mut r = rect(c.at, |v| self.dz(v));
                    if is_box {
                        // what is behind it is drawn by the pop-up
                        let (x, y) = (self.dz(10), if kind == LINE_BOX { self.dz(6) } else { self.dz(8) });
                        r = RECT { left: r.left + x, right: r.right - if kind == LINE_BOX { x } else { self.dz(4) }, top: r.top + y, bottom: r.bottom - y };
                    }
                    let text = HSTRING::from(if is_box { self.dark_text(c.what) } else { c.said() });
                    let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), class, &text, WS_CHILD | WS_TABSTOP | WS_CLIPSIBLINGS | WINDOW_STYLE(style), r.left + 1, r.top + 1, r.right - r.left, r.bottom - r.top, Some(popup), None, None, None) else { continue };
                    let _ = SetWindowSubclass(h, Some(control_proc), 1, kind);
                    SendMessageW(h, WM_SETFONT, Some(WPARAM(self.dark.fonts[0].0 as usize)), Some(LPARAM(0)));
                    if let Some(name) = c.what.said() {
                        let label = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), &HSTRING::from(name), WS_CHILD, 0, 0, 0, 0, Some(popup), None, None, None).unwrap_or_default();
                        SetWindowLongPtrW(h, GWLP_USERDATA, label.0 as isize);
                    }
                    if kind == LIST {
                        let row = self.dz(26);
                        SendMessageW(h, LB_SETITEMHEIGHT, None, Some(LPARAM(row as isize)));
                        let _ = SetWindowPos(h, None, 0, 0, r.right - r.left, 8 * row, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
                        let now = dark::with(|p| p.theme(&self.dark_url())["fontFamily"].as_str().unwrap_or("").to_string());
                        for f in fonts() {
                            let i = SendMessageW(h, LB_ADDSTRING, None, Some(LPARAM(HSTRING::from(&f).as_ptr() as isize)));
                            if f == now {
                                SendMessageW(h, LB_SETCURSEL, Some(WPARAM(i.0 as usize)), None);
                            }
                        }
                        let _ = SetFocus(Some(h));
                    }
                    if self.theme.dark && (kind == LIST || kind == LINES_BOX) {
                        let _ = SetWindowTheme(h, w!("DarkMode_Explorer"), None);
                    }
                    c.h = h;
                } else if !is_box && window_text(c.h) != c.said() {
                    let _ = SetWindowTextW(c.h, &HSTRING::from(c.said()));
                }
                let _ = EnableWindow(c.h, !c.off);
            }
        }
        // in the order of the Tab key. New ones show only now, or they draw themselves half made.
        let mut after = HWND_TOP;
        for (h, show) in new.controls.iter().flat_map(|c| [(label_of(c.h), SET_WINDOW_POS_FLAGS(0)), (c.h, SWP_SHOWWINDOW)]).filter(|h| !h.0.is_invalid()) {
            let _ = unsafe { SetWindowPos(h, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | show) };
            after = h;
        }
        self.dark.layout = new;
        let Some((i, _)) = self.dark.drag else {
            let _ = unsafe { RedrawWindow(Some(popup), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN) };
            return;
        };
        // only what a slider changes, to keep up with the mouse
        let _ = unsafe { InvalidateRect(Some(popup), None, false) };
        for c in self.dark.layout.controls.iter().filter(|c| c.look == Look::Page || [What::Bar(i), What::Less(i), What::More(i)].contains(&c.what)) {
            let _ = unsafe { InvalidateRect(Some(c.h), None, false) };
        }
    }

    /// Take over what was typed, from the boxes that `which` picks.
    fn keep_dark_text(&mut self, which: impl Fn(&Control) -> bool) {
        let url = self.dark_url();
        let mut changed = false;
        for c in self.dark.layout.controls.iter().filter(|c| which(c)) {
            if !matches!(c.what, What::Sites(_) | What::Time(_) | What::Place(_) | What::Color(_)) {
                continue;
            }
            let (text, was) = (window_text(c.h), self.dark_text(c.what));
            if text == was {
                continue;
            }
            changed = true;
            dark::with(|p| match c.what {
                What::Sites(listed) => {
                    let mut all: Vec<&str> = text.lines().map(str::trim).filter(|s| is_entry(s)).collect();
                    let mut seen = std::collections::HashSet::new();
                    all.retain(|s| seen.insert(*s));
                    p.set(if listed { "enabledFor" } else { "disabledFor" }, all.into());
                }
                What::Time(key) => if let Some(t) = read_time(&text) { p.set(&format!("time/{key}"), t.into()) },
                What::Place(key) => {
                    let most = if key == "latitude" { 90. } else { 180. };
                    let v = text.trim().trim_end_matches('°').replace(',', ".").parse::<f64>().unwrap_or(0.).clamp(-most, most);
                    p.set(&format!("location/{key}"), if text.trim().is_empty() { Value::Null } else { v.into() });
                }
                What::Color(key) => if let Some(t) = read_color(&text) { p.change_theme(&url, key, t.into()) },
                _ => {}
            });
            let _ = unsafe { SetWindowTextW(c.h, &HSTRING::from(self.dark_text(c.what))) };
        }
        if changed {
            self.sync_pages();
            self.repaint();
        }
    }

    pub(super) fn dark_event(&mut self, input: Input) {
        let find = |a: &Self, h: HWND| a.dark.layout.controls.iter().find(|c| c.h == h).cloned();
        match input {
            Input::Close => self.close_dark(false),
            Input::Escape if self.dark.picks_font => self.dark_goes(|d| d.picks_font = false),
            Input::Escape if self.dark.panel.is_some() => self.dark_goes(|d| d.panel = None),
            Input::Escape => self.close_dark(true),
            Input::Hot(h) => {
                let was = std::mem::replace(&mut self.dark.hot, h);
                // the card says what the eye on it does
                let card = self.dark.layout.controls.iter().filter(|c| matches!(c.what, What::Site | What::Peek)).map(|c| c.h);
                for h in [was, h].into_iter().chain(card).filter(|h| !h.is_invalid()) {
                    let _ = unsafe { InvalidateRect(Some(h), None, false) };
                }
            }
            Input::Press(h) => if let Some(c) = find(self, h) { self.dark_press(c.what) },
            Input::Left(h) => {
                self.keep_dark_text(|c| c.h == h);
                self.show_dark();
            }
            Input::Step(h, by) => if let Some(Control { what: What::Bar(i), .. }) = find(self, h) { self.dark_slide(i, by) },
            Input::Usual(h) => if let Some(Control { what: What::Bar(i), .. }) = find(self, h) { self.dark_theme(SLIDES[i].key, SLIDES[i].json(SLIDES[i].usual)) },
            Input::Peek(on) => if self.dark.peek != on {
                self.dark.peek = on;
                if on {
                    self.in_sight(|p| p.peek(true));
                } else {
                    self.tabs.iter().filter_map(Tab::page).for_each(|p| p.peek(false)); // another tab can be in front now
                }
                self.show_dark();
            },
            Input::Drag(h, x) => if let Some(Control { what: What::Bar(i), at, .. }) = find(self, h) {
                let (s, edge) = (&SLIDES[i], self.dz(KNOB));
                let v = s.fit(s.min + (s.max - s.min) * (x - edge) as f64 / (self.dz(at[2]) - 2 * edge) as f64);
                if self.dark.drag != Some((i, v)) {
                    self.light();
                    self.dark_goes(|d| d.drag = Some((i, v)));
                    self.dark_live(s.key, s.json(v));
                }
            },
            Input::Drop => if let Some((i, v)) = self.dark.drag.take() { self.dark_theme(SLIDES[i].key, SLIDES[i].json(v)) },
            Input::FontPicked => {
                let Some(c) = self.dark.layout.controls.iter().find(|c| c.what == What::Fonts) else { return };
                let i = unsafe { SendMessageW(c.h, LB_GETCURSEL, None, None).0 };
                let mut name = [0u16; 64];
                let n = if i < 0 { 0 } else { unsafe { SendMessageW(c.h, LB_GETTEXT, Some(WPARAM(i as usize)), Some(LPARAM(name.as_mut_ptr() as isize))).0.max(0) as usize } };
                self.dark_goes(|d| d.picks_font = false);
                if n > 0 {
                    let url = self.dark_url();
                    dark::with(|p| p.change_theme(&url, "useFont", true.into()));
                    self.dark_theme("fontFamily", String::from_utf16_lossy(&name[..n]).into());
                }
            }
        }
    }

    /// Another part of the pop-up shows.
    fn dark_goes(&mut self, to: impl FnOnce(&mut DarkMenu)) {
        to(&mut self.dark);
        self.show_dark();
        // the control that was pressed can be gone
        unsafe {
            if !self.dark.popup.is_invalid() && (GetFocus().is_invalid() || GetFocus() == self.dark.popup) {
                if let Some(c) = self.dark.layout.controls.iter().find(|c| if self.dark.panel.is_some() { c.at[1] > SKY + 56 } else { !c.off }) {
                    let _ = SetFocus(Some(c.h));
                }
            }
        }
    }

    /// The pages in sight follow a slider while it moves. Nothing is kept yet.
    fn dark_live(&self, key: &str, to: Value) {
        let mut now = dark::with(|p| p.theme(&self.dark_url()).clone());
        now[key] = to;
        self.in_sight(|p| p.darken_live(&now, key != "vibrance"));
    }

    /// The page in front, and what is beside it if it has the same colours.
    fn in_sight(&self, what: impl Fn(&Page)) {
        let theme = dark::with(|p| p.theme(&self.dark_url()).clone());
        let beside = self.beside();
        let seen = self.tabs.iter().enumerate().filter(|(i, t)| *i == self.active || beside.contains(&t.id));
        for (_, t) in seen.filter(|(_, t)| dark::with(|p| *p.theme(&t.url) == theme)) {
            if let Some(page) = t.page() {
                what(page);
            }
        }
    }

    fn dark_theme(&mut self, key: &str, to: Value) {
        let url = self.dark_url();
        dark::with(|p| {
            p.light();
            p.change_theme(&url, key, to);
        });
        self.dark_changed();
    }

    /// A slider that moves while all is off would do nothing.
    fn light(&mut self) {
        if !dark::with(|p| p.flag("lighting")) {
            dark::with(|p| p.light());
            self.dark_changed();
        }
    }

    fn dark_slide(&mut self, i: usize, by: i32) {
        let (s, url) = (&SLIDES[i], self.dark_url());
        let now = dark::with(|p| p.theme(&url)[s.key].as_f64().unwrap_or(s.usual));
        self.dark_theme(s.key, s.json(s.fit(now + by as f64 * s.step)));
    }

    fn dark_press(&mut self, what: What) {
        let url = self.dark_url();
        let flip = |key: &str| dark::with(|p| p.set(key, (!p.flag(key)).into()));
        match what {
            What::Site => {
                let dark = self.dark_hour();
                return self.light_site(&url, dark);
            }
            What::Go(panel) => return self.dark_goes(|d| (d.panel, d.picks_font) = (if d.panel == Some(panel) { None } else { Some(panel) }, false)),
            What::Back => return self.dark_goes(|d| d.panel = None),
            What::Tab(i) => return self.dark_goes(|d| (d.tab, d.picks_font) = (i, false)),
            What::Font => return self.dark_goes(|d| d.picks_font = !d.picks_font),
            What::Power => flip("lighting"),
            What::Mode(look) => {
                if look.is_some() != self.dark_hour() {
                    self.change_setting(Setting::Darken, look.is_some() as usize);
                }
                if let Some(dark) = look {
                    return self.dark_theme("mode", (dark as i32).into());
                }
                dark::with(|p| p.light());
            }
            What::Engine(i) => return self.dark_theme("engine", ENGINES[i].0.into()),
            What::UseFont | What::ThemeTick(_) => {
                let key = if let What::ThemeTick(k) = what { k } else { "useFont" };
                let was = dark::with(|p| p.theme(&url)[key] == true);
                return self.dark_theme(key, (!was).into());
            }
            What::Less(i) => return self.dark_slide(i, -1),
            What::More(i) => return self.dark_slide(i, 1),
            What::Key(a) => {
                self.close_dark(false);
                return self.handle(Ev::AskKey(a));
            }
            What::Only => dark::with(|p| p.switch_own_theme(&url)),
            What::Invert(listed) => dark::with(|p| p.set("enabledByDefault", (!listed).into())),
            What::Tick(key) => flip(key),
            What::Auto(mode) => dark::with(|p| {
                let on = !(p.flag_at("automation/enabled") && p.get("automation/mode") == mode);
                p.set("automation", json!({ "enabled": on, "mode": if on { mode } else { "" }, "behavior": "OnOff" }));
            }),
            What::Reset => {
                self.undo = Some(Undo::Dark(dark::with(|p| p.swap(None))));
                self.say_with("Lighting is as it came. Its lists of websites stay.".into(), "Undo", Ev::Undo);
            }
            What::Bar(_) | What::Peek | What::Sites(_) | What::Fonts | What::Time(_) | What::Place(_) | What::Color(_) => return,
        }
        self.dark_changed();
    }

    // ---- drawing ----

    /// Whether it is night in the pop-up: pages are dark, and nobody asked for plain colours.
    fn night(&self) -> bool {
        !self.theme.plain() && self.darkens() && dark::with(|p| p.theme(&self.dark_url())["mode"] == 1)
    }

    /// Night over the sea while pages are dark, and else a calm day. `left` and `top`: where in it `dc` begins.
    fn draw_sky(&self, dc: HDC, left: i32, top: i32) {
        let (th, night, on, s) = (&self.theme, self.night(), dark::with(|p| p.flag("lighting")), self.dz(100) as f32 / 100.);
        let (wide, high) = (self.dz(SIZE.0) + 2, self.dz(SKY));
        let all = RECT { left: -left, top: -top, right: wide - left, bottom: high - top };
        if th.plain() {
            fill(dc, all, th.bar);
            return self.icon_of(dc, if self.darkens() { icons::MOON } else { icons::SUN }, if on { th.accent_text } else { th.dim }, RECT { left: self.dz(18) - left, right: self.dz(48) - left, top: self.dz(20) - top, bottom: self.dz(50) - top }, self.dz(24));
        }
        let (upper, lower) = if night { (mix(0x0b1030, th.accent, 0.08), mix(0x262c5e, th.accent, 0.38)) } else { (mix(th.field, th.accent, 0.06), mix(th.field, th.accent, 0.2)) };
        blend(dc, all, 0, true, &[upper, lower]);
        let (x, y) = (|v: f32| v * s - left as f32, |v: f32| v * s - top as f32);
        let mut g = std::ptr::null_mut();
        unsafe {
            GdipCreateFromHDC(dc, &mut g);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            let paint = |color: u32, shape: &dyn Fn(*mut GpBrush)| {
                let mut brush = std::ptr::null_mut();
                GdipCreateSolidFill(color, &mut brush);
                shape(brush as _);
                GdipDeleteBrush(brush as _);
            };
            let dot = |cx: f32, cy: f32, r: f32, color: u32| paint(color, &|b| { GdipFillEllipse(g, b, x(cx - r), y(cy - r), 2. * r * s, 2. * r * s); });
            if night {
                for r in [30., 24., 19.] {
                    dot(33., 34., r, 0x10fff3d0);
                }
                for (cx, cy, r, light) in STARS {
                    dot(cx, cy, r, light << 24 | 0xffffff);
                }
            }
            // two rows of waves, the front one in the colour of the menu
            for (high, rise, turn, color) in [(68., 7., 1., mix(lower, th.accent, if night { 0.22 } else { 0.16 })), (77., 6., -1., th.bar)] {
                let mut path = std::ptr::null_mut();
                GdipCreatePath(FillModeAlternate, &mut path);
                let end = SIZE.0 as f32 + 4.;
                let half = end / 2.;
                for (from, up) in [(0., turn), (half, -turn)] {
                    GdipAddPathBezier(path, x(from), y(high), x(from + half * 0.36), y(high - rise * up * 1.35), x(from + half * 0.64), y(high - rise * up * 1.35), x(from + half), y(high));
                }
                let low = y(SKY as f32 + if color == th.bar { 3. } else { -2. }); // the front one hides the edges of all behind it
                GdipAddPathLine(path, x(end), low, x(0.), low);
                GdipClosePathFigure(path);
                paint(0xff000000 | color, &|b| { GdipFillPath(g, b, path); });
                GdipDeletePath(path);
            }
            GdipDeleteGraphics(g);
        }
        let moon = RECT { left: self.dz(18) - left, right: self.dz(48) - left, top: self.dz(19) - top, bottom: self.dz(49) - top };
        if night { self.icon_of(dc, icons::MOON_ON, MOONLIGHT, moon, self.dz(30)) } else { self.icon_of(dc, icons::SUN, if on { SUNLIGHT } else { th.dim }, moon, self.dz(28)) }
    }

    /// Off screen first, so that nothing flickers while a slider moves.
    fn draw_dark_back(&self, screen: HDC, h: HWND) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(h, &mut r) };
        let d = DRAWITEMSTRUCT { hDC: screen, rcItem: r, ..Default::default() };
        self.off_screen(&d, |dc, _| self.draw_dark_all(dc));
        unsafe { self.draw_frame(h) };
    }

    fn draw_dark_all(&self, dc: HDC) {
        let (d, th) = (&self.dark, &self.theme);
        let z = |at| {
            let r = rect(at, |v| self.dz(v));
            RECT { left: r.left + 1, top: r.top + 1, right: r.right + 1, bottom: r.bottom + 1 }
        };
        fill(dc, z([-1, -1, SIZE.0 + 2, SIZE.1 + 2]), th.bar);
        self.draw_sky(dc, 0, 0);
        let night = self.night();
        let now = unsafe { GetFocus() };
        let now = d.layout.controls.iter().find(|c| c.h == now).map(|c| c.what);
        for (at, what) in &d.layout.boxes {
            fill_round(dc, z(*at), self.dz(8), th.field);
            if what.is_some() {
                let (wide, color) = if *what == now { (2, th.accent_text) } else { (1, th.control) };
                ring(dc, z(*at), self.dz(8), self.dz(wide).max(1), color);
            }
        }
        for (at, color) in &d.layout.spots {
            // one as dark as what is behind it still has an edge
            fill_round(dc, z([at[0] - 1, at[1] - 1, at[2] + 2, at[3] + 2]), self.dz(9), th.off);
            fill_round(dc, z(*at), self.dz(8), *color);
        }
        for t in &d.layout.texts {
            let (font, color, flags) = match t.ink {
                Ink::Title => (2, if night { 0xffffff } else { th.text }, DT_LEFT),
                Ink::Name => (0, th.text, DT_LEFT),
                Ink::Value => (1, th.dim, DT_RIGHT),
                Ink::Note => (1, th.dim, DT_LEFT),
            };
            self.label(dc, &t.text, d.fonts[font], color, z(t.at), flags);
        }
    }

    /// The picture of the website in front.
    fn draw_dark_site(&self, dc: HDC, r: RECT) {
        let (th, size) = (&self.theme, self.dz(20));
        fill_round(dc, r, self.dz(8), th.control);
        let inner = RECT { left: (r.left + r.right - size) / 2, top: (r.top + r.bottom - size) / 2, right: (r.left + r.right + size) / 2, bottom: (r.top + r.bottom + size) / 2 };
        let url = self.dark_url();
        if let Some(face) = self.face(pages::short(&url), size) {
            self.draw_face(dc, face, inner.left, inner.top);
        } else if let Some(t) = self.front().filter(|t| t.is_site() && !t.icon.is_invalid()) {
            // that of a new website is only in its tab
            let (size, by) = (self.dz(16), self.dz(2));
            let _ = unsafe { DrawIconEx(dc, inner.left + by, inner.top + by, t.icon, size, size, 0, None, DI_NORMAL) };
        } else if let Some(pages::Badge::Letter(c)) = pages::initial(&url) {
            self.label(dc, c.encode_utf8(&mut [0; 4]), self.dark.fonts[0], th.text, r, DT_CENTER);
        } else {
            self.icon_of(dc, icons::GLOBE, th.dim, inner, self.dz(16));
        }
    }

    /// The colours of a page and its text in one of the looks, and what the sliders make of another colour.
    fn dark_page(&self, look: Option<bool>) -> (u32, u32, impl Fn(u32) -> u32) {
        let (theme, drag) = (dark::with(|p| p.theme(&self.dark_url()).clone()), self.dark.drag);
        let sliders = std::array::from_fn(|i| drag.filter(|d| d.0 == i).map_or(theme[SLIDES[i].key].as_f64().unwrap_or(SLIDES[i].usual), |d| d.1) / 100.);
        let tone = move |c| toned(c, sliders);
        let Some(dark) = look else { return (tone(0xffffff), tone(0x202124), tone) };
        let (page, text) = colors(&json!({ "mode": dark as i32 }));
        let of = |key: &str| tone(theme[key].as_str().and_then(|c| u32::from_str_radix(c.trim_start_matches('#'), 16).ok()).unwrap_or(0x808080));
        (of(page), of(text), tone)
    }

    /// The grey words in an empty box.
    fn draw_dark_hint(&self, h: HWND) {
        let Some(c) = self.dark.layout.controls.iter().find(|c| c.h == h).filter(|_| unsafe { GetWindowTextLengthW(h) } == 0) else { return };
        unsafe {
            let mut r = RECT::default();
            SendMessageW(h, EM_GETRECT, None, Some(LPARAM(&mut r as *mut _ as isize)));
            let _ = HideCaret(Some(h));
            let dc = GetDC(Some(h));
            r.bottom = r.top + self.dz(18);
            self.label(dc, &c.name, self.dark.fonts[1], self.theme.dim, r, DT_NOCLIP | if matches!(c.what, What::Sites(_)) { DT_LEFT } else { DT_CENTER });
            ReleaseDC(Some(h), dc);
            let _ = ShowCaret(Some(h));
        }
    }

    /// A font in the list.
    fn draw_dark_font(&self, d: &DRAWITEMSTRUCT) {
        let mut name = [0u16; 64]; // Windows allows 31 in the name of a font
        let n = unsafe { SendMessageW(d.hwndItem, LB_GETTEXT, Some(WPARAM(d.itemID as usize)), Some(LPARAM(name.as_mut_ptr() as isize))).0 };
        let (th, now) = (&self.theme, d.itemState.0 & ODS_SELECTED.0 != 0);
        let name = String::from_utf16_lossy(&name[..n.max(0) as usize]);
        let chosen = dark::with(|p| p.theme(&self.dark_url())["fontFamily"] == name.as_str());
        self.off_screen(d, |dc, r| {
            fill(dc, r, th.field);
            if now {
                fill_round(dc, r, self.dz(6), th.control);
            }
            self.label(dc, &name, self.dark.fonts[0], th.text, RECT { left: self.dz(7), right: r.right - self.dz(28), ..r }, DT_LEFT);
            if chosen {
                self.icon_of(dc, icons::CHECK, th.accent_text, RECT { left: r.right - self.dz(26), ..r }, self.dz(14));
            }
        });
    }

    fn draw_dark(&self, d: &DRAWITEMSTRUCT) {
        if d.CtlType == ODT_LISTBOX {
            return self.draw_dark_font(d);
        }
        if let Some(c) = self.dark.layout.controls.iter().find(|c| c.h == d.hwndItem) {
            let keys = d.itemState.0 & ODS_FOCUS.0 != 0 && d.itemState.0 & ODS_NOFOCUSRECT.0 == 0;
            let down = d.itemState.0 & ODS_SELECTED.0 != 0;
            self.off_screen(d, |dc, r| self.draw_dark_on(dc, r, c, keys, down));
        }
    }

    fn draw_dark_on(&self, dc: HDC, r: RECT, c: &Control, keys: bool, down: bool) {
        let sky = c.at[1] < SKY;
        let night = sky && self.night();
        let (z, f, th) = (|v| self.dz(v), &self.dark.fonts, &self.theme);
        let hot = (self.dark.hot == c.h || down) && !c.off;
        let ink = if c.off { th.off } else { th.text };
        let over = if down { th.control } else { th.hover };
        if sky {
            self.draw_sky(dc, z(c.at[0]) + 1, z(c.at[1]) + 1);
        } else {
            let card = c.what == What::Peek;
            let lit = card && self.dark.layout.controls.iter().any(|c| c.what == What::Site && c.h == self.dark.hot);
            fill(dc, r, match () { _ if lit => th.hover, _ if card => th.card, _ if c.look == Look::Part => th.field, _ => th.bar });
        }
        let inner = |left, right| RECT { left: r.left + z(left), right: r.right - z(right), ..r };
        match c.look {
            Look::Switch(card) => {
                // alone it is small: just the switch
                let named = r.right > z(100);
                if card || hot && named {
                    fill_round(dc, r, z(8), if hot { over } else { th.card });
                    if card {
                        ring(dc, r, z(8), z(1).max(1), th.control);
                    }
                }
                let (w, h) = (z(38), z(20));
                let (x, y) = (r.right - z(if named { 12 } else { 6 }) - w, (r.bottom - h) / 2);
                fill_round(dc, RECT { left: x, top: y, right: x + w, bottom: y + h }, h / 2, if c.off { th.control } else if night { MOONLIGHT } else if c.on { th.accent } else { th.off });
                let k = if c.on { x + w - h + z(3) } else { x + z(3) };
                fill_round(dc, RECT { left: k, top: y + z(3), right: k + h - z(6), bottom: y + h - z(3) }, h / 2, if night { 0x262c5e } else if th.dark && !c.on { th.text } else { th.card });
                if card {
                    self.draw_dark_site(dc, RECT { left: z(10), right: z(40), top: (r.bottom - z(30)) / 2, bottom: (r.bottom + z(30)) / 2 });
                }
                if named {
                    let eye = self.dark.layout.controls.iter().find(|e| card && e.what == What::Peek);
                    let note = if eye.is_some_and(|e| e.h == self.dark.hot) && !self.dark.peek { "Hold to see the original" } else { &c.note };
                    let text = inner(if card { 50 } else { 12 }, if eye.is_some() { 94 } else { 62 });
                    let name = if c.note.is_empty() { text } else { RECT { top: z(6), bottom: z(26), ..text } };
                    self.label(dc, &c.name, f[0], ink, name, DT_LEFT);
                    self.label(dc, note, f[1], if c.off { th.off } else { th.dim }, RECT { top: z(25), bottom: z(43), ..text }, DT_LEFT);
                }
            }
            Look::Part => {
                if c.on || hot {
                    fill_round(dc, r, z(6), if c.on { th.control } else { over });
                }
                self.label(dc, &c.name, f[0], if c.on { th.text } else { th.dim }, r, DT_CENTER);
            }
            Look::Page => {
                let What::Mode(look) = c.what else { return };
                let (page, text, tone) = self.dark_page(look);
                // inside its frame, which would have a second edge else
                fill_round(dc, RECT { left: r.left + 1, top: r.top + 1, right: r.right - 2, bottom: r.bottom - 2 }, z(10) - 1, page);
                self.label(dc, &c.name, f[0], text, RECT { left: z(10), right: r.right - z(if c.on { 22 } else { 4 }), top: z(5), bottom: z(29) }, DT_LEFT);
                for (wide, y) in [(34, 34), (24, 42)] {
                    fill_round(dc, RECT { left: z(10), right: z(10 + wide), top: z(y), bottom: z(y + 4) }, z(2), mix(page, text, 0.4));
                }
                blend(dc, RECT { left: r.right - z(36), right: r.right - z(10), top: z(32), bottom: z(48) }, z(4), false, &[tone(0x4f8dfd), tone(0xd16ba5), tone(0xffb35c)]);
                if c.on {
                    ring(dc, r, z(10), z(2), th.accent_text);
                    let mark = RECT { left: r.right - z(22), right: r.right - z(6), top: z(7), bottom: z(23) };
                    fill_round(dc, mark, z(8), th.accent);
                    self.icon_of(dc, icons::CHECK, th.card, mark, z(11));
                } else {
                    ring(dc, r, z(10), z(1).max(1), if hot { th.off } else { th.control });
                }
            }
            Look::Tab => {
                fill(dc, RECT { top: r.bottom - z(1), ..r }, th.control);
                if c.on {
                    let half = self.width_of(&c.name, f[0]) / 2 + z(8);
                    fill_round(dc, RECT { left: r.right / 2 - half, right: r.right / 2 + half, top: r.bottom - z(3), ..r }, z(2), th.accent_text);
                }
                self.label(dc, &c.name, f[0], if c.on || hot { th.text } else { th.dim }, r, DT_CENTER);
            }
            Look::Line(icon) => {
                if hot {
                    fill_round(dc, r, z(8), over);
                }
                self.icon_of(dc, icon, th.accent_text, RECT { left: z(12), right: z(28), ..r }, z(16));
                self.label(dc, &c.name, f[0], ink, inner(38, 90), DT_LEFT);
                self.label(dc, &c.note, f[1], th.dim, inner(150, 32), DT_RIGHT);
                self.icon_of(dc, icons::NEXT, th.dim, RECT { left: r.right - z(28), right: r.right - z(8), ..r }, z(16));
            }
            Look::Link => {
                let color = match () { _ if night && hot => 0xffffff, _ if night => 0xd5daf0, _ if hot => th.text, _ => th.dim };
                self.label(dc, &c.name, f[1], color, inner(4, 0), DT_LEFT);
                let left = self.width_of(&c.name, f[1]) + z(6);
                self.icon_of(dc, icons::NEXT, color, RECT { left, right: left + z(12), top: r.top + z(1), bottom: r.bottom + z(1) }, z(12));
            }
            Look::Round(icon) => {
                if hot {
                    fill_round(dc, r, r.bottom / 2, over);
                }
                self.icon_of(dc, icon, if c.off { th.off } else if hot { th.text } else { th.dim }, r, z(if r.bottom > z(28) { 16 } else { 14 }));
            }
            Look::Bar => {
                let What::Bar(i) = c.what else { return };
                let s = &SLIDES[i];
                let v = self.dark.drag.filter(|d| d.0 == i).map_or_else(|| dark::with(|p| p.theme(&self.dark_url())[s.key].as_f64().unwrap_or(s.usual)), |d| d.1);
                let (from, to, y) = (z(KNOB), r.right - z(KNOB), r.bottom / 2);
                let place = |v: f64| from + ((to - from) as f64 * (v - s.min) / (s.max - s.min)) as i32;
                let bar = |left, right, half, color| fill_round(dc, RECT { left, right, top: y - half, bottom: y + half }, half, color);
                let (x, usual) = (place(v), place(s.usual));
                let tints: &[u32] = match s.key {
                    _ if th.plain() => &[],
                    "brightness" => &[0x23262f, 0x8a8f9c, 0xfff2c4],
                    "contrast" => &[0x858a96, 0xa9adb8, 0xf4f5f8],
                    "vibrance" => &[0x8f949f, 0x8f949f, 0x7a86c8, 0xb04fd0, 0xff3d7f],
                    "sepia" => &[0x8f949f, 0xb08a55, 0xd98e32],
                    "grayscale" => &[0xe0608f, 0xe8a03c, 0x45b98f, 0x5a8bf0, 0x8a8f9c, 0x8a8f9c],
                    _ => &[],
                };
                if tints.is_empty() {
                    // the coloured part begins where nothing is changed
                    bar(from - z(2), to + z(2), z(2), th.off); // as the slider of the volume
                    bar(x.min(usual), x.max(usual), z(2), th.accent_text);
                } else {
                    let line = RECT { left: from - z(3), right: to + z(3), top: y - z(3), bottom: y + z(3) };
                    blend(dc, line, z(3), false, tints);
                    ring(dc, RECT { right: line.right + 1, bottom: line.bottom + 1, ..line }, z(3), 1, th.control);
                }
                if s.usual > s.min && v != s.usual {
                    bar(usual - z(1), usual + z(1), z(6), th.dim);
                }
                bar(x - z(KNOB), x + z(KNOB), z(KNOB), th.bar);
                let size = z(if hot || self.dark.drag.is_some_and(|d| d.0 == i) { KNOB } else { KNOB - 1 });
                bar(x - size, x + size, size, th.accent_text);
            }
            Look::Pick => {
                fill_round(dc, r, z(8), if hot { over } else { th.field });
                self.label(dc, &c.name, f[0], if c.on { ink } else { th.dim }, inner(12, 34), DT_LEFT);
                self.icon_of(dc, if self.dark.picks_font { icons::UP } else { icons::DOWN }, th.dim, RECT { left: r.right - z(30), right: r.right - z(10), ..r }, z(16));
            }
            Look::Button => {
                fill_round(dc, r, z(8), if hot { over } else { th.control });
                self.label(dc, &c.name, f[0], ink, r, DT_CENTER);
            }
            Look::Box => {}
        }
        if keys {
            let r = if c.look == Look::Link { RECT { right: self.width_of(&c.name, f[1]) + z(22), ..r } } else { r };
            ring(dc, r, z(8).min(r.bottom / 2), z(2), if night { 0xffffff } else { th.accent_text });
        }
    }
}

/// What the first `SLIDES` make of a colour, as the filters of a web page do. From 0 to 1, and 1 changes nothing in the first three.
fn toned(color: u32, [light, contrast, vivid, sepia, grey]: [f64; TEXT]) -> u32 {
    let c = [16, 8, 0].map(|at| (color >> at & 0xff) as f64);
    let to = |c: [f64; 3], m: [[f64; 3]; 3], part: f64| std::array::from_fn(|i| c[i] + part * (m[i][0] * c[0] + m[i][1] * c[1] + m[i][2] * c[2] - c[i]));
    let c: [f64; 3] = to(c, [[0.2126, 0.7152, 0.0722]; 3], 1. - vivid);
    let c = to(c, [[0.393, 0.769, 0.189], [0.349, 0.686, 0.168], [0.272, 0.534, 0.131]], sepia);
    let c: [f64; 3] = to(c, [[0.2126, 0.7152, 0.0722]; 3], grey);
    c.into_iter().fold(0, |all, v| all << 8 | (((v - 127.5) * contrast + 127.5) * light).clamp(0., 255.) as u32)
}

fn key(a: Action) -> &'static str {
    command(a).map_or("", |c| c.key())
}

/// The names of the two colours that count in the mode of this theme.
fn colors(theme: &Value) -> (&'static str, &'static str) {
    if theme["mode"] == 1 { ("darkSchemeBackgroundColor", "darkSchemeTextColor") } else { ("lightSchemeBackgroundColor", "lightSchemeTextColor") }
}

impl Layout {
    fn add(&mut self, what: What, look: Look, at: [i32; 4], name: &str) -> &mut Control {
        self.controls.push(Control { what, look, at, name: name.into(), note: String::new(), on: false, off: false, h: HWND::default() });
        self.controls.last_mut().unwrap()
    }

    fn switch(&mut self, y: i32, what: What, name: &str, note: &str, on: bool) {
        let c = self.add(what, Look::Switch(false), [LEFT, y, WIDE, 50], name);
        (c.note, c.on) = (note.into(), on);
    }

    fn line(&mut self, y: i32, what: What, icon: Icon, name: &str, note: &str) {
        self.add(what, Look::Line(icon), [LEFT, y, WIDE, 34], name).note = note.into();
    }

    /// Several next to each other, of which `now` is chosen.
    fn parts(&mut self, y: i32, names: &[&str], now: usize, what: impl Fn(usize) -> What) {
        self.shares(y, names, &vec![1; names.len()], now, what);
    }

    /// The same, each as wide as its share.
    fn shares(&mut self, y: i32, names: &[&str], wide: &[i32], now: usize, what: impl Fn(usize) -> What) {
        self.boxes.push(([LEFT, y, WIDE, 34], None));
        for (i, name) in names.iter().enumerate() {
            let at = |i: usize| 3 + (WIDE - 6) * wide[..i].iter().sum::<i32>() / wide.iter().sum::<i32>();
            self.add(what(i), Look::Part, [LEFT + at(i), y + 3, at(i + 1) - at(i), 28], name).on = i == now;
        }
    }

    /// A box to type in.
    fn write(&mut self, what: What, at: [i32; 4], hint: &str) {
        self.boxes.push((at, Some(what)));
        self.add(what, Look::Box, at, hint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_typed_is_understood() {
        assert_eq!(["18:00", "9", "9.5", "06:30 PM", "12 am", "25:00", ""].map(read_time), [Some("18:00".into()), Some("9:00".into()), Some("9:05".into()), Some("18:30".into()), Some("0:00".into()), None, None]);
        assert_eq!((read_color("181A1B"), read_color(" #ffffff"), read_color("red")), (Some("#181a1b".into()), Some("#ffffff".into()), None));
        assert!(["a.com", "google.com/maps", "*.b.org", "localhost:80"].into_iter().all(is_entry) && !["", ".com", "a..b", "a b"].into_iter().any(is_entry));
    }

    #[test]
    fn slides_stop_where_dark_reader_does() {
        let [b, .., t] = &SLIDES;
        assert_eq!((b.fit(97.6), b.fit(20.), b.fit(151.), t.fit(0.34)), (100., 50., 150., 0.3));
        assert_eq!([b.text(100.), b.text(85.), b.text(150.), t.text(0.3)], ["100%", "85%", "150%", "0.3 px"]);
        assert_eq!(t.text(0.), "Off");
        assert_eq!((toned(0x4f8dfd, [1., 1., 1., 0., 0.]), toned(0xffffff, [0.5, 1., 1., 0., 0.]), toned(0xff0000, [1., 1., 1., 0., 1.]), toned(0xff0000, [1., 1., 0., 0., 0.])), (0x4f8dfd, 0x7f7f7f, 0x363636, 0x363636));
        assert_eq!((b.json(85.).to_string(), t.json(0.3).to_string()), ("85".into(), "0.3".into()));
    }
}
