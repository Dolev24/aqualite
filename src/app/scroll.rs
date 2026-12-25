//! Scrolling of our own pages, by the pixel. A list box only scrolls whole rows, so it keeps the rows,
//! the selection and what screen readers see, while the offset and the painting are ours.
use super::*;

const EASE: f64 = 0.14;

#[derive(Default)]
pub(super) struct Scroll {
    at: f64,
    from: f64,
    to: f64,
    start: Option<Instant>,
    /// Where the mouse is over the list while the wheel turns: the row that ends up there is highlighted.
    pointer: Option<POINT>,
}

impl Scroll {
    pub fn at(y: f64) -> Self {
        Self { at: y, from: y, to: y, ..Self::default() }
    }
}

/// Where a scroll that began `t` seconds ago is now: fast at first, then slowing down.
fn eased(from: f64, to: f64, t: f64) -> f64 {
    if t >= EASE { to } else { to + (from - to) * (1. - t / EASE).powi(3) }
}

/// The row `by` further on, never a heading.
fn step(heads: &[bool], now: Option<usize>, by: i32) -> Option<usize> {
    let last = heads.len().checked_sub(1)?;
    let to = now.map_or(-1, |i| i as i64) + by as i64;
    let to = to.clamp(0, last as i64) as usize;
    let (up, down) = (heads[..=to].iter().rposition(|h| !h), heads[to..].iter().position(|h| !h).map(|i| i + to));
    if by < 0 { up.or(down) } else { down.or(up) }
}

/// Room between two tiles, and their height.
const TILE: (i32, i32) = (12, 88);

/// How many tiles fit next to each other. The home page has smaller ones, and more of them.
fn columns(w: i32, home: bool, px: impl Fn(i32) -> i32) -> i32 {
    let (least, most) = if home { (90, 8) } else { (112, 6) };
    ((w + px(TILE.0)) / px(least + TILE.0)).clamp(2, most)
}

/// Where each row goes in a list `w` wide. Each says how many like it stand next to each other, how high it is, and the room under it.
fn place_rows(rows: &[(i32, i32, i32)], w: i32, gap: i32) -> Vec<RECT> {
    let (mut y, mut col, mut last) = (0, 0, (1, 0, 0));
    rows.iter().map(|row| {
        if *row != last && col > 0 {
            y += last.1 + last.2;
            col = 0;
        }
        last = *row;
        let (cols, h, under) = *row;
        let r = RECT { left: col * (w + gap) / cols, right: (col + 1) * (w + gap) / cols - gap, top: y, bottom: y + h };
        col = (col + 1) % cols;
        y += if col == 0 { h + under } else { 0 };
        r
    }).collect()
}

/// Move the last tiles to the middle of their line, when they don't fill it. `w` is with the room between two.
fn centre_rest(rects: &mut [RECT], w: i32, cols: i32) {
    let (rest, from) = (rects.len() as i32 % cols, rects.len());
    let by = w * (cols - rest) / cols / 2;
    for r in &mut rects[from - rest as usize..] {
        (r.left, r.right) = (r.left + by, r.right + by);
    }
}

/// The row an Up or Down key goes to: on the nearest line that has one, whichever is closest sideways.
fn above_or_below(rects: &[RECT], heads: &[bool], from: usize, down: bool) -> Option<usize> {
    let (at, middle) = (rects.get(from)?, |r: &RECT| r.left + r.right);
    (0..rects.len()).filter(|i| !heads[*i] && if down { rects[*i].top > at.top } else { rects[*i].top < at.top })
        .min_by_key(|i| ((rects[*i].top - at.top).abs(), (middle(&rects[*i]) - middle(at)).abs()))
}

impl App {
    fn row_height(&self) -> i32 {
        self.tx(48)
    }

    /// The first row that is on the screen.
    fn first_row(&self) -> usize {
        let y = self.offset();
        self.rects.partition_point(|r| r.bottom <= y)
    }

    pub(super) fn tiles_in_line(&self) -> usize {
        columns(self.right_edge() - self.side(), self.at_home(), |v| self.px(v)) as usize
    }

    /// How many sites the home page shows at most.
    pub(super) fn home_room(&self) -> usize {
        self.tiles_in_line() * (1 + self.setting(Setting::TopRows).min(2))
    }

    pub(super) fn at_home(&self) -> bool {
        self.front().is_some_and(|t| t.kind == Kind::Home)
    }

    fn view_height(&self) -> i32 {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.list, &mut r) };
        r.bottom
    }

    fn offset(&self) -> i32 {
        self.scroll.at.round() as i32
    }

    /// All rows, and a little room under the last one.
    fn full_height(&self) -> i32 {
        self.rects.last().map_or(0, |r| r.bottom) + self.px(16)
    }

    fn limit(&self, y: f64) -> f64 {
        y.min((self.full_height() - self.view_height()) as f64).max(0.)
    }

    pub fn scrolling(&self) -> bool {
        self.scroll.start.is_some()
    }

    pub fn has_row(&self) -> bool {
        self.selected_row().is_some()
    }

    /// Whether a point on the screen is on one of our own pages, below the toolbar.
    pub fn on_own_page(&self, mut p: POINT) -> bool {
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        self.shows_list() && unsafe { PtInRect(&self.content(), p) }.as_bool()
    }

    fn scroll_to(&mut self, y: f64, smooth: bool) {
        let to = self.limit(y);
        let mut animate = BOOL(1);
        let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut animate as *mut _ as _), Default::default()) };
        if smooth && animate.as_bool() && to != self.scroll.at {
            (self.scroll.from, self.scroll.to, self.scroll.start) = (self.scroll.at, to, Some(Instant::now()));
            // the main loop moves it along frame by frame; the timer is for while a scroll bar or menu holds that up
            unsafe { SetTimer(Some(self.hwnd), TIMER_SCROLL, 15, None) };
        } else {
            (self.scroll.at, self.scroll.to) = (to, to);
            self.settle();
        }
    }

    pub fn scroll_step(&mut self) {
        let Some(start) = self.scroll.start else { return };
        self.scroll.at = eased(self.scroll.from, self.scroll.to, start.elapsed().as_secs_f64());
        if self.scroll.at == self.scroll.to { self.settle() } else { self.show_offset() }
    }

    fn settle(&mut self) {
        self.scroll.start = None;
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_SCROLL) };
        self.show_offset();
        self.tell_list(LB_SETTOPINDEX, self.first_row());
        if let Some(p) = self.scroll.pointer.take() {
            self.hover_row(p);
        }
    }

    fn show_offset(&self) {
        let info = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_POS, nPos: self.offset(), ..Default::default() };
        unsafe {
            SetScrollInfo(self.scroll_bar, SB_CTL, &info, true);
            let _ = InvalidateRect(Some(self.list), None, false);
        }
    }

    /// Send the list box something that would make it scroll or draw by itself.
    fn tell_list(&self, msg: u32, i: usize) {
        unsafe {
            SendMessageW(self.list, WM_SETREDRAW, Some(WPARAM(0)), None);
            SendMessageW(self.list, msg, Some(WPARAM(i)), None);
            SendMessageW(self.list, WM_SETREDRAW, Some(WPARAM(1)), None);
            let _ = InvalidateRect(Some(self.list), None, false);
        }
    }

    pub(super) fn select_row(&self, i: usize) {
        self.tell_list(LB_SETCURSEL, i);
        self.tell_list(LB_SETTOPINDEX, self.first_row());
    }

    /// `delta` is 120 for one notch of a wheel; touchpads send much less at a time.
    pub(super) fn wheel(&mut self, delta: i32, mut at: POINT) {
        let mut lines = 3u32;
        let mut r = RECT::default();
        unsafe {
            let _ = SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some(&mut lines as *mut _ as _), Default::default());
            let _ = ScreenToClient(self.list, &mut at);
            let _ = GetClientRect(self.list, &mut r);
            self.scroll.pointer = PtInRect(&r, at).as_bool().then_some(at);
        }
        let notch = if lines == u32::MAX { r.bottom as f64 } else { self.px(100) as f64 * lines as f64 / 3. };
        self.scroll_to(self.scroll.to - notch * delta as f64 / 120., delta.abs() >= 120 || self.scrolling());
    }

    /// The scroll bar was clicked or dragged.
    pub(super) fn bar_moved(&mut self, code: SCROLLBAR_COMMAND) {
        let (row, page) = (self.row_height() as f64, self.view_height() as f64);
        let to = self.scroll.to;
        match code {
            SB_LINEUP => self.scroll_to(to - row, true),
            SB_LINEDOWN => self.scroll_to(to + row, true),
            SB_PAGEUP => self.scroll_to(to - page, true),
            SB_PAGEDOWN => self.scroll_to(to + page, true),
            SB_TOP => self.scroll_to(0., true),
            SB_BOTTOM => self.scroll_to(f64::MAX, true),
            SB_THUMBTRACK | SB_THUMBPOSITION => {
                // the message itself only has room for 16 bits
                let mut info = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_TRACKPOS, ..Default::default() };
                if unsafe { GetScrollInfo(self.scroll_bar, SB_CTL, &mut info) }.is_ok() {
                    self.scroll_to(info.nTrackPos as f64, false);
                }
            }
            _ => {}
        }
    }

    pub(super) fn scroll_goal(&self) -> f64 {
        self.scroll.to
    }

    pub(super) fn move_row(&mut self, by: i32) {
        let heads: Vec<bool> = self.rows.iter().map(|r| r.head).collect();
        let now = self.selected_row();
        let to = match now {
            // up and down in a grid
            Some(i) if by.abs() == 1 && self.rows.iter().any(|r| r.tile) => above_or_below(&self.rects, &heads, i, by > 0),
            _ => step(&heads, now, by),
        };
        self.go_row(to);
    }

    /// Left and right.
    pub(super) fn side_row(&mut self, by: i32) {
        if self.slide_by(by) {
            return;
        }
        let heads: Vec<bool> = self.rows.iter().map(|r| r.head).collect();
        self.go_row(step(&heads, self.selected_row(), by));
    }

    /// To the first row under the next heading, or the one before.
    pub(super) fn next_head(&mut self, by: i32) {
        let now = self.selected_row().unwrap_or(0);
        let starts: Vec<usize> = (0..self.rows.len()).filter(|i| !self.rows[*i].head && (*i == 0 || self.rows[i - 1].head)).collect();
        let to = if by > 0 { starts.iter().find(|i| **i > now) } else { starts.iter().rev().find(|i| **i < now) };
        self.go_row(to.copied());
    }

    fn go_row(&mut self, to: Option<usize>) {
        let Some((i, r)) = to.and_then(|i| self.rects.get(i).map(|r| (i, *r))) else { return };
        self.scroll.pointer = None;
        self.select_row(i);
        // the heading comes along when there is one right above
        let top = if i > 0 && self.rows[i - 1].head { self.rects[i - 1].top } else { r.top };
        let to = self.scroll.to;
        self.scroll_to(to.max((r.bottom - self.view_height()) as f64).min(top as f64), true);
    }

    pub(super) fn page_rows(&self) -> i32 {
        (self.view_height() / self.row_height().max(1) - 1).max(1)
    }

    pub fn row_at(&self, p: POINT) -> Option<usize> {
        if p.y < 0 || p.y >= self.view_height() {
            return None;
        }
        let p = POINT { x: p.x, y: p.y + self.offset() };
        self.rects.iter().position(|r| unsafe { PtInRect(r, p) }.as_bool()).filter(|i| *i < self.rows.len())
    }

    pub fn row_rect(&self, i: usize) -> RECT {
        let (r, y) = (self.rects.get(i).copied().unwrap_or_default(), self.offset());
        RECT { top: r.top - y, bottom: r.bottom - y, ..r }
    }

    /// Where our pages start: a column in the middle of the window.
    pub(super) fn side(&self) -> i32 {
        let area = self.content();
        area.left + ((area.right - area.left - self.px(if self.at_home() { 840 } else { 760 })) / 2).max(self.px(24))
    }

    /// And where they end.
    pub(super) fn right_edge(&self) -> i32 {
        let area = self.content();
        area.right - (self.side() - area.left)
    }

    /// Room above the home page, more in a taller window. It never depends on what is on the page, or tiles would jump.
    pub(super) fn home_pad(&self) -> i32 {
        let area = self.content();
        if self.at_home() { ((area.bottom - area.top - self.px(420)) / 4).clamp(0, self.px(140)) } else { 0 }
    }

    /// How far the list is below the toolbar.
    pub(super) fn list_top(&self) -> i32 {
        let area = self.content();
        self.home_pad() + self.px(match self.front().map(|t| t.kind) {
            Some(Kind::Home) if self.store.private => 126,
            Some(Kind::Home) if self.on(Setting::Clock) && area.bottom - area.top >= self.px(420) => 116,
            Some(Kind::Home) => 16,
            Some(k) if k.hint().is_some() => 124,
            _ => 76,
        })
    }

    pub(super) fn place_list(&mut self) {
        if self.minimised() {
            return;
        }
        let (area, side) = (self.content(), self.side());
        let show = self.shows_list() && !self.rows.is_empty();
        let top = area.top + self.list_top();
        let (w, gap, cols) = (self.right_edge() - side, self.px(TILE.0), self.tiles_in_line() as i32);
        let (tile, half, full) = ((cols, self.px(TILE.1), gap), (if w < self.px(560) { 1 } else { 2 }, self.row_height(), 0), (1, self.row_height(), 0));
        let art = |a: Art| {
            let (cols, h, under) = a.size(w * 96 / unsafe { GetDpiForWindow(self.hwnd) }.max(1) as i32);
            (cols, self.tx(h), self.px(under))
        };
        self.rects = place_rows(&self.rows.iter().map(|r| if let Some(a) = r.art { art(a) } else if r.tile { tile } else if r.half { half } else { full }).collect::<Vec<_>>(), w, gap);
        // tiles under a heading begin where it does
        let from = self.rows.iter().position(|r| r.tile).filter(|i| self.at_home() && (*i == 0 || !self.rows[i - 1].head));
        if let Some(from) = from {
            let n = self.rows[from..].iter().take_while(|r| r.tile).count();
            centre_rest(&mut self.rects[from..from + n], w + gap, cols);
        }
        let h = (area.bottom - top).max(0);
        let all = self.full_height();
        let bar = if all > h { unsafe { GetSystemMetricsForDpi(SM_CXVSCROLL, GetDpiForWindow(self.hwnd)) } } else { 0 };
        let place = |w, x, width: i32, show| unsafe {
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | if show { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
            let _ = SetWindowPos(w, None, x, top, width.max(0), h, flags);
        };
        place(self.list, side, area.right - bar - side, show);
        place(self.scroll_bar, area.right - bar, bar, show && bar > 0);
        let info = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_RANGE | SIF_PAGE, nMax: (all - 1).max(0), nPage: h as u32, ..Default::default() };
        unsafe {
            SetScrollInfo(self.scroll_bar, SB_CTL, &info, true);
            let _ = InvalidateRect(Some(self.list), None, false); // Windows would keep the old picture where the two overlap
        }
        if !self.scrolling() {
            self.scroll_to(self.scroll.at, false);
        }
    }

    /// The whole view at once, off screen first: nothing flickers and rows never part from each other.
    pub fn paint_list(&self, screen: HDC) {
        let mut all = RECT::default();
        unsafe {
            let _ = GetClientRect(self.list, &mut all);
            let dc = CreateCompatibleDC(Some(screen));
            let bmp = CreateCompatibleBitmap(screen, all.right, all.bottom);
            let old = SelectObject(dc, bmp.into());
            draw::fill(dc, all, self.theme.page);
            let mut at = [POINT::default()];
            MapWindowPoints(Some(self.list), Some(self.hwnd), &mut at);
            self.draw_backdrop(dc, at[0]);
            let (selected, focus) = (self.selected_row(), GetFocus() == self.list);
            let first = self.first_row();
            let cards = self.front().is_some_and(|t| !matches!(t.kind, Kind::Home | Kind::Marks | Kind::History));
            let head = |i: Option<usize>| i.and_then(|i| self.rows.get(i)).is_none_or(|r| r.head);
            for (i, row) in self.rows.iter().enumerate().skip(first) {
                let r = self.row_rect(i);
                if r.top >= all.bottom {
                    break;
                }
                let hot = selected == Some(i);
                let state = SaveDC(dc);
                IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
                self.draw_row_on(dc, row, r, hot, hot && focus, cards.then(|| (head(i.checked_sub(1)), head(Some(i + 1)))));
                let _ = RestoreDC(dc, state);
            }
            let _ = BitBlt(screen, 0, 0, all.right, all.bottom, Some(dc), 0, 0, SRCCOPY);
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(dc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_are_skipped() {
        let h = [true, false, false, true, false];
        assert_eq!(step(&h, None, 1), Some(1));
        assert_eq!(step(&h, Some(2), 1), Some(4));
        assert_eq!(step(&h, Some(4), -1), Some(2));
        assert_eq!(step(&h, Some(1), -1), Some(1)); // only a heading above
        assert_eq!(step(&h, Some(4), 1), Some(4));
        assert_eq!(step(&h, Some(3), 0), Some(4)); // a typed letter can land on one
        assert_eq!((step(&h, Some(2), i32::MAX), step(&h, Some(2), -i32::MAX)), (Some(4), Some(1)));
        assert_eq!((step(&[], None, 1), step(&[true], None, 1)), (None, None));
    }

    #[test]
    fn tiles_fill_lines() {
        let at = |w: i32| {
            let (tile, full) = ((columns(w, false, |v| v), 88, 12), (1, 48, 0));
            place_rows(&[full, tile, tile, tile, full], w, 12)
        };
        let r = at(236); // two next to each other
        assert_eq!((r[1].left, r[1].right, r[2].left, r[2].right), (0, 112, 124, 236));
        assert_eq!((r[1].top, r[2].top, r[3].top, r[4].top), (48, 48, 148, 248));
        assert_eq!(at(760)[3].top, 48);
        assert_eq!(at(100)[2].right, 100); // never outside, however narrow
        let heads = [true, false, false, false, false];
        assert_eq!((above_or_below(&r, &heads, 2, true), above_or_below(&r, &heads, 3, false)), (Some(3), Some(1)));
        assert_eq!((above_or_below(&r, &heads, 1, false), above_or_below(&r, &heads, 3, true)), (None, Some(4)));
    }

    #[test]
    fn a_line_that_is_not_full_stands_in_the_middle() {
        let at = |n: usize| {
            let mut r = place_rows(&vec![(2, 88, 12); n], 236, 12);
            centre_rest(&mut r, 248, 2);
            r.iter().map(|r| (r.left, r.right)).collect::<Vec<_>>()
        };
        assert_eq!(at(3), [(0, 112), (124, 236), (62, 174)]);
        assert_eq!((at(1), at(2), at(0)), (vec![(62, 174)], vec![(0, 112), (124, 236)], vec![]));
    }

    #[test]
    fn easing() {
        assert_eq!((eased(0., 100., 0.), eased(0., 100., 1.)), (0., 100.));
        assert!(eased(0., 100., 0.03) > 40. && eased(100., 0., 0.03) < 60.);
    }
}
