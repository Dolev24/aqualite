//! Extensions in the toolbar: the icons of those that are pinned, and the list under the puzzle piece, which tells the ones
//! that can see the open page from the rest.
use super::{draw::{fill, fill_round, ring}, icons::Icon, menus::{Item, clip}, *};
use crate::{ext::Facts, frames::{push_to, read_at, top}};
use std::sync::Once;
use windows::Win32::{System::LibraryLoader::GetModuleHandleW, UI::Shell::{DefSubclassProc, SetWindowSubclass}};

pub enum Input {
    /// `true`: the page gets the keyboard back.
    Close(bool),
    Key(VIRTUAL_KEY),
    Over(Option<(usize, Spot)>),
    Click(usize, Spot),
    /// The menu of the row at this place, or of the chosen one.
    Menu(Option<usize>),
    Hot(HWND),
    Press(HWND),
}

/// Where in a row the mouse is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spot { Name, Pin, Dots }

#[derive(Clone, PartialEq)]
enum Line {
    Head(&'static str, &'static str),
    /// Its id, name, whether it is on, and whether it is pinned.
    One(String, String, bool, bool),
}

impl Line {
    /// For a screen reader.
    fn said(&self) -> String {
        match self {
            Line::Head(title, note) => format!("{title}. {note}").trim_end_matches([' ', '.']).into(),
            Line::One(_, name, on, pinned) => format!("{name}{}{}", if *pinned { ", pinned" } else { "" }, if *on { "" } else { ", switched off" }),
        }
    }
}

#[derive(Default)]
pub(super) struct Exts {
    popup: HWND,
    list: HWND,
    /// The cross, and the two at the bottom.
    buttons: [HWND; 3],
    lines: Vec<Line>,
    facts: Vec<(String, Facts)>,
    over: Option<(usize, Spot)>,
    hot: HWND,
    /// The chosen row only shows for who uses the keys.
    keys: bool,
    /// A click on the button closes it too, and must not open it again.
    closed: Option<Instant>,
}

impl Exts {
    pub fn is_open(&self) -> bool {
        !self.popup.is_invalid()
    }
}

const CROSS: usize = 0;
const FIND: usize = 1;
/// At 100% scaling.
const WIDE: i32 = 330;

fn say(h: HWND, input: Input) {
    push_to(top(h), Ev::Exts(input));
}

extern "system" fn popup_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_SETCURSOR if crate::cursor::show(h, wp, lp) => return LRESULT(1),
            WM_ACTIVATE if wp.0 & 0xffff == 0 => say(h, Input::Close(false)),
            WM_CLOSE => {
                say(h, Input::Close(true));
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                read_at(top(h), |a| a.draw_exts_back(dc, h));
                let _ = EndPaint(h, &ps);
                return LRESULT(0);
            }
            WM_DRAWITEM => {
                read_at(top(h), |a| a.draw_exts(&*(lp.0 as *const DRAWITEMSTRUCT)));
                return LRESULT(1);
            }
            WM_COMMAND if lp.0 != 0 && matches!((wp.0 >> 16) as u32, BN_CLICKED | BN_DOUBLECLICKED) => say(h, Input::Press(HWND(lp.0 as _))),
            // Windows fills a button with this before it is drawn, and ours draw all of themselves
            WM_CTLCOLORBTN => return LRESULT(GetStockObject(NULL_BRUSH).0 as isize),
            WM_CTLCOLORLISTBOX => return LRESULT(read_at(top(h), |a| a.control_colors(HDC(wp.0 as _), false)).map_or_else(|| GetStockObject(NULL_BRUSH).0, |b| b.0) as isize),
            _ => {}
        }
        DefWindowProcW(h, msg, wp, lp)
    }
}

/// The list has 1 for `is_list`, a button 0.
extern "system" fn control_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, is_list: usize) -> LRESULT {
    let (list, at) = (is_list == 1, POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 });
    let spot = || if list { read_at(top(h), |a| a.ext_spot(at)).flatten() } else { None };
    unsafe {
        match msg {
            WM_SETCURSOR if crate::cursor::show(h, wp, lp) => return LRESULT(1),
            WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
                VK_ESCAPE => say(h, Input::Close(true)),
                VK_TAB => {
                    let popup = GetParent(h).unwrap_or_default();
                    let _ = SetFocus(GetNextDlgTabItem(popup, Some(h), GetKeyState(VK_SHIFT.0 as i32) < 0).ok());
                    say(h, Input::Key(VK_TAB));
                }
                VK_RETURN if !list => drop(SendMessageW(h, BM_CLICK, None, None)),
                k if list && [VK_RETURN, VK_SPACE, VK_UP, VK_DOWN, VK_HOME, VK_END, VK_PRIOR, VK_NEXT].contains(&k) => say(h, Input::Key(k)),
                _ => return DefSubclassProc(h, msg, wp, lp),
            },
            WM_CHAR => {} // else it beeps
            WM_CONTEXTMENU if list => {
                let mut p = at;
                let _ = ScreenToClient(h, &mut p);
                let row = if lp.0 == -1 { None } else { read_at(top(h), |a| a.ext_spot(p)).flatten().map(|s| s.0) };
                if lp.0 == -1 || row.is_some() {
                    say(h, Input::Menu(row));
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if list => {
                let _ = SetFocus(Some(h));
                if let Some((i, s)) = spot() {
                    say(h, Input::Click(i, s));
                }
            }
            WM_LBUTTONUP if list => {}
            WM_MOUSEMOVE => {
                if list { say(h, Input::Over(spot())) } else { say(h, Input::Hot(h)) }
                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                if !list {
                    return DefSubclassProc(h, msg, wp, lp);
                }
            }
            // a test's mouse is never really there
            #[cfg(debug_assertions)]
            WM_MOUSELEAVE if std::env::var_os("AQUALITE_MOUSE").is_some() => {}
            WM_MOUSELEAVE => if list { say(h, Input::Over(None)) } else { say(h, Input::Hot(HWND::default())) },
            // only what is below the last row
            WM_ERASEBKGND if list => {
                let (mut all, mut last) = (RECT::default(), RECT::default());
                let _ = GetClientRect(h, &mut all);
                let n = SendMessageW(h, LB_GETCOUNT, None, None).0;
                if n > 0 {
                    SendMessageW(h, LB_GETITEMRECT, Some(WPARAM(n as usize - 1)), Some(LPARAM(&mut last as *mut _ as isize)));
                }
                if last.bottom < all.bottom {
                    read_at(top(h), |a| fill(HDC(wp.0 as _), RECT { top: last.bottom, ..all }, a.theme.bar));
                }
                return LRESULT(1);
            }
            _ => return DefSubclassProc(h, msg, wp, lp),
        }
    }
    LRESULT(0)
}

impl App {
    // ---- pinned icons ----

    /// Which of `Store::pins` can have an icon: those that are there and on.
    pub(super) fn pins_on(&self) -> Vec<usize> {
        if self.store.private {
            return vec![];
        }
        (0..self.store.pins.len()).filter(|&i| self.pinned(i).is_some()).collect()
    }

    pub(super) fn pinned(&self, i: usize) -> Option<&Installed> {
        let id = self.store.pins.get(i)?;
        self.store.extensions.iter().find(|e| e.on && e.id == *id)
    }

    /// The icon of an extension in the middle of `r`, or a puzzle piece.
    pub(super) fn draw_extension(&self, dc: HDC, id: &str, color: u32, r: RECT) {
        let size = self.px(18);
        match self.extension_face(id, size) {
            Some(face) => self.draw_face(dc, face, (r.left + r.right - size) / 2, (r.top + r.bottom - size) / 2),
            None => self.icon(dc, icons::PUZZLE, color, r),
        }
    }

    pub(super) fn pin_extension(&mut self, id: &str, on: bool) {
        self.store.pin(id, on);
        self.pins_changed();
    }

    /// Here, or in another window.
    pub(super) fn pins_changed(&mut self) {
        // the numbers of the others changed
        if matches!(self.focus, Some(Part::Pinned(_))) {
            self.focus = Some(Part::Extensions);
        }
        self.hover = None;
        self.layout();
        self.show_exts(false);
    }

    /// One came, went, or was switched or updated, here or in another window.
    pub(super) fn extensions_changed(&mut self) {
        faces::forget_extensions();
        self.refill();
        self.layout();
        self.show_exts(true);
    }

    /// The extension whose pop-up is open, or about to be.
    pub(super) fn shown_extension(&self) -> Option<String> {
        self.jobs.iter().find_map(|j| if let Job::Show(id, _) = &j.1 { Some(id.clone()) } else { None }).or(self.panel_of.clone())
    }

    /// A click on its icon or its name.
    pub(super) fn open_extension(&mut self, id: String) {
        self.close_exts(false);
        let Some(e) = self.store.extensions.iter().find(|e| e.id == id).cloned() else { return };
        if !e.on {
            return self.say_with(format!("{} is switched off.", clip(&e.name)), "Switch on", Ev::SwitchExtension(id, true));
        }
        if let Some(page) = ext::popup(&e.dir) {
            return self.panel_job(Job::Show(id.clone(), format!("chrome-extension://{id}/{page}")));
        }
        if ext::facts(&e.dir, "").options.is_some() {
            return self.extension_options(&id);
        }
        // shortcut: WebView2 has no call for a click on an icon without a pop-up; start those here when it gets one
        self.say(format!("{} has no pop-up to show. It can only work by itself.", clip(&e.name)));
    }

    pub(super) fn extension_options(&mut self, id: &str) {
        self.close_exts(false);
        if let Some(page) = self.store.extensions.iter().find(|e| e.id == id && e.on).and_then(|e| ext::facts(&e.dir, "").options) {
            self.open_at(format!("chrome-extension://{id}/{page}"), How::Tab);
        }
    }

    pub(super) fn ask_remove_extension(&mut self, id: String) {
        self.close_exts(false);
        let Some(e) = self.store.extensions.iter().find(|e| e.id == id) else { return };
        ask(Ask::Confirm { main: format!("Remove {}?", e.name), more: "Its settings are deleted too.".into(), yes: "Remove", no: "Cancel", then: Ev::RemoveExtension(id), other: None });
    }

    /// What can be done with one: under its icon, in the list, and on the Extensions page.
    pub(super) fn extension_items(&self, id: &str) -> Vec<Item> {
        let Some(e) = self.store.extensions.iter().find(|e| e.id == id) else { return vec![] };
        let (id, pinned) = (|| id.to_string(), self.store.pins.iter().any(|p| p == id));
        let mut m = vec![Item::Do(Ev::PinExtension(id(), !pinned), if pinned { "Unpin from toolbar" } else { "Pin to toolbar" }.into())];
        if e.on && ext::facts(&e.dir, "").options.is_some() {
            m.push(Item::Do(Ev::ExtensionOptions(id()), "Options".into()));
        }
        m.extend([Item::Do(Ev::SwitchExtension(id(), !e.on), if e.on { "Switch off" } else { "Switch on" }.into()), Item::Line, Item::Do(Ev::AskRemoveExtension(id()), "Remove...".into())]);
        m
    }

    // ---- the list under the button ----

    pub(super) fn toggle_exts(&mut self) {
        if self.store.private {
            return self.act(Action::ManageExtensions);
        }
        if !self.exts.popup.is_invalid() {
            return self.close_exts(true);
        }
        if self.exts.closed.take().is_some_and(|t| t.elapsed() < Duration::from_millis(250)) {
            return;
        }
        self.close_sound();
        self.close_dark(false);
        unsafe { SendMessageW(self.tip, TTM_POP, None, None) };
        static CLASS: Once = Once::new();
        let class = w!("Aqualite extensions");
        unsafe {
            let inst = GetModuleHandleW(None).map(|m| HINSTANCE(m.0)).ok();
            CLASS.call_once(|| {
                RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, style: CS_DROPSHADOW, lpfnWndProc: Some(popup_proc), hInstance: inst.unwrap_or_default(), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), lpszClassName: class, ..Default::default() });
            });
            let Ok(popup) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_CONTROLPARENT, class, w!("Extensions"), WS_POPUP | WS_CLIPCHILDREN, 0, 0, 0, 0, Some(self.hwnd), None, inst, None) else { return };
            let make = |class, name: &str, style: u32, list: usize| {
                let h = CreateWindowExW(WINDOW_EX_STYLE(0), class, &HSTRING::from(name), WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(style), 0, 0, 0, 0, Some(popup), None, None, None).unwrap_or_default();
                let _ = SetWindowSubclass(h, Some(control_proc), 1, list);
                h
            };
            let list = make(w!("LISTBOX"), "Extensions", WS_VSCROLL.0 | (LBS_OWNERDRAWVARIABLE | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT) as u32, 1);
            let _ = SetWindowTheme(list, if self.theme.dark { w!("DarkMode_Explorer") } else { w!("Explorer") }, None);
            let button = |name| make(w!("BUTTON"), name, BS_OWNERDRAW as u32, 0);
            // in the order of the Tab key; the cross is the last
            let (find, manage) = (button(self.find_extensions().1), button("Manage extensions"));
            let keys = self.focus == Some(Part::Extensions);
            self.exts = Exts { popup, list, buttons: [button("Close"), find, manage], keys, ..Default::default() };
            self.show_exts(true);
            let _ = ShowWindow(popup, if several::quiet() { SW_SHOWNOACTIVATE } else { SW_SHOW });
            let _ = SetFocus(Some(if self.exts.lines.is_empty() { find } else { list }));
        }
        self.repaint();
    }

    /// `back`: the page gets the keyboard again.
    pub(super) fn close_exts(&mut self, back: bool) {
        if self.exts.popup.is_invalid() {
            return;
        }
        let old = std::mem::replace(&mut self.exts, Exts { closed: Some(Instant::now()), ..Default::default() });
        unsafe {
            if back && !several::quiet() {
                let _ = SetFocus(Some(self.hwnd)); // which passes it on to the page
            }
            let _ = DestroyWindow(old.popup);
        }
        self.repaint();
    }

    /// The first button at the bottom.
    fn find_extensions(&self) -> (Icon, &'static str) {
        if self.store_id().is_some() { (icons::PLUS, "Add the extension on this page") } else { (icons::SEARCH, "Find extensions") }
    }

    fn ext_lines(&self) -> Vec<Line> {
        let mut all: Vec<&Installed> = self.store.extensions.iter().collect();
        all.sort_by_key(|e| e.name.to_lowercase());
        let site = self.front().is_some_and(|t| t.kind == Kind::Web && ext::runs_on(&t.url));
        let used = |e: &Installed| self.exts.facts.iter().any(|f| f.0 == e.id && f.1.used);
        let groups: [(&str, &str, Vec<&Installed>); 3] = [
            if site { ("Used on this site", "They can see or change this page.") } else { ("", "") },
            ("Not used on this site", "They don't see or change this page."),
            ("Switched off", ""),
        ].into_iter().enumerate().map(|(i, (title, note))| (title, note, all.iter().copied().filter(|e| i == if !e.on { 2 } else if !site || used(e) { 0 } else { 1 }).collect())).collect::<Vec<_>>().try_into().unwrap_or_default();
        let mut out = vec![];
        for (title, note, list) in groups.into_iter().filter(|g| !g.2.is_empty()) {
            if !title.is_empty() {
                out.push(Line::Head(title, note));
            }
            out.extend(list.into_iter().map(|e| Line::One(e.id.clone(), clip(&e.name), e.on, self.store.pins.contains(&e.id))));
        }
        out
    }

    fn line_high(&self, l: &Line) -> i32 {
        match l {
            Line::Head(_, "") => self.tx(20) + self.px(14),
            Line::Head(..) => self.tx(38) + self.px(14),
            Line::One(..) => self.px(44).max(self.tx(24) + self.px(12)),
        }.min(255) // all that a list box takes
    }

    /// Up to date and in its place, if it is open. `read`: an extension came, went or changed.
    pub(super) fn show_exts(&mut self, read: bool) {
        if self.exts.popup.is_invalid() {
            return;
        }
        if read {
            let url = self.front().map_or("", |t| &t.url);
            self.exts.facts = self.store.extensions.iter().map(|e| (e.id.clone(), ext::facts(&e.dir, url))).collect();
        }
        let lines = self.ext_lines();
        let (dpi, list) = (self.dpi(), self.exts.list);
        let p = |v| v * dpi / 96;
        let high: Vec<i32> = lines.iter().map(|l| self.line_high(l)).collect();
        let (head, foot) = (self.tx(24) + p(20), 2 * self.foot_high() + p(13));
        let wide = p(WIDE) * self.scale.min(140) / 100;
        let mut tall = if lines.is_empty() { self.tx(20) + p(28) } else { high.iter().sum() };
        // the button can be hidden
        let b = self.rect_of(Part::Extensions).or(self.rect_of(Part::Menu)).unwrap_or(RECT { right: self.client().right - p(8), bottom: p(76), ..Default::default() });
        let mut at = POINT { x: b.right, y: b.bottom + p(4) };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut at);
            at.x -= wide;
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut m);
            let mut room = m.rcWork.bottom - at.y;
            // tests are off the screen, and stay there
            if !several::quiet() {
                at.x = at.x.min(m.rcWork.right - wide).max(m.rcWork.left);
                // a window at the very bottom: over it then
                let least = head + foot + p(132).min(tall);
                if room < least {
                    at.y = (m.rcWork.bottom - least).max(m.rcWork.top);
                    room = least;
                }
            }
            tall = tall.min(p(480)).min(room - p(8) - head - foot).max(p(44));
            if lines != self.exts.lines {
                let (top, now) = (SendMessageW(list, LB_GETTOPINDEX, None, None).0.max(0) as usize, self.chosen_ext());
                let id = now.and_then(|i| self.exts.lines.get(i)).map(|l| l.said());
                SendMessageW(list, WM_SETREDRAW, Some(WPARAM(0)), None);
                SendMessageW(list, LB_RESETCONTENT, None, None);
                for (i, l) in lines.iter().enumerate() {
                    SendMessageW(list, LB_INSERTSTRING, Some(WPARAM(i)), Some(LPARAM(HSTRING::from(l.said()).as_ptr() as isize)));
                    SendMessageW(list, LB_SETITEMHEIGHT, Some(WPARAM(i)), Some(LPARAM(high[i] as isize)));
                }
                // the same extension, wherever it went, or the first one
                let same = |l: &Line| matches!(l, Line::One(new, ..) if now.and_then(|i| self.exts.lines.get(i)).is_some_and(|o| matches!(o, Line::One(old, ..) if old == new)));
                let first = |l: &Line| matches!(l, Line::One(..));
                let to = lines.iter().position(same).or(id.and(now).filter(|i| lines.get(*i).is_some_and(first))).or(lines.iter().position(first));
                if let Some(to) = to {
                    SendMessageW(list, LB_SETCURSEL, Some(WPARAM(to)), None);
                }
                SendMessageW(list, LB_SETTOPINDEX, Some(WPARAM(top)), None);
                SendMessageW(list, WM_SETREDRAW, Some(WPARAM(1)), None);
                self.exts.lines = lines;
                self.exts.over = None;
            }
            let put = |h, r: RECT, show| drop(SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | if show { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW }));
            put(self.exts.popup, RECT { left: at.x, top: at.y, right: at.x + wide, bottom: at.y + head + tall + foot }, IsWindowVisible(self.exts.popup).as_bool());
            put(list, RECT { left: p(6), top: head, right: wide - p(6), bottom: head + tall }, !self.exts.lines.is_empty());
            let side = p(28);
            put(self.exts.buttons[CROSS], RECT { left: wide - p(10) - side, top: (head - side) / 2, right: wide - p(10), bottom: (head + side) / 2 }, true);
            for i in 0..2 {
                let y = head + tall + p(7) + i * self.foot_high();
                put(self.exts.buttons[FIND + i as usize], RECT { left: p(6), top: y, right: wide - p(6), bottom: y + self.foot_high() }, true);
            }
            let _ = RedrawWindow(Some(self.exts.popup), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN);
        }
    }

    /// How high a button at the bottom is.
    fn foot_high(&self) -> i32 {
        self.px(38).max(self.tx(22) + self.px(10))
    }

    fn chosen_ext(&self) -> Option<usize> {
        usize::try_from(unsafe { SendMessageW(self.exts.list, LB_GETCURSEL, None, None) }.0).ok()
    }

    fn ext_rect(&self, i: usize) -> RECT {
        let mut r = RECT::default();
        unsafe { SendMessageW(self.exts.list, LB_GETITEMRECT, Some(WPARAM(i)), Some(LPARAM(&mut r as *mut _ as isize))) };
        r
    }

    fn redraw_ext(&self, i: usize) {
        let _ = unsafe { InvalidateRect(Some(self.exts.list), Some(&self.ext_rect(i)), false) };
    }

    /// The pin and the dots of a row.
    fn ext_buttons(&self, r: RECT) -> [RECT; 2] {
        let (side, y) = (self.px(32), (r.top + r.bottom - self.px(32)) / 2);
        [2, 1].map(|n| RECT { left: r.right - self.px(4) - n * side, right: r.right - self.px(4) - (n - 1) * side, top: y, bottom: y + side })
    }

    /// The extension at this place in the list, and what of it.
    pub(super) fn ext_spot(&self, p: POINT) -> Option<(usize, Spot)> {
        let inside = |r: RECT| unsafe { PtInRect(&r, p) }.as_bool();
        let i = (0..self.exts.lines.len()).find(|i| inside(self.ext_rect(*i)))?;
        if matches!(self.exts.lines[i], Line::Head(..)) {
            return None;
        }
        let [pin, dots] = self.ext_buttons(self.ext_rect(i));
        Some((i, if inside(pin) { Spot::Pin } else if inside(dots) { Spot::Dots } else { Spot::Name }))
    }

    pub(super) fn exts_event(&mut self, input: Input) {
        if self.exts.popup.is_invalid() {
            return;
        }
        let one = |a: &Self, i: usize| if let Some(Line::One(id, _, _, pinned)) = a.exts.lines.get(i) { Some((id.clone(), *pinned)) } else { None };
        match input {
            Input::Close(back) => self.close_exts(back),
            Input::Over(over) => {
                let old = std::mem::replace(&mut self.exts.over, over);
                if old != over {
                    old.into_iter().chain(over).for_each(|o| self.redraw_ext(o.0));
                }
            }
            Input::Hot(h) => {
                let was = std::mem::replace(&mut self.exts.hot, h);
                if was != h {
                    [was, h].into_iter().filter(|h| !h.is_invalid()).for_each(|h| { let _ = unsafe { InvalidateRect(Some(h), None, false) }; });
                }
            }
            Input::Key(k) => {
                self.exts.keys = true;
                match k {
                    VK_RETURN | VK_SPACE => if let Some((id, _)) = self.chosen_ext().and_then(|i| one(self, i)) { self.open_extension(id) },
                    VK_TAB => drop(unsafe { RedrawWindow(Some(self.exts.popup), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN) }),
                    k => self.move_ext(k),
                }
            }
            Input::Click(i, spot) => {
                let Some((id, pinned)) = one(self, i) else { return };
                self.exts.keys = false;
                unsafe { SendMessageW(self.exts.list, LB_SETCURSEL, Some(WPARAM(i)), None) };
                match spot {
                    Spot::Name => self.open_extension(id),
                    Spot::Pin => self.pin_extension(&id, !pinned),
                    Spot::Dots => self.ext_menu(i, true),
                }
            }
            Input::Menu(Some(i)) => self.ext_menu(i, false),
            Input::Menu(None) => if let Some(i) = self.chosen_ext() { self.ext_menu(i, true) },
            Input::Press(h) => match self.exts.buttons.iter().position(|b| *b == h) {
                Some(CROSS) => self.close_exts(true),
                Some(FIND) => {
                    self.close_exts(false);
                    if self.store_id().is_some() { self.act(Action::AddFromStore) } else { self.open_at("https://chromewebstore.google.com/category/extensions".into(), How::Tab) }
                }
                Some(_) => {
                    self.close_exts(false);
                    self.act(Action::ManageExtensions);
                }
                None => {}
            },
        }
    }

    /// The arrow keys and their neighbours, past the titles.
    fn move_ext(&mut self, k: VIRTUAL_KEY) {
        let rows: Vec<usize> = (0..self.exts.lines.len()).filter(|i| matches!(self.exts.lines[*i], Line::One(..))).collect();
        let Some(last) = rows.len().checked_sub(1) else { return };
        let now = self.chosen_ext().and_then(|c| rows.iter().position(|r| *r == c)).unwrap_or(0);
        let to = match k {
            VK_UP => now.saturating_sub(1),
            VK_DOWN => now + 1,
            VK_PRIOR => now.saturating_sub(5),
            VK_NEXT => now + 5,
            VK_HOME => 0,
            _ => last,
        }.min(last);
        unsafe {
            // with the title above the first one
            if to == 0 {
                SendMessageW(self.exts.list, LB_SETTOPINDEX, Some(WPARAM(0)), None);
            }
            SendMessageW(self.exts.list, LB_SETCURSEL, Some(WPARAM(rows[to])), None);
            let _ = InvalidateRect(Some(self.exts.list), None, false);
        }
    }

    /// Under the dots of a row, or at the mouse.
    fn ext_menu(&mut self, i: usize, dots: bool) {
        let Some(Line::One(id, ..)) = self.exts.lines.get(i) else { return };
        let items = self.extension_items(id);
        if !dots {
            return self.menu_at_mouse(items);
        }
        let r = self.ext_buttons(self.ext_rect(i))[1];
        let mut at = POINT { x: r.right, y: r.bottom };
        let _ = unsafe { ClientToScreen(self.exts.list, &mut at) };
        self.show_menu(Menu { items, at, right: true, under: Some(menus::Under::Child(self.exts.list, r)) });
    }

    // ---- drawing ----

    fn draw_exts_back(&self, screen: HDC, h: HWND) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(h, &mut r) };
        let (th, p, head) = (&self.theme, |v| self.px(v), self.tx(24) + self.px(20));
        self.off_screen(&DRAWITEMSTRUCT { hDC: screen, rcItem: r, ..Default::default() }, |dc, all| {
            fill(dc, all, th.bar);
            self.label(dc, "Extensions", self.font, th.text, RECT { left: p(18), right: all.right - p(44), top: 0, bottom: head }, DT_LEFT);
            if self.exts.lines.is_empty() {
                self.label(dc, "You have no extensions yet.", self.small, th.dim, RECT { left: p(18), right: all.right - p(18), top: head, bottom: head + self.tx(20) }, DT_LEFT);
            }
            let y = all.bottom - 2 * self.foot_high() - p(13) + p(3);
            fill(dc, RECT { top: y, bottom: y + p(1).max(1), ..all }, th.control);
        });
        unsafe { self.draw_frame(h) };
    }

    fn draw_exts(&self, d: &DRAWITEMSTRUCT) {
        let (th, p) = (&self.theme, |v| self.px(v));
        let focus = self.exts.keys && unsafe { GetFocus() } == d.hwndItem;
        if let Some(n) = self.exts.buttons.iter().position(|b| *b == d.hwndItem) {
            let hot = self.exts.hot == d.hwndItem;
            return self.off_screen(d, |dc, r| {
                fill(dc, r, th.bar);
                if hot {
                    fill_round(dc, r, p(6), th.hover);
                }
                if focus {
                    ring(dc, r, p(6), p(2), th.accent_text);
                }
                if n == CROSS {
                    return self.icon(dc, icons::CLOSE, th.text, r);
                }
                let (icon, name) = if n == FIND { self.find_extensions() } else { (icons::GEAR, "Manage extensions") };
                self.icon(dc, icon, th.text, RECT { left: p(8), right: p(36), ..r });
                self.label(dc, name, self.font, th.text, RECT { left: p(46), right: r.right - p(8), ..r }, DT_LEFT);
            });
        }
        let i = d.itemID as usize;
        let Some(line) = self.exts.lines.get(i).filter(|_| d.hwndItem == self.exts.list) else { return };
        self.off_screen(d, |dc, r| {
            fill(dc, r, th.bar);
            match line {
                Line::Head(title, note) => {
                    let top = r.top + p(8);
                    self.label(dc, title, self.font, th.text, RECT { left: p(12), right: r.right - p(8), top, bottom: top + self.tx(20) }, DT_LEFT);
                    self.label(dc, note, self.small, th.dim, RECT { left: p(12), right: r.right - p(8), top: top + self.tx(20), bottom: top + self.tx(38) }, DT_LEFT);
                }
                Line::One(id, name, on, pinned) => {
                    let over = self.exts.over.filter(|o| o.0 == i).map(|o| o.1);
                    let r = RECT { top: r.top + p(1), bottom: r.bottom - p(1), ..r };
                    if over.is_some() {
                        fill_round(dc, r, p(8), th.hover);
                    }
                    if focus && self.chosen_ext() == Some(i) {
                        ring(dc, r, p(8), p(2), th.accent_text);
                    }
                    self.draw_extension(dc, id, if *on { th.text } else { th.dim }, RECT { left: p(8), right: p(36), ..r });
                    let [pin, dots] = self.ext_buttons(r);
                    self.label(dc, name, self.font, if *on { th.text } else { th.dim }, RECT { left: p(46), right: pin.left - p(4), ..r }, DT_LEFT);
                    for (r, spot) in [(pin, Spot::Pin), (dots, Spot::Dots)] {
                        if over == Some(spot) {
                            fill_round(dc, r, p(6), th.control);
                        }
                    }
                    // the shape tells it too, not only the colour
                    self.icon(dc, if *pinned { icons::PIN_ON } else { icons::PIN_OFF }, if *pinned { th.accent_text } else { th.dim }, pin);
                    self.icon(dc, icons::DOTS, th.text, dots);
                }
            }
        });
    }
}
