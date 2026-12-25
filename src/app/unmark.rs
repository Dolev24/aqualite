//! The card under the star that asks before a bookmark goes. Everything but "Remove" keeps it.
use super::{draw::{fill, ring}, *};
use crate::frames::{push_to, top};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};

pub enum Input {
    Key(VIRTUAL_KEY),
    /// Where the mouse is, and whether its button was let go there.
    Mouse(POINT, bool),
    /// The keyboard went somewhere else. An older card can still say so when a new one is there.
    Left(HWND),
}

/// A list box with a single row, like the volume box, so it takes the keyboard and has a text for screen readers.
pub(super) struct Unmark {
    popup: HWND,
    url: String,
    title: String,
    /// Which button is chosen.
    remove: bool,
}

extern "system" fn card_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    let at = POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
    let push = |input| push_to(top(h), Ev::Unmark(input));
    match msg {
        WM_SETCURSOR if crate::cursor::show(h, wp, lp) => return LRESULT(1),
        WM_KEYDOWN => push(Input::Key(VIRTUAL_KEY(wp.0 as u16))),
        WM_MOUSEMOVE => push(Input::Mouse(at, false)),
        WM_LBUTTONUP => push(Input::Mouse(at, true)),
        WM_CHAR | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {}
        WM_ERASEBKGND => return LRESULT(1), // the row covers it all, and Windows would make it white first
        _ => {
            if msg == WM_KILLFOCUS {
                push(Input::Left(h));
            }
            return unsafe { DefSubclassProc(h, msg, wp, lp) };
        }
    }
    LRESULT(0)
}

impl App {
    pub(super) fn ask_unmark(&mut self, url: String, title: String) {
        self.handle(Ev::ClosePanel);
        let style = WS_CHILD | WINDOW_STYLE((LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT) as u32);
        unsafe {
            let Ok(popup) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("LISTBOX"), w!("Remove this bookmark?"), style, 0, 0, 0, 0, Some(self.hwnd), None, None, None) else { return };
            let _ = SetWindowSubclass(popup, Some(card_proc), 1, 0);
            self.unmark = Some(Unmark { popup, url, title, remove: false });
            self.place_unmark();
            let _ = SetFocus(Some(popup));
        }
    }

    /// True if it was open.
    pub(super) fn close_unmark(&mut self) -> bool {
        let Some(card) = self.unmark.take() else { return false };
        unsafe {
            if GetFocus() == card.popup {
                let _ = SetFocus(Some(self.hwnd)); // which passes it on to the page
            }
            let _ = DestroyWindow(card.popup);
        }
        true
    }

    pub(super) fn unmark_event(&mut self, input: Input) {
        let Some(card) = &self.unmark else { return };
        let (chosen, done) = match input {
            Input::Left(h) if h != card.popup => return,
            Input::Left(_) | Input::Key(VK_ESCAPE) => (false, true),
            Input::Key(VK_RETURN | VK_SPACE) => (card.remove, true),
            Input::Key(VK_LEFT) => (true, false),
            Input::Key(VK_RIGHT) => (false, false),
            Input::Key(VK_TAB) => (!card.remove, false),
            Input::Key(_) => return,
            Input::Mouse(p, up) => match self.unmark_buttons().into_iter().find(|b| unsafe { PtInRect(&b.1, p) }.as_bool()) {
                Some((remove, _)) => (remove, up),
                None => return,
            },
        };
        if done {
            let url = card.url.clone();
            self.close_unmark();
            if chosen {
                self.handle(Ev::RemoveBookmark(url));
            }
        } else if chosen != card.remove {
            if let Some(card) = &mut self.unmark {
                card.remove = chosen;
            }
            self.place_unmark();
        }
    }

    fn unmark_size(&self) -> (i32, i32) {
        (self.tx(264), self.tx(108))
    }

    /// Whether it removes, and where.
    fn unmark_buttons(&self) -> [(bool, RECT); 2] {
        let ((w, h), edge, gap) = (self.unmark_size(), self.tx(12), self.tx(8));
        let r = RECT { left: edge, top: h - edge - self.tx(32), right: w - edge, bottom: h - edge };
        [(true, RECT { right: (w - gap) / 2, ..r }), (false, RECT { left: (w + gap) / 2, ..r })]
    }

    /// Under the star, also after the window changed, and with the text for the chosen button.
    pub(super) fn place_unmark(&self) {
        let Some(card) = &self.unmark else { return };
        let (h, (w, high), all) = (card.popup, self.unmark_size(), self.content());
        // the star can be hidden, and full screen has no buttons
        let (x, y) = self.rect_of(Part::Star).map_or((all.right, all.top), |r| ((r.left + r.right + w) / 2, r.bottom + self.px(4)));
        let left = (x.min(self.client().right - self.px(8)) - w).max(0);
        let text = HSTRING::from(format!("Remove this bookmark? {}. {}", card.title, if card.remove { "Remove" } else { "Keep" }));
        unsafe {
            SendMessageW(h, LB_RESETCONTENT, None, None);
            SendMessageW(h, LB_ADDSTRING, None, Some(LPARAM(text.as_ptr() as isize)));
            SendMessageW(h, LB_SETITEMHEIGHT, None, Some(LPARAM(high as isize)));
            // Windows owns the region from here on
            SetWindowRgn(h, Some(CreateRoundRectRgn(0, 0, w + 1, high + 1, draw::cut(self.px(20)), draw::cut(self.px(20)))), true);
            let _ = SetWindowPos(h, Some(HWND_TOP), left, y, w, high, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            let _ = InvalidateRect(Some(h), None, false);
            NotifyWinEvent(EVENT_OBJECT_FOCUS, h, OBJID_CLIENT.0, 1);
        }
    }

    /// False if `d` belongs to another list box.
    pub fn draw_unmark(&self, d: &DRAWITEMSTRUCT) -> bool {
        let Some(card) = self.unmark.as_ref().filter(|c| c.popup == d.hwndItem) else { return false };
        self.off_screen(d, |dc, r| {
            let (th, t) = (&self.theme, |v| self.tx(v));
            fill(dc, r, th.bar);
            ring(dc, r, self.px(10), self.px(1).max(1), th.control);
            self.icon(dc, icons::STAR_ON, th.accent_text, RECT { left: t(12), right: t(36), top: t(11), bottom: t(33) });
            let line = |top, high| RECT { left: t(44), right: r.right - t(12), top: t(top), bottom: t(top + high) };
            self.label(dc, "Remove this bookmark?", self.font, th.text, line(11, 22), DT_LEFT);
            self.label(dc, &card.title, self.small, th.dim, line(33, 20), DT_LEFT | DT_NOPREFIX);
            for (remove, b) in self.unmark_buttons() {
                self.card_button(dc, b, if remove { "Remove" } else { "Keep" }, remove == card.remove, false);
            }
        });
        true
    }
}
