//! What asks or tells something: a card in our own look, instead of Windows' boxes. It is still a dialog of
//! Windows', so Tab, Enter, Esc and screen readers work as everywhere; only the look is ours.
use super::{draw::{fill, fill_round, ring}, icons::Icon, *};
use crate::frames::read_at;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};

pub struct Card<'a> {
    pub main: &'a str,
    pub more: &'a str,
    /// One or two. The last one is safe: Esc stands for it.
    pub buttons: &'a [&'a str],
    /// Something to type: what is there already, whether it fits, and what to say when it doesn't.
    pub text: Option<(String, fn(&str) -> bool, &'static str)>,
}

struct Shown<'a, 'b> {
    hwnd: HWND,
    card: &'b mut Card<'a>,
    /// Where the icon and the box to type in go.
    icon: RECT,
    field: RECT,
}

const YES: i32 = 1;
const NO: i32 = 2;
const EDIT: i32 = 10;
const RULE: i32 = 11;
const MORE: i32 = 12;
const MAIN: i32 = 13;

/// What can't be taken back gets a red button.
fn loses(button: &str) -> bool {
    matches!(button, "Delete" | "Remove" | "Close tab" | "Close window" | "Exit")
}

/// Which button was pressed; without two, always the first. Call with no `App` borrowed: it has its own message loop.
pub fn show_card(hwnd: HWND, card: &mut Card) -> usize {
    let mut shown = Shown { hwnd, card, icon: RECT::default(), field: RECT::default() };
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
            let _ = SetDlgItemTextW(h, RULE, &HSTRING::from(if ok { "" } else { *rule }));
            let _ = EnableWindow(item(YES), ok);
        };
        match msg {
            WM_INITDIALOG => {
                read_at(s.hwnd, |a| a.lay_out(h, s));
                check(s);
                let first = if s.card.text.is_some() { YES } else { NO };
                SendMessageW(h, DM_SETDEFID, Some(WPARAM(first as usize)), None);
                let to = item(if s.card.text.is_some() { EDIT } else { NO });
                SendMessageW(to, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                let _ = SetFocus(Some(to));
                0 // the keyboard has a place
            }
            WM_ERASEBKGND => {
                read_at(s.hwnd, |a| a.draw_card(HDC(wp.0 as _), h, s));
                SetWindowLongPtrW(h, WINDOW_LONG_PTR_INDEX(0), 1); // the answer to the message
                1
            }
            WM_CTLCOLORBTN => GetStockObject(NULL_BRUSH).0 as isize, // as in the window itself
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => read_at(s.hwnd, |a| {
                let (dc, id) = (HDC(wp.0 as _), GetDlgCtrlID(HWND(lp.0 as _)));
                let brush = a.control_colors(dc, id == EDIT);
                if matches!(id, MORE | RULE) {
                    SetTextColor(dc, rgb(if id == MORE { a.theme.dim } else { a.theme.accent_text }));
                }
                brush.0 as isize
            }).unwrap_or(0),
            WM_DRAWITEM => {
                let d = &*(lp.0 as *const DRAWITEMSTRUCT);
                let chosen = SendMessageW(h, DM_GETDEFID, None, None).0 as u32 & 0xffff == d.CtlID;
                let name = s.card.buttons[if d.CtlID == NO as u32 { s.card.buttons.len() - 1 } else { 0 }];
                read_at(s.hwnd, |a| a.off_screen(d, |dc, r| {
                    fill(dc, r, a.theme.bar);
                    a.card_button(dc, r, name, chosen, d.itemState.0 & ODS_DISABLED.0 != 0);
                }));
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
                    (EDIT, EN_CHANGE) => check(s),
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
        // breaks lines, and words that are too long for one, the way SS_EDITCONTROL does
        let height = |words: &str, font: HFONT| {
            let mut r = RECT { right: right - left, ..Default::default() };
            unsafe {
                let dc = GetDC(Some(self.hwnd));
                let old = SelectObject(dc, font.into());
                DrawTextW(dc, &mut words.encode_utf16().collect::<Vec<_>>(), &mut r, DT_CALCRECT | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX);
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
        let words = 0x2080; // SS_EDITCONTROL and SS_NOPREFIX, which the crate keeps far away
        s.icon = RECT { left: edge, top: edge - t(1), right: edge + t(20), bottom: edge + t(20) };
        let mut y = edge;
        for (id, text, font) in [(MAIN, s.card.main, self.font), (MORE, s.card.more, self.small)] {
            if !text.is_empty() {
                let bottom = y + height(text, font);
                make(w!("STATIC"), text, words, id, RECT { left, top: y, right, bottom }, font);
                y = bottom + t(4);
            }
        }
        if let Some((text, ..)) = &s.card.text {
            s.field = RECT { left: edge, top: y + t(6), right, bottom: y + t(40) };
            let (f, line) = (s.field, height("Ag", self.font));
            let top = (f.top + f.bottom - line) / 2;
            make(w!("EDIT"), text, WS_TABSTOP.0 | ES_AUTOHSCROLL as u32, EDIT, RECT { left: f.left + t(10), top, right: f.right - t(10), bottom: top + line }, self.font);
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
            let (edge, round) = (rgb(self.theme.control), DWMWCP_ROUND);
            let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
            let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &edge as *const _ as _, 4);
        }
    }

    fn draw_card(&self, dc: HDC, h: HWND, s: &Shown) {
        let (th, mut r) = (&self.theme, RECT::default());
        let _ = unsafe { GetClientRect(h, &mut r) };
        fill(dc, r, th.bar);
        let icon: Icon = match s.card.buttons {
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
    }
}
