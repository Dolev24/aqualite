//! What asks or tells something: a card in our own look, instead of Windows' boxes. It is still a dialog of
//! Windows', so Tab, Enter, Esc and screen readers work as everywhere; only the look is ours.
use super::{draw::{blend, fill, fill_round, ring, shade}, icons::Icon, theme::{from_hsv, hsv}, *};
use crate::frames::{push_to, read_at};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};

pub struct Card<'a> {
    pub main: &'a str,
    pub more: &'a str,
    /// One or two. The last one is safe: Esc stands for it.
    pub buttons: &'a [&'a str],
    /// Something to type: what is there already, whether it fits, and what to say when it doesn't.
    pub text: Option<(String, fn(&str) -> bool, &'static str)>,
    /// What is typed is this colour of the theme, and can be picked with the mouse too. The window shows it at once.
    pub colour: Option<Colour>,
}

struct Shown<'a, 'b> {
    hwnd: HWND,
    card: &'b mut Card<'a>,
    /// Where the icon and the box to type in go.
    icon: RECT,
    field: RECT,
    /// To pick a colour: how strong and bright, and which one of the rainbow. The first is empty without that.
    square: RECT,
    rainbow: RECT,
    /// Hue, saturation and brightness of the colour that is picked, and which of the two the mouse holds.
    hsv: [f32; 3],
    held: Option<bool>,
}

const YES: i32 = 1;
const NO: i32 = 2;
const EDIT: i32 = 10;
const RULE: i32 = 11;
const MORE: i32 = 12;
const MAIN: i32 = 13;
/// Breaks lines, and words that are too long for one.
const WRAPPED: DRAW_TEXT_FORMAT = DRAW_TEXT_FORMAT(DT_WORDBREAK.0 | DT_EDITCONTROL.0 | DT_NOPREFIX.0);

/// What can't be taken back gets a red button.
fn loses(button: &str) -> bool {
    matches!(button, "Delete" | "Remove" | "Close tab" | "Close window" | "Exit")
}

/// Which button was pressed; without two, always the first. Call with no `App` borrowed: it has its own message loop.
pub fn show_card(hwnd: HWND, card: &mut Card) -> usize {
    let mut shown = Shown { hwnd, card, icon: RECT::default(), field: RECT::default(), square: RECT::default(), rainbow: RECT::default(), hsv: [0.; 3], held: None };
    // only a style and room for the rest: `lay_out` makes what is in it. A template starts on a whole double word
    let empty = [(WS_POPUP | WS_CLIPCHILDREN).0, 0, 0, 0, 0, 0];
    let pressed = unsafe { DialogBoxIndirectParamW(None, empty.as_ptr() as _, Some(hwnd), Some(card_proc), LPARAM(&mut shown as *mut _ as isize)) };
    if pressed == YES as isize { 0 } else { shown.card.buttons.len() - 1 }
}

/// The mouse chooses a button, as it does in a menu.
extern "system" fn button_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, typing: usize) -> LRESULT {
    unsafe {
        if msg == WM_MOUSEMOVE && typing == 0 && GetFocus() != h {
            let _ = SetFocus(Some(h));
        }
        DefSubclassProc(h, msg, wp, lp)
    }
}

extern "system" fn card_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    unsafe {
        if msg == WM_INITDIALOG {
            SetWindowLongPtrW(h, GWLP_USERDATA, lp.0);
        }
        let Some(s) = (GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Shown).as_mut() else { return 0 };
        let item = |id| GetDlgItem(Some(h), id).unwrap_or_default();
        let typed = || {
            let mut buf = vec![0u16; 4096];
            let n = GetDlgItemTextW(h, EDIT, &mut buf) as usize;
            String::from_utf16_lossy(&buf[..n])
        };
        let check = |s: &Shown| if let Some((_, fits, rule)) = &s.card.text {
            let ok = fits(typed().trim());
            // for a colour that fits, the window has the last word
            if !ok || s.card.colour.is_none() {
                let _ = SetDlgItemTextW(h, RULE, &HSTRING::from(if ok { "" } else { *rule }));
            }
            let _ = EnableWindow(item(YES), ok);
        };
        // the colour in the box goes to the window, and what the window makes of it comes back
        let show = |s: &mut Shown| if let Some(c) = s.card.colour {
            let text = typed();
            if let Some(new) = read_colour(&text).filter(|new| *new != from_hsv(s.hsv)) {
                s.hsv = hsv(new);
            }
            if text.trim().is_empty() || read_colour(&text).is_some() {
                push_to(s.hwnd, Ev::TryColour(Some((c, text)), h));
            }
        };
        // the mouse picks: into the box with it, which does the rest
        let pick = |s: &mut Shown| if let Some(square) = s.held {
            let (x, y) = (crate::point(lp).x as f32, crate::point(lp).y as f32);
            let r = if square { s.square } else { s.rainbow };
            let part = |v: f32, from: i32, to: i32| ((v - from as f32) / (to - from - 1) as f32).clamp(0., 1.);
            if square {
                (s.hsv[1], s.hsv[2]) = (part(x, r.left, r.right), 1. - part(y, r.top, r.bottom));
            } else {
                s.hsv[0] = part(x, r.left, r.right).min(0.999);
            }
            let _ = SetDlgItemTextW(h, EDIT, &HSTRING::from(format!("#{:06x}", from_hsv(s.hsv))));
        };
        match msg {
            WM_INITDIALOG => {
                read_at(s.hwnd, |a| {
                    if let Some(c) = s.card.colour {
                        s.hsv = hsv(read_colour(s.card.text.as_ref().map_or("", |t| &t.0)).unwrap_or(c.of(&a.theme)));
                    }
                    a.lay_out(h, s);
                });
                check(s);
                let first = if s.card.text.is_some() { YES } else { NO };
                SendMessageW(h, DM_SETDEFID, Some(WPARAM(first as usize)), None);
                let to = item(if s.card.text.is_some() { EDIT } else { NO });
                SendMessageW(to, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                let _ = SetFocus(Some(to));
                0 // the keyboard has a place
            }
            WM_SETCURSOR if crate::cursor::show(h, wp, lp) => {
                SetWindowLongPtrW(h, WINDOW_LONG_PTR_INDEX(0), 1); // the answer to the message
                1
            }
            WM_ERASEBKGND => {
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                read_at(s.hwnd, |a| a.off_screen(&DRAWITEMSTRUCT { hDC: HDC(wp.0 as _), rcItem: r, ..Default::default() }, |dc, r| a.draw_card(dc, r, s)));
                SetWindowLongPtrW(h, WINDOW_LONG_PTR_INDEX(0), 1); // the answer to the message
                1
            }
            WM_CTLCOLORBTN => GetStockObject(NULL_BRUSH).0 as isize, // as in the window itself
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => read_at(s.hwnd, |a| {
                let (dc, id) = (HDC(wp.0 as _), GetDlgCtrlID(HWND(lp.0 as _)));
                a.control_colors(dc, id == EDIT).0 as isize
            }).unwrap_or(0),
            WM_DRAWITEM => {
                let d = &*(lp.0 as *const DRAWITEMSTRUCT);
                // drawn whole, as the buttons are, so that they don't blink while a colour is picked
                if let id @ (MAIN | MORE | RULE) = d.CtlID as i32 {
                    let mut buf = vec![0u16; GetWindowTextLengthW(d.hwndItem) as usize + 1];
                    let n = GetWindowTextW(d.hwndItem, &mut buf) as usize;
                    read_at(s.hwnd, |a| a.off_screen(d, |dc, mut r| {
                        let (font, color) = match id {
                            MAIN => (a.font, a.theme.text),
                            MORE => (a.small, a.theme.dim),
                            _ => (a.small, a.theme.accent_text),
                        };
                        fill(dc, r, a.theme.bar);
                        let old = SelectObject(dc, font.into());
                        SetBkMode(dc, TRANSPARENT);
                        SetTextColor(dc, rgb(color));
                        if n > 0 {
                            DrawTextW(dc, &mut buf[..n], &mut r, WRAPPED);
                        }
                        SelectObject(dc, old);
                    }));
                    return 1;
                }
                let chosen = SendMessageW(h, DM_GETDEFID, None, None).0 as u32 & 0xffff == d.CtlID;
                let name = s.card.buttons[if d.CtlID == NO as u32 { s.card.buttons.len() - 1 } else { 0 }];
                read_at(s.hwnd, |a| a.off_screen(d, |dc, r| {
                    fill(dc, r, a.theme.bar);
                    a.card_button(dc, r, name, chosen, d.itemState.0 & ODS_DISABLED.0 != 0);
                }));
                1
            }
            // the window has the new colour now
            WM_APP => {
                let c = read_colour(&typed()).zip(s.card.colour);
                let changed = c.and_then(|(chosen, c)| read_at(s.hwnd, |a| c.of(&a.theme) != chosen)).unwrap_or(false);
                if c.is_some() || typed().trim().is_empty() {
                    let _ = SetDlgItemTextW(h, RULE, if changed { w!("Adjusted, so that text can be read") } else { w!("") });
                }
                let _ = RedrawWindow(Some(h), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
                1
            }
            WM_LBUTTONDOWN if [s.square, s.rainbow].iter().any(|r| PtInRect(r, crate::point(lp)).as_bool()) => {
                s.held = Some(PtInRect(&s.square, crate::point(lp)).as_bool());
                SetCapture(h);
                pick(s);
                1
            }
            WM_MOUSEMOVE if s.held.is_some() => {
                pick(s);
                1
            }
            WM_LBUTTONUP if s.held.is_some() => {
                let _ = ReleaseCapture();
                1
            }
            WM_CAPTURECHANGED => {
                s.held = None;
                1
            }
            // there is no title bar, but it may be in the way
            WM_LBUTTONDOWN => {
                SendMessageW(h, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), None);
                1
            }
            WM_COMMAND => {
                let (id, what) = ((wp.0 & 0xffff) as i32, (wp.0 >> 16) as u32);
                match (id, what) {
                    (EDIT, EN_CHANGE) => {
                        check(s);
                        show(s);
                    }
                    // Enter presses the button that has the keyboard, or the first one while typing
                    (EDIT, EN_SETFOCUS) | (YES | NO, BN_SETFOCUS) => {
                        SendMessageW(h, DM_SETDEFID, Some(WPARAM(if id == EDIT { YES } else { id } as usize)), None);
                        for b in [YES, NO] {
                            let _ = InvalidateRect(Some(item(b)), None, false);
                        }
                    }
                    (YES | NO, BN_CLICKED) => {
                        let text = typed();
                        if let Some(t) = &mut s.card.text {
                            t.0 = text;
                        }
                        let _ = EndDialog(h, id as isize);
                    }
                    _ => return 0,
                }
                1
            }
            _ => 0,
        }
    }
}

impl App {
    /// A button of a card. `chosen`: Enter presses it.
    pub(super) fn card_button(&self, dc: HDC, r: RECT, name: &str, chosen: bool, off: bool) {
        let th = &self.theme;
        // red only when it is about to happen; the other pair has the contrast of the accent on the toolbar
        let (back, text) = match (chosen && !off, loses(name)) {
            (true, true) => (0xc42b1c, 0xffffff),
            (true, _) => (th.accent_text, th.bar),
            _ => (th.control, if off { th.off } else { th.text }),
        };
        fill_round(dc, r, self.px(6), back);
        self.label(dc, name, self.font, text, r, DT_CENTER);
    }

    fn lay_out(&self, h: HWND, s: &mut Shown) {
        let (t, edge, wide) = (|v| self.tx(v), self.tx(16), self.tx(360));
        let (left, right) = (edge + t(32), wide - edge);
        let height = |words: &str, font: HFONT| {
            let mut r = RECT { right: right - left, ..Default::default() };
            unsafe {
                let dc = GetDC(Some(self.hwnd));
                let old = SelectObject(dc, font.into());
                DrawTextW(dc, &mut words.encode_utf16().collect::<Vec<_>>(), &mut r, DT_CALCRECT | WRAPPED);
                SelectObject(dc, old);
                ReleaseDC(Some(self.hwnd), dc);
            }
            r.bottom.min(t(420))
        };
        let make = |class, words: &str, style: u32, id: i32, r: RECT, font: HFONT| unsafe {
            if let Ok(c) = CreateWindowExW(WINDOW_EX_STYLE(0), class, &HSTRING::from(words), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style), r.left, r.top, r.right - r.left, r.bottom - r.top, Some(h), Some(HMENU(id as usize as _)), None, None) {
                SendMessageW(c, WM_SETFONT, Some(WPARAM(font.0 as usize)), None);
                if id == YES || id == NO {
                    let _ = SetWindowSubclass(c, Some(button_proc), 1, s.card.text.is_some() as usize);
                }
            }
        };
        let words = 0xd; // SS_OWNERDRAW, which the crate keeps far away
        s.icon = RECT { left: edge, top: edge - t(1), right: edge + t(20), bottom: edge + t(20) };
        let mut y = edge;
        for (id, text, font) in [(MAIN, s.card.main, self.font), (MORE, s.card.more, self.small)] {
            if !text.is_empty() {
                let bottom = y + height(text, font);
                make(w!("STATIC"), text, words, id, RECT { left, top: y, right, bottom }, font);
                y = bottom + t(4);
            }
        }
        if s.card.colour.is_some() {
            s.square = RECT { left: edge, top: y + t(8), right, bottom: y + t(158) };
            s.rainbow = RECT { left: edge, top: y + t(168), right, bottom: y + t(184) };
            y += t(186);
        }
        if let Some((text, ..)) = &s.card.text {
            s.field = RECT { left: edge, top: y + t(6), right, bottom: y + t(40) };
            let (f, line) = (s.field, height("Ag", self.font));
            let top = (f.top + f.bottom - line) / 2;
            let swatch = if s.card.colour.is_some() { t(28) } else { 0 };
            make(w!("EDIT"), text, WS_TABSTOP.0 | ES_AUTOHSCROLL as u32, EDIT, RECT { left: f.left + t(10) + swatch, top, right: f.right - t(10), bottom: top + line }, self.font);
            y = f.bottom + t(4);
            make(w!("STATIC"), "", words, RULE, RECT { left: f.left + t(10), top: y, right, bottom: y + t(18) }, self.small);
            y += t(18);
        }
        let (top, gap) = (y + t(10), t(8));
        let row = RECT { left: edge, top, right, bottom: top + t(32) };
        let button = WS_TABSTOP.0 | (BS_OWNERDRAW | BS_NOTIFY) as u32;
        match s.card.buttons {
            [yes, no] => {
                make(w!("BUTTON"), yes, button, YES, RECT { right: (wide - gap) / 2, ..row }, self.font);
                make(w!("BUTTON"), no, button, NO, RECT { left: (wide + gap) / 2, ..row }, self.font);
            }
            [only, ..] => make(w!("BUTTON"), only, button, NO, RECT { left: (wide + gap) / 2, ..row }, self.font),
            [] => {}
        }
        let high = row.bottom + edge;
        let area = self.content();
        let mut at = POINT { x: (area.left + area.right - wide) / 2, y: area.top + self.px(24) };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut at);
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            // tests are off the screen, and stay there
            if !several::quiet() && GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() {
                at.x = at.x.min(m.rcWork.right - wide).max(m.rcWork.left);
                at.y = at.y.min(m.rcWork.bottom - high).max(m.rcWork.top);
            }
            let _ = SetWindowTextW(h, &HSTRING::from(s.card.main)); // for screen readers
            let _ = SetWindowPos(h, None, at.x, at.y, wide, high, SWP_NOZORDER | SWP_NOACTIVATE);
            let (edge, round) = (rgb(self.theme.control), draw::corners(DWMWCP_ROUND));
            let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
            let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &edge as *const _ as _, 4);
        }
    }

    fn draw_card(&self, dc: HDC, r: RECT, s: &Shown) {
        let th = &self.theme;
        fill(dc, r, th.bar);
        let icon: Icon = match s.card.buttons {
            _ if s.card.colour.is_some() => icons::SLIDERS,
            _ if s.card.text.is_some() => icons::PENCIL,
            [_] => icons::WARNING,
            [yes, ..] if matches!(*yes, "Delete" | "Remove") => icons::TRASH,
            _ => icons::HELP,
        };
        self.icon(dc, icon, th.accent_text, s.icon);
        if s.card.text.is_some() {
            fill_round(dc, s.field, self.px(6), th.field);
            ring(dc, s.field, self.px(6), self.px(1).max(1), th.accent_text);
        }
        if s.card.colour.is_some() {
            let (now, t, [hue, strong, bright]) = (from_hsv(s.hsv), |v| self.tx(v), s.hsv);
            shade(dc, s.square, |x, y| from_hsv([hue, x, 1. - y]));
            blend(dc, s.rainbow, 1, false, &[0xff0000, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000]);
            let dot = |x: i32, y: i32, color: u32| for (size, c) in [(9, 0), (8, 0xffffff), (6, color)] {
                fill_round(dc, RECT { left: x - t(size), right: x + t(size), top: y - t(size), bottom: y + t(size) }, t(size), c);
            };
            let along = |r: &RECT, part: f32| r.left + ((r.right - r.left - 1) as f32 * part) as i32;
            dot(along(&s.square, strong), s.square.top + ((s.square.bottom - s.square.top - 1) as f32 * (1. - bright)) as i32, now);
            dot(along(&s.rainbow, hue), (s.rainbow.top + s.rainbow.bottom) / 2, from_hsv([hue, 1., 1.]));
            let (left, mid) = (s.field.left + t(8), (s.field.top + s.field.bottom) / 2);
            let r = RECT { left, right: left + t(20), top: mid - t(10), bottom: mid + t(10) };
            fill_round(dc, r, t(10), now);
            ring(dc, r, t(10), 1, th.off);
        }
    }
}
