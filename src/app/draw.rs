//! Drawing the window, the rows of our own pages and the notice at the bottom.
use super::{icons::Icon, pages::{Act, Badge, DROP_CROSS, DROP_ROUND, Gone}, *};
use crate::settings::{CORNERS, OPACITIES};
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};
use windows::Win32::{
    Graphics::GdiPlus::{GdipAddPathCurve, GdipAddPathLine, PointF, GdipClosePathFigure, GdipCreatePen1, GdipDeletePen, GdipDrawPath, GdipCreateLineBrushI, GdipSetLinePresetBlend, GpGraphics, GpPath, Point, UnitWorld, WrapModeTile},
    UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
};

/// Of the drop-down button and the text behind it in a row.
const PILL: i32 = 24;

impl App {
    // ---- the notice ----

    /// Say that something worked, without stopping the user. No text takes it away.
    pub(super) fn say(&mut self, text: String) {
        self.show_news(text, None);
    }

    /// The same with a button, and what that does.
    pub(super) fn say_with(&mut self, text: String, button: &'static str, ev: Ev) {
        self.show_news(text, Some((button, ev)));
    }

    fn show_news(&mut self, text: String, button: Option<(&'static str, Ev)>) {
        let time = if button.is_some() { 8000 } else { 4000 };
        let spoken = button.as_ref().map_or(text.clone(), |b| format!("{text} {}, button. Press F6", b.0));
        (self.news, self.news_button) = (text, button);
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_NOTICE);
            if self.news.is_empty() && GetFocus() == self.notice {
                let _ = SetFocus(Some(self.hwnd)); // which passes it on to the page
            }
            if !self.news.is_empty() {
                SetTimer(Some(self.hwnd), TIMER_NOTICE, time, None);
                let _ = SetWindowTextW(self.notice, &HSTRING::from(spoken));
                NotifyWinEvent(EVENT_SYSTEM_ALERT, self.notice, OBJID_WINDOW.0, 0);
            }
        }
        self.place_notice();
    }

    /// It stays for as long as the mouse or the keyboard is on it.
    pub(super) fn notice_over(&mut self) {
        let (mut at, mut r) = (POINT::default(), RECT::default());
        let busy = unsafe {
            GetCursorPos(&mut at).is_ok() && GetWindowRect(self.notice, &mut r).is_ok() && PtInRect(&r, at).as_bool() && IsWindowVisible(self.notice).as_bool() || GetFocus() == self.notice
        };
        if busy {
            unsafe { SetTimer(Some(self.hwnd), TIMER_NOTICE, 2000, None) };
        } else {
            self.say(String::new());
        }
    }

    pub(super) fn place_notice(&self) {
        if self.news.is_empty() {
            let _ = unsafe { ShowWindow(self.notice, SW_HIDE) };
            return;
        }
        let (area, h) = (self.content(), self.tx(40));
        let button = self.news_button.as_ref().map_or(0, |b| self.text_width(b.0) + self.px(24));
        let w = (self.text_width(&self.news) + self.px(36) + button).min(area.right - area.left - self.px(32));
        unsafe {
            // Windows owns the region from here on
            SetWindowRgn(self.notice, Some(CreateRoundRectRgn(0, 0, w + 1, h + 1, cut(self.px(16)), cut(self.px(16)))), true);
            let _ = SetWindowPos(self.notice, Some(HWND_TOP), (area.left + area.right - w) / 2, area.bottom - h - self.px(16), w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            let _ = InvalidateRect(Some(self.notice), None, false);
        }
    }

    /// False if `d` belongs to another control.
    pub fn draw_notice(&self, d: &DRAWITEMSTRUCT) -> bool {
        if d.hwndItem == self.notice {
            self.off_screen(d, |dc, all| {
                fill(dc, all, self.theme.control);
                let mut r = RECT { left: self.px(16), right: all.right - self.px(16), ..all };
                if let Some((name, _)) = &self.news_button {
                    // on this background the accent alone is too weak, so it is a button of its own
                    let b = RECT { left: r.right - self.text_width(name) - self.px(12), right: all.right - self.px(6), top: self.px(5), bottom: all.bottom - self.px(5) };
                    fill_round(dc, b, self.px(6), self.theme.bar);
                    self.label(dc, name, self.font, self.theme.accent_text, b, DT_CENTER);
                    if d.itemState.0 & ODS_FOCUS.0 != 0 {
                        ring(dc, b, self.px(6), self.px(2), self.theme.accent_text);
                    }
                    r.right = b.left - self.px(12);
                }
                self.label(dc, &self.news, self.font, self.theme.text, r, DT_LEFT);
            });
        }
        d.hwndItem == self.notice
    }

    // ---- text ----

    pub(super) fn text_width(&self, s: &str) -> i32 {
        self.width_of(s, self.font)
    }

    pub(super) fn width_of(&self, s: &str, font: HFONT) -> i32 {
        let mut size = SIZE::default();
        unsafe {
            let dc = GetDC(Some(self.hwnd));
            let old = SelectObject(dc, font.into());
            match emoji::has_emoji(s).then(|| emoji::width(dc, s, font)).flatten() {
                Some(w) => size.cx = w,
                None => _ = GetTextExtentPoint32W(dc, &s.encode_utf16().collect::<Vec<_>>(), &mut size),
            }
            SelectObject(dc, old);
            ReleaseDC(Some(self.hwnd), dc);
        }
        size.cx
    }

    /// The grey words in an empty box. The ones Windows can put there have too little contrast.
    pub fn draw_hint(&self, h: HWND, dc: HDC) {
        if unsafe { GetWindowTextLengthW(h) } > 0 {
            return if h == self.edit { self.draw_site(h, dc) };
        }
        let text = if h == self.edit { "Search or type an address" } else { self.front().and_then(|t| t.kind.hint()).unwrap_or("") };
        unsafe {
            let mut r = RECT::default();
            SendMessageW(h, EM_GETRECT, None, Some(LPARAM(&mut r as *mut _ as isize)));
            self.label(dc, text, self.font, self.theme.dim, r, DT_LEFT | DT_TOP);
        }
    }

    /// The address when it isn't being edited: the name of the site stands out from the rest.
    fn draw_site(&self, h: HWND, dc: HDC) {
        let text = window_text(h);
        let Some(site) = self.front().map(|t| host(t.shown()).trim_start_matches("www.")).filter(|s| !s.is_empty()) else { return };
        let Some(at) = text.find(site).filter(|_| !text.contains(' ')) else { return };
        unsafe {
            let mut r = RECT::default();
            SendMessageW(h, EM_GETRECT, None, Some(LPARAM(&mut r as *mut _ as isize)));
            fill(dc, r, self.theme.field);
            for (part, color) in [(&text[..at], self.theme.dim), (site, self.theme.text), (&text[at + site.len()..], self.theme.dim)] {
                self.label(dc, part, self.font, color, r, DT_LEFT | DT_TOP);
                r.left += self.text_width(part);
            }
        }
    }

    pub(super) fn label(&self, dc: HDC, s: &str, font: HFONT, color: u32, r: RECT, flags: DRAW_TEXT_FORMAT) {
        self.write(dc, s, font, color, r, flags | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }

    fn write(&self, dc: HDC, s: &str, font: HFONT, color: u32, r: RECT, flags: DRAW_TEXT_FORMAT) {
        if s.is_empty() || r.right <= r.left {
            return; // DrawTextW reads through the pointer even when the length is 0
        }
        // tabs and bookmarks are a touch bolder: faint letters below the real ones make only the edges heavier
        let under = if font == self.tab { unsafe { GetPixel(dc, r.left, (r.top + r.bottom) / 2) } } else { COLORREF(CLR_INVALID) };
        let inks = [mix(rgb(under.0).0, color, 0.75), color];
        let inks = if under.0 == CLR_INVALID { &inks[1..] } else { &inks[..] };
        if emoji::has_emoji(s) && emoji::draw(dc, s, font, inks, r, flags) {
            return;
        }
        // else the full stop of a Hebrew or Arabic title is on the wrong side
        let order = if right_to_left(s) { DT_RTLREADING } else { DT_LEFT };
        let (mut r, mut wide) = (r, s.encode_utf16().collect::<Vec<u16>>());
        unsafe {
            SelectObject(dc, font.into());
            SetBkMode(dc, TRANSPARENT);
            for ink in inks {
                SetTextColor(dc, rgb(*ink));
                DrawTextW(dc, &mut wide, &mut r, flags | order | DT_NOPREFIX);
            }
        }
    }

    /// How high a line of the usual font is.
    pub(super) fn line(&self) -> i32 {
        let mut r = RECT::default();
        self.measure("A", DT_SINGLELINE, &mut r);
        r.bottom
    }

    /// How many lines, up to three, the title of a `long` row `w` wide needs.
    pub(super) fn title_lines(&self, s: &str, w: i32) -> i32 {
        let mut r = RECT { right: (w - self.px(52)).max(1), ..Default::default() };
        self.measure(s, DT_WORDBREAK | DT_EDITCONTROL, &mut r);
        (r.bottom / self.line().max(1)).clamp(1, 3)
    }

    fn measure(&self, s: &str, how: DRAW_TEXT_FORMAT, r: &mut RECT) {
        unsafe {
            let dc = GetDC(Some(self.hwnd));
            let old = SelectObject(dc, self.font.into());
            DrawTextW(dc, &mut s.encode_utf16().chain([0]).collect::<Vec<u16>>(), r, how | DT_CALCRECT | DT_NOPREFIX);
            SelectObject(dc, old);
            ReleaseDC(Some(self.hwnd), dc);
        }
    }

    // ---- colours and fonts ----

    pub(super) fn load_theme(&mut self) {
        self.scale = system::text_scale();
        faces::forget_extensions(); // of the size they had
        self.drop_backdrop(); // it is faded towards the theme
        ROUND.store(CORNERS[self.setting(Setting::Corners)], Relaxed);
        self.load_colours();
        self.shine();
        unsafe {
            self.free_fonts();
            let dpi = self.dpi();
            // what has a fixed place can only grow so far
            let font = |size: i32, most: i32, name| CreateFontW(-size * dpi * self.scale.min(most) / 9600, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, name);
            self.font = font(14, 225, w!("Segoe UI Semibold"));
            self.icons = font(13, 100, w!("Segoe MDL2 Assets"));
            self.tab = font(12, 150, w!("Segoe UI"));
            self.small = font(13, 225, w!("Segoe UI"));
            self.big = font(24, 140, w!("Segoe UI Semibold"));
            self.clock = font(44, 100, w!("Segoe UI Semibold"));
            for h in [self.edit, self.find, self.list, self.drop] {
                SendMessageW(h, WM_SETFONT, Some(WPARAM(self.font.0 as usize)), Some(LPARAM(1)));
            }
            for (h, high) in [(self.list, self.tx(48)), (self.drop, self.drop_h())] {
                SendMessageW(h, LB_SETITEMHEIGHT, None, Some(LPARAM(high.min(255) as isize)));
            }
        }
        self.measure_bar();
        self.sync_pages(); // for sites that are light or dark
        self.layout();
    }

    /// Only the colours, so that they can follow the mouse while one is chosen.
    pub(super) fn load_colours(&mut self) {
        let was = self.theme.dark;
        unsafe {
            let mut high = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
            let _ = SystemParametersInfoW(SPI_GETHIGHCONTRAST, high.cbSize, Some(&mut high as *mut _ as _), Default::default());
            let own = Colour::ALL.map(|c| read_colour(self.trying.as_ref().filter(|t| t.0 == c).map_or(self.store.text(c.key()), |t| &t.1)));
            let accent = match &self.trying {
                Some((Colour::Accent, text)) => if text.trim().is_empty() { 0 } else { OWN_ACCENT },
                _ => self.setting(Setting::Accent),
            };
            self.theme = look(self.setting(Setting::Theme), accent, !system::dark(), high.dwFlags.contains(HCF_HIGHCONTRASTON), system::accent(), own);
            // Windows draws these again each time, so not for every step of the mouse
            if self.trying.is_none() || self.theme.dark != was {
                let dark = BOOL::from(self.theme.dark);
                let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
                let _ = SetWindowTheme(self.scroll_bar, if self.theme.dark { w!("DarkMode_Explorer") } else { w!("Explorer") }, None);
            }
            self.free_brushes();
            (self.field_brush, self.bar_brush) = (CreateSolidBrush(rgb(self.theme.field)), CreateSolidBrush(rgb(self.theme.bar)));
        }
    }

    /// Give the fonts and brushes back to Windows.
    pub(super) fn free_looks(&self) {
        self.free_fonts();
        self.free_brushes();
    }

    fn free_fonts(&self) {
        for old in [self.font, self.tab, self.small, self.big, self.clock, self.icons] {
            let _ = unsafe { DeleteObject(old.into()) };
        }
    }

    fn free_brushes(&self) {
        for old in [self.field_brush, self.bar_brush] {
            let _ = unsafe { DeleteObject(old.into()) };
        }
    }

    /// How solid the window is. A film or a game in full screen always is.
    pub(super) fn shine(&self) {
        let percent = if self.theme.plain() || self.restore.is_some() { 100 } else { OPACITIES[self.setting(Setting::Opacity)] };
        let alpha = (percent as u32 * 255 / 100) as u8;
        system::see_through(self.hwnd, if self.glass { alpha.min(185) } else { alpha });
    }

    pub(super) fn repaint(&self) {
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }

    pub fn control_colors(&self, dc: HDC, edit: bool) -> HBRUSH {
        let (back, brush) = if edit { (self.theme.field, self.field_brush) } else { (self.theme.bar, self.bar_brush) };
        unsafe {
            SetTextColor(dc, rgb(self.theme.text));
            SetBkColor(dc, rgb(back));
        }
        brush
    }

    // ---- the window ----

    /// `clip`: the part that is out of date. Only that is drawn, so that tabs can move without the page being drawn too.
    pub fn paint(&self, screen: HDC, clip: RECT) {
        let all = self.client();
        let Some(tab) = self.front() else { return };
        // draw off-screen first so nothing flickers
        let only_top = tab.kind == Kind::Web && tab.page().is_some_and(Page::is_there) && self.column() == 0 && self.beside().is_empty() && self.docked().is_none();
        let (w, h) = (all.right.min(clip.right), if only_top { self.content().top } else { all.bottom }.min(clip.bottom));
        if w <= 0 || h <= 0 {
            return;
        }
        unsafe {
            let dc = CreateCompatibleDC(Some(screen));
            let bmp = canvas(screen, w, h);
            let old = SelectObject(dc, bmp.into());
            self.draw(dc, all, tab, clip);
            let _ = BitBlt(screen, 0, 0, w, h, Some(dc), 0, 0, SRCCOPY);
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(dc);
        }
    }

    /// What the tabs stand on.
    pub(super) fn strip_colour(&self) -> u32 {
        if self.store.private { self.theme.private } else { self.theme.strip }
    }

    fn draw(&self, dc: HDC, all: RECT, tab: &Tab, clip: RECT) {
        let (th, p, strip) = (self.theme, |v| self.px(v), self.strip_colour());
        let meets = |r: &RECT| r.left < clip.right && r.right > clip.left && r.top < clip.bottom && r.bottom > clip.top;
        fill(dc, all, th.bar);
        if self.bars() {
            fill(dc, self.strip_area(), strip);
            if self.store.private && !self.on(Setting::Side) && !self.bare && !self.slim() {
                let (right, w) = (all.right - p(46) * 3 - p(36), self.private_room());
                self.icon(dc, icons::EYE_OFF, th.text, RECT { left: right - w, right: right - w + p(28), top: 0, bottom: self.strip_h() });
                if w > p(40) {
                    self.label(dc, "Private", self.tab, th.text, RECT { left: right - w + p(28), right, top: 0, bottom: self.strip_h() }, DT_LEFT);
                }
            }
        }
        if self.bar_height() > 0 {
            // one pixel at any scaling, between the bookmarks and the page
            let r = self.room();
            fill(dc, RECT { left: r.left.max(0), right: r.right.min(all.right), top: r.top - 1, bottom: r.top }, th.control);
        }
        let panes = self.panes();
        if let Some((_, r)) = panes.iter().filter(|_| panes.len() > 1).find(|p| self.is_active(p.0)) {
            // the one the toolbar belongs to
            fill(dc, RECT { top: r.top - p(2), bottom: r.top, ..*r }, th.accent_text);
        }
        if self.bare && self.bars() {
            let parts = self.parts();
            let (left, right) = parts.iter().fold((0, all.right), |a, (part, r)| match part {
                Part::Reload | Part::Site => (a.0.max(r.right), a.1),
                Part::Menu => (a.0, r.left),
                _ => a,
            });
            self.label(dc, tab.label(), self.tab, th.text, RECT { left: left + p(6), top: 0, right: right - p(6), bottom: self.strip_h() }, DT_LEFT);
        }
        let mut parts = self.parts();
        let slid = self.on_the_way(&mut parts);
        for (pic, r, inside) in &slid.ghosts {
            slide::within(dc, slid.room.filter(|_| *inside), || slide::draw_ghost(dc, *pic, *r));
        }
        let others = self.carry(&mut parts);
        for (n, (part, r)) in parts.into_iter().enumerate().filter(|x| meets(&x.1.1) && !matches!(x.1.0, Part::Section(_))) {
            let inside = match part {
                Part::Tab(i) | Part::CloseTab(i) | Part::Mute(i) => !self.tabs[i].pinned,
                part => matches!(part, Part::Group(_)),
            };
            let own = slid.growing.iter().find(|g| g.0 == n).map(|g| g.1);
            slide::within(dc, slid.room.filter(|_| inside), || slide::within(dc, own, || {
                if n >= others && matches!(part, Part::Tab(_)) || slid.fresh.contains(&n) {
                    fill(dc, r, strip); // only the front tab has a background of its own
                }
                self.draw_part(dc, part, r, tab);
                if self.focus == Some(self.lasting(part)) {
                    ring(dc, r, p(6), p(2), th.accent_text);
                }
            }));
        }
        // where what is being dragged would land
        match self.drop_state.mark {
            Some((r, true)) => ring(dc, r, p(6), p(2), th.accent_text),
            Some((r, false)) => fill(dc, r, th.accent_text),
            None => {}
        }
        if !(tab.kind == Kind::Web && (tab.page().is_some() || tab.loading)) && self.beside().is_empty() && meets(&self.content()) {
            self.draw_page_top(dc, tab);
        }
    }

    pub(super) fn draw_part(&self, dc: HDC, part: Part, r: RECT, tab: &Tab) {
        let (th, p) = (self.theme, |v| self.px(v));
        let (web, hot) = (tab.kind == Kind::Web, self.hover == Some(part));
        let back = || if hot { fill_round(dc, r, p(6), th.hover) };
        let icon = |icon, on: bool, color: u32| {
            if on {
                back();
            }
            self.icon(dc, icon, if on { color } else { th.off }, r);
        };
        // minimise and maximise look like those of every other window
        let frame = |glyph: &str| {
            back();
            self.label(dc, glyph, self.icons, th.text, r, DT_CENTER);
        };
        match part {
            Part::Tab(i) => self.draw_tab(dc, i, r),
            Part::CloseTab(i) if hot => {
                let (back, color) = th.button(if i == self.active { th.bar } else { th.hover }, self.cross == Some(self.tabs[i].id));
                fill_round(dc, r, p(6), back);
                self.icon(dc, icons::CLOSE, color, r);
            }
            Part::CloseTab(_) => icon(icons::CLOSE, true, th.dim),
            Part::Mute(i) if self.on(Setting::ClickMute) => icon(self.tabs[i].sound.icon(), true, th.dim),
            Part::Mute(i) => self.icon(dc, self.tabs[i].sound.icon(), th.dim, r),
            Part::Group(id) => {
                let Some(g) = self.groups.iter().find(|g| g.id == id) else { return };
                let c = RECT { left: r.left, top: (r.top + r.bottom - p(20)) / 2, right: r.right, bottom: (r.top + r.bottom + p(20)) / 2 };
                fill_round(dc, c, p(6), th.hue(g.hue));
                self.label(dc, &self.chip_text(g), self.tab, th.bar, RECT { left: c.left + p(8), right: c.right - p(6), ..c }, DT_LEFT);
            }
            Part::Hidden(n) => {
                back();
                self.label(dc, &format!("+{n}"), self.tab, th.text, r, DT_CENTER);
            }
            Part::NewTab if self.on(Setting::Side) && !self.narrow() => {
                back();
                self.icon(dc, icons::PLUS, th.text, RECT { right: r.left + p(36), ..r });
                self.label(dc, "New tab", self.tab, th.text, RECT { left: r.left + p(36), ..r }, DT_LEFT);
            }
            Part::NewTab => icon(icons::PLUS, true, th.text),
            Part::Search => icon(icons::SEARCH, true, th.text),
            Part::Bookmark(i) => {
                back();
                let (b, look) = (&self.store.bookmarks[i], self.setting(Setting::BarLook));
                let mut left = r.left + p(6);
                if look != 1 {
                    let y = (r.top + r.bottom - p(16)) / 2;
                    let at = RECT { left, right: left + p(16), top: y, bottom: y + p(16) };
                    match (self.face_or_ask(&b.url, p(16)), pages::initial(&b.url)) {
                        (Some(face), _) => self.draw_face(dc, face, at.left, y),
                        (_, Some(Badge::Letter(c))) => {
                            fill_round(dc, at, p(4), th.control);
                            self.label(dc, c.encode_utf8(&mut [0; 4]), self.tab, th.text, at, DT_CENTER);
                        }
                        _ => self.icon(dc, icons::FILE, th.dim, at),
                    }
                    left += p(22);
                }
                if look != 2 {
                    self.label(dc, bar_name(b), self.tab, th.text, RECT { left, right: r.right - p(6), ..r }, DT_LEFT);
                }
            }
            Part::Folder(i) => {
                back();
                self.icon(dc, icons::FOLDER, th.text, RECT { left: r.left + p(6), right: r.left + p(22), ..r });
                self.label(dc, self.store.folders().get(i).map_or("", |f| store::leaf(f)), self.tab, th.text, RECT { left: r.left + p(28), right: r.right - p(6), ..r }, DT_LEFT);
            }
            Part::MoreMarks => {
                back();
                self.label(dc, "\u{BB}", self.font, th.text, r, DT_CENTER);
            }
            Part::Min => frame("\u{E921}"),
            Part::Max => frame(if unsafe { IsZoomed(self.hwnd) }.as_bool() { "\u{E923}" } else { "\u{E922}" }),
            Part::Close => {
                if hot {
                    fill(dc, r, 0xc42b1c);
                }
                self.label(dc, "\u{E8BB}", self.icons, if hot { 0xffffff } else { th.text }, r, DT_CENTER);
            }
            Part::Back => icon(icons::BACK, tab.can_go_back(), th.text),
            Part::Forward => icon(icons::FORWARD, web && tab.can_forward, th.text),
            Part::Reload => icon(if tab.busy() { icons::CLOSE } else { icons::RELOAD }, web, th.text),
            Part::Home => icon(icons::HOME, true, th.text),
            Part::Address => {
                // a little less than all of it, or it would stay round like a switch
                let round = (r.bottom - r.top) / 2 - (ROUND.load(Relaxed) < 100) as i32;
                fill_round(dc, r, round, th.field);
                if unsafe { GetFocus() } == self.edit {
                    ring(dc, r, round, p(2), th.accent_text);
                }
                if !tab.is_site() {
                    self.icon(dc, if tab.shown().is_empty() { icons::SEARCH } else { icons::SLIDERS }, th.dim, RECT { left: r.left + p(4), right: r.left + p(32), ..r });
                }
            }
            Part::Site => {
                back();
                let warn = self.warns(tab);
                let color = if warn { th.text } else { th.dim };
                let which = if warn { icons::WARNING } else if self.typing() || self.words_of(&tab.url).is_some() { icons::SEARCH } else if tab.url.starts_with("http") { icons::SLIDERS } else { icons::FILE };
                self.icon(dc, which, color, RECT { right: r.left + p(28), ..r });
                if warn && r.right - r.left > p(40) {
                    self.label(dc, "Not secure", self.tab, color, RECT { left: r.left + p(28), right: r.right - p(4), ..r }, DT_LEFT);
                }
            }
            Part::Reader => icon(icons::READER, true, th.dim),
            Part::Copy => icon(icons::COPY, true, th.dim),
            Part::Dark => icon(icons::MOON, true, if self.is_lit(&tab.url) { th.accent_text } else { th.text }),
            Part::Translate => icon(icons::TRANSLATE, true, if tab.live.as_ref().is_some_and(|l| l.wanted()) { th.accent_text } else { th.dim }),
            Part::Zoom => {
                back();
                self.label(dc, &format!("{:.0}%", tab.zoom * 100.), self.tab, th.dim, r, DT_CENTER);
            }
            Part::Star => {
                let on = self.store.is_bookmarked(&tab.url);
                icon(if on { icons::STAR_ON } else { icons::STAR }, true, if on { th.accent_text } else { th.text });
            }
            Part::Shield => {
                let (state, n) = shield::with(|s| (s.state(&tab.url), s.blocked(tab.id)));
                back();
                let (color, bar) = match state {
                    shield::State::On => (if th.dark { 0xe93a35 } else { 0xd92b2b }, 0xffffff),
                    _ => (th.off, if hot { th.hover } else { th.bar }),
                };
                let count = match state {
                    shield::State::On if n > 999 => "999+".into(),
                    shield::State::On => n.to_string(),
                    shield::State::Loading => "...".into(),
                    _ => "off".into(),
                };
                // both together in the middle: the shield is 12 of the 16 px of its icon, with 5 px between them
                let left = ((r.left + r.right - p(17) - self.width_of(&count, self.tab)) / 2).max(r.left + p(3));
                let x = left - p(2);
                self.icon(dc, icons::SHIELD_ON, color, RECT { left: x, right: x + p(16), ..r });
                // drawn from the middle outwards, so it stays in the middle at any scaling
                let (x, y) = (x + p(8), (r.top + r.bottom - p(16)) / 2 + p(8));
                fill(dc, RECT { left: x - p(3), right: x + p(3), top: y - p(1), bottom: y + p(1) }, bar);
                self.label(dc, &count, self.tab, th.dim, RECT { left: left + p(17), ..r }, DT_LEFT);
            }
            Part::Downloads => {
                let (running, share, failed) = self.download_state();
                back();
                let up = if running > 0 { p(3) } else { 0 };
                self.icon(dc, if failed { icons::WARNING } else { icons::DOWNLOAD }, if failed { th.text } else { th.accent_text }, RECT { bottom: r.bottom - 2 * up, ..r });
                if running > 0 {
                    let left = (r.left + r.right - p(22)) / 2;
                    let track = RECT { left, right: left + p(22), top: r.bottom - p(7), bottom: r.bottom - p(4) };
                    fill_round(dc, track, p(1), if share.is_some() { th.control } else { th.dim });
                    fill_round(dc, RECT { right: left + p(22) * share.unwrap_or(0) as i32 / 1000, ..track }, p(1), th.accent_text);
                }
            }
            Part::Sound => icon(tab.sound.icon(), true, th.text),
            // lit up on a store page, where it can add something
            Part::Extensions => {
                let offer = self.store_id().is_some();
                if self.exts.is_open() {
                    fill_round(dc, r, p(6), th.hover);
                }
                icon(icons::PUZZLE, true, if offer { th.accent_text } else { th.text });
                if offer {
                    fill_round(dc, RECT { left: r.right - p(11), right: r.right - p(5), top: r.top + p(4), bottom: r.top + p(10) }, p(3), th.accent_text);
                }
            }
            Part::Pinned(i) => if let Some(e) = self.pinned(i) {
                if hot || self.panel_of.as_ref() == Some(&e.id) {
                    fill_round(dc, r, p(6), th.hover);
                }
                self.draw_extension(dc, &e.id, th.text, r);
            },
            Part::Menu => {
                icon(icons::MENU, true, th.text);
                if self.update.is_some() || web::NEWER.get() {
                    fill_round(dc, RECT { left: r.right - p(11), right: r.right - p(5), top: r.top + p(4), bottom: r.top + p(10) }, p(3), th.accent_text);
                }
            }
            Part::Space => {
                back();
                self.label(dc, &self.name, self.tab, th.text, RECT { left: r.left + p(8), right: r.right - p(20), ..r }, DT_LEFT);
                self.icon(dc, icons::DOWN, th.dim, RECT { left: r.right - p(22), right: r.right - p(2), ..r });
            }
            Part::Section(_) => {} // `draw_sections` does those
            Part::Divider | Part::Divider2 | Part::DockEdge => fill(dc, r, if hot { th.hover } else { th.control }),
        }
    }

    /// The small picture of a tab: of its site, or of our own page.
    fn draw_tab_icon(&self, dc: HDC, t: &Tab, left: i32, r: RECT) -> bool {
        let p = |v| self.px(v);
        let y = (r.top + r.bottom - p(16)) / 2;
        let b = RECT { left, right: left + p(16), top: y, bottom: y + p(16) };
        if t.busy() {
            self.icon(dc, icons::LOADING, self.theme.accent_text, b);
        } else if !t.icon.is_invalid() {
            let _ = unsafe { DrawIconEx(dc, left, y, t.icon, p(16), p(16), 0, None, DI_NORMAL) };
        } else if let Some(i) = t.kind.icon() {
            self.icon(dc, i, self.theme.dim, b);
        } else if let Some(Badge::Letter(c)) = pages::initial(&t.url) {
            fill_round(dc, b, p(4), self.theme.control);
            self.label(dc, c.encode_utf8(&mut [0; 4]), self.tab, self.theme.text, b, DT_CENTER);
        } else {
            return false;
        }
        true
    }

    pub(super) fn draw_tab(&self, dc: HDC, i: usize, r: RECT) {
        let (th, p, t) = (self.theme, |v| self.px(v), &self.tabs[i]);
        let over = |i: usize| self.over_tab(i);
        let (front, side) = (i == self.active, self.on(Setting::Side));
        let joined = self.beside().contains(&t.id) && !front || self.picked.contains(&t.id);
        let hue = self.groups.iter().find(|g| g.id == t.group).map(|g| th.hue(g.hue));
        if side {
            if front || joined {
                fill_round(dc, r, p(8), th.bar);
            } else if over(i) {
                fill_round(dc, r, p(8), th.hover);
            }
            let mark = RECT { left: r.left + p(3), right: r.left + p(6), top: (r.top + r.bottom - p(16)) / 2, bottom: (r.top + r.bottom + p(16)) / 2 };
            if front || hue.is_some() {
                fill_round(dc, if hue.is_some() { RECT { top: r.top + p(2), bottom: r.bottom - p(2), ..mark } } else { mark }, p(1), hue.unwrap_or(th.accent_text));
            }
        } else {
            if front {
                fill_round(dc, RECT { bottom: r.bottom + p(8), ..r }, p(8), th.bar);
                feet(dc, r, p(8), th.bar);
                if let Some(c) = hue {
                    fill_round(dc, RECT { left: r.left + p(10), right: r.right - p(10), top: r.top, bottom: r.top + p(2) }, p(1), c);
                }
            } else if over(i) || joined {
                fill_round(dc, RECT { left: r.left + p(2), right: r.right - p(2), bottom: r.bottom - p(4), ..r }, p(8), th.hover);
            }
            if let Some(c) = hue.filter(|_| !front) {
                fill(dc, RECT { top: r.bottom - p(2), ..r }, c);
            }
            // where a tab ends that is just text, also after the last one; the active tab and the name of a group show it themselves
            let plain = |i: usize| i != self.active && !over(i);
            if plain(i) && plain(i + 1) && !joined && self.tabs.get(i + 1).is_none_or(|n| n.group == 0 || n.group == t.group) {
                let y = (r.top + r.bottom - p(16)) / 2;
                fill(dc, RECT { left: r.right - p(1), right: r.right, top: y, bottom: y + p(16) }, mix(self.strip_colour(), th.text, 0.3));
            }
        }
        let w = r.right - r.left;
        if t.pinned || w <= p(44) && !(front && !side) || side && self.narrow() {
            let x = if t.pinned && t.sound.shows() && !side { r.left + p(12) } else { r.left + (w - p(16)) / 2 };
            self.draw_tab_icon(dc, t, x, r);
            return;
        }
        let mut left = r.left + p(if side { 12 } else { 10 });
        if self.draw_tab_icon(dc, t, left, r) {
            left += p(24);
        }
        let mut right = r.right - p(6);
        let speaker = t.sound.shows() && w > p(80);
        right -= if self.has_cross(i, w) || speaker { p(24) } else { 0 };
        right -= if speaker { p(22) } else { 0 };
        let used = self.tabs.iter().filter(|o| o.last_used > t.last_used).count();
        if self.on(Setting::Traces) && !front && (1..=3).contains(&used) {
            let w = p(24 - 6 * used as i32);
            fill_round(dc, RECT { left, right: left + w, top: r.bottom - p(6), bottom: r.bottom - p(4) }, p(1), th.dim);
        }
        if t.jar > 0 {
            fill_round(dc, RECT { left: r.left + p(10), right: r.right - p(10), top: r.bottom - p(3), bottom: r.bottom - p(1) }, p(1), self.jar_colour(t.jar));
        }
        let asleep = t.asleep();
        if side && asleep && !front && !over(i) && !t.sound.shows() {
            right -= p(20);
            self.icon(dc, icons::MOON, th.dim, RECT { left: right, right: right + p(20), ..r });
        }
        self.label(dc, t.label(), self.tab, if asleep { th.dim } else { th.text }, RECT { left, right, ..r }, DT_LEFT);
    }

    /// What is above the list of our own pages, and instead of it when there is nothing in it.
    fn draw_page_top(&self, dc: HDC, tab: &Tab) {
        let (th, p) = (self.theme, |v| self.px(v));
        let (area, left, right) = (self.content(), self.side(), self.right_edge());
        let row = |a, b| RECT { left: left + p(12), right: right - p(4), top: area.top + p(a), bottom: area.top + p(b) };
        if tab.kind == Kind::Qr {
            return self.draw_qr(dc, tab);
        }
        fill(dc, area, th.page);
        self.draw_backdrop(dc, POINT::default());
        let (title, hint) = self.heading(tab);
        let below = self.list_top();
        let mut text = RECT { top: area.top + below, bottom: area.bottom, ..row(0, 0) };
        if tab.kind == Kind::Settings {
            self.draw_sections(dc);
            self.label(dc, &title, self.big, th.text, row(76, 114), DT_LEFT);
        } else if tab.kind != Kind::Home {
            self.label(dc, &title, self.big, th.text, row(26, 64), DT_LEFT);
        } else if self.store.private {
            let pad = self.home_pad();
            let r = RECT { top: area.top + pad + p(26), bottom: area.top + pad + p(64), ..text };
            let from = ((r.left + r.right - self.width_of(&title, self.big) - p(30)) / 2).max(r.left);
            self.icon(dc, icons::EYE_OFF, th.text, RECT { left: from, right: from + p(20), ..r });
            self.label(dc, &title, self.big, th.text, RECT { left: from + p(30), ..r }, DT_LEFT);
            text.top = area.top + pad + p(66);
        } else if below - self.home_pad() > p(40) {
            self.draw_home_top(dc);
        }
        self.write(dc, &hint, self.font, th.dim, text, DT_WORDBREAK | if tab.kind == Kind::Home { DT_CENTER } else { DT_LEFT });
        if tab.kind.hint().is_some() {
            let f = RECT { left, right, top: area.top + self.find_top(), bottom: area.top + self.find_top() + p(38) };
            fill_round(dc, f, p(10), th.field);
            if unsafe { GetFocus() } == self.find {
                ring(dc, f, p(10), p(2), th.accent_text);
            } else {
                ring(dc, f, p(10), p(1), th.control);
            }
            self.icon(dc, if tab.kind == Kind::Notes { icons::NOTE } else { icons::SEARCH }, th.dim, RECT { left: left + p(6), right: left + p(36), ..f });
        }
    }

    /// The menu at the left of the Settings page.
    fn draw_sections(&self, dc: HDC) {
        let (th, p, names, open) = (self.theme, |v| self.px(v), self.names_sections(), self.open_section());
        let area = self.content();
        if names {
            let title = RECT { left: area.left + p(24), right: area.left + self.menu_width(), top: area.top + p(26), bottom: area.top + p(64) };
            self.label(dc, Kind::Settings.name(), self.big, th.text, title, DT_LEFT);
        }
        for (part, r) in self.parts() {
            let Part::Section(i) = part else { continue };
            let chosen = open == Some(i);
            if chosen || self.hover == Some(part) {
                fill_round(dc, r, p(8), if chosen { th.control } else { th.hover });
            }
            if chosen {
                // a line too, and not the colour alone
                fill_round(dc, RECT { left: r.left, right: r.left + p(3), top: r.top + p(8), bottom: r.bottom - p(8) }, p(1), th.accent_text);
            }
            if self.focus == Some(part) {
                ring(dc, r, p(8), p(2), th.accent_text);
            }
            self.icon(dc, SECTION_ICONS[i], if chosen { th.accent_text } else { th.dim }, if names { RECT { left: r.left + p(10), right: r.left + p(34), ..r } } else { r });
            if names {
                self.label(dc, SECTIONS[i], self.font, th.text, RECT { left: r.left + p(44), right: r.right - p(6), ..r }, DT_LEFT);
            }
        }
    }

    /// The time, and under it the date and what was blocked.
    fn draw_home_top(&self, dc: HDC) {
        let (th, p) = (self.theme, |v| self.px(v));
        let top = self.content().top + self.home_pad();
        let row = |a, b| RECT { left: self.side(), right: self.right_edge(), top: top + p(a), bottom: top + p(b) };
        let (time, mut line) = pages::clock(now());
        let n = if self.on(Setting::Count) { shield::with(|s| s.total().0) } else { 0 };
        if n > 0 {
            line += &format!("  \u{b7}  {} ads blocked", pages::thousands(n));
        }
        self.label(dc, &time, self.clock, th.text, row(12, 68), DT_CENTER);
        let color = if self.store.text("backdrop").is_empty() { th.dim } else { th.text };
        self.label(dc, &line, self.font, color, row(70, 94), DT_CENTER);
    }

    fn draw_qr(&self, dc: HDC, tab: &Tab) {
        let (th, p, area) = (self.theme, |v| self.px(v), self.content());
        let mid = (area.left + area.right) / 2;
        let row = |a, b| RECT { left: self.side(), right: self.right_edge(), top: area.top + a, bottom: area.top + b };
        fill(dc, area, th.page);
        self.label(dc, "Point a phone's camera at this", self.big, th.text, row(p(26), p(64)), DT_CENTER);
        let Some(code) = tools::qr(&tab.url) else {
            return self.label(dc, "This address is too long for a QR code.", self.font, th.dim, row(p(76), p(100)), DT_CENTER);
        };
        // cameras need an empty edge of 4 squares, and dark on light whatever the theme
        let n = code.len() as i32;
        let one = ((area.bottom - area.top - p(140)).min(p(420)) / (n + 8)).max(2);
        let (left, top) = (mid - one * (n + 8) / 2, area.top + p(76));
        fill(dc, RECT { left, top, right: left + one * (n + 8), bottom: top + one * (n + 8) }, 0xffffff);
        for (y, line) in code.iter().enumerate() {
            for (x, _) in line.iter().enumerate().filter(|(_, d)| **d) {
                let (x, y) = (left + one * (x as i32 + 4), top + one * (y as i32 + 4));
                fill(dc, RECT { left: x, top: y, right: x + one, bottom: y + one }, 0);
            }
        }
        let under = p(76) + one * (n + 8) + p(12);
        self.label(dc, short(&tab.url), self.font, th.dim, row(under, under + self.tx(24)), DT_CENTER);
    }

    // ---- rows ----

    pub fn draw_row(&self, d: &DRAWITEMSTRUCT) {
        if d.hwndItem == self.list {
            // the list box doesn't know how far it is scrolled, so it never draws a row itself
            let _ = unsafe { InvalidateRect(Some(self.list), None, false) };
            return;
        }
        let Some(row) = self.drops.get(d.itemID as usize) else { return };
        let hot = d.itemState.0 & ODS_SELECTED.0 != 0 || row.enter && !self.has_drop();
        self.off_screen(d, |dc, all| self.draw_drop(dc, row, all, hot, d.itemID == 0, d.itemID as usize + 1 == self.drops.len()));
    }

    /// A suggestion, all on one line: icon and words stand right under those of the address bar.
    fn draw_drop(&self, dc: HDC, row: &Row, r: RECT, hot: bool, first: bool, last: bool) {
        let (th, p) = (self.theme, |v| self.px(v));
        // each row draws its part of the line around the whole list
        let all = RECT { top: if first { r.top } else { r.top - p(20) }, bottom: if last { r.bottom } else { r.bottom + p(20) }, ..r };
        ring(dc, all, p(DROP_ROUND), p(1), th.control);
        if hot {
            fill_round(dc, RECT { left: r.left + p(4), top: r.top + p(3), right: r.right - p(4), bottom: r.bottom - p(3) }, p(8), th.hover);
        }
        let at = RECT { left: r.left + p(4), right: r.left + p(32), ..r };
        match &row.badge {
            Some(Badge::Letter(c)) => match self.face(if let Act::Open(url) = &row.act { short(url) } else { &row.note }, p(18)) {
                Some(face) => self.draw_face(dc, face, at.left + p(5), (r.top + r.bottom - p(18)) / 2),
                None => {
                    let top = (r.top + r.bottom - p(22)) / 2;
                    let plate = RECT { left: at.left + p(3), top, right: at.left + p(25), bottom: top + p(22) };
                    fill_round(dc, plate, p(6), th.control);
                    self.label(dc, c.encode_utf8(&mut [0; 4]), self.tab, th.text, plate, DT_CENTER);
                }
            },
            Some(Badge::Icon(i)) => self.icon(dc, *i, if hot { th.text } else { th.dim }, at),
            Some(Badge::Extension(_)) | None => {}
        }
        let mut right = r.right - p(16);
        if row.gone.is_some() {
            right = r.right - p(DROP_CROSS);
            if hot {
                self.icon(dc, icons::CLOSE, th.text, RECT { left: right, right: r.right - p(4), ..r });
            }
        }
        let mut left = r.left + p(40);
        if !row.right.is_empty() {
            let w = self.width_of(&row.right, self.small).min((right - left) / 2);
            self.label(dc, &row.right, self.small, th.dim, RECT { left: right - w, right, ..r }, DT_RIGHT);
            right -= w + p(16);
        }
        // the words in front that were typed already are paler, so what is new stands out
        let (typed, rest) = row.title.split_at(row.known.unwrap_or(0));
        let (typed, rest) = if right_to_left(typed) || right_to_left(rest) { ("", row.title.as_str()) } else { (typed, rest) };
        for (part, color) in [(typed, th.dim), (rest, th.text)] {
            self.label(dc, part, self.font, color, RECT { left: left.min(right), right, ..r }, DT_LEFT);
            left += self.text_width(part);
        }
        // a whole column of "Search with Google" says nothing new
        if row.known.is_none() || hot {
            left += p(12);
            if right - left > p(60) {
                self.label(dc, &row.note, self.small, th.dim, RECT { left, right, ..r }, DT_LEFT);
            }
        }
    }

    /// Draw a row off screen first, so a half-drawn one is never on the screen.
    pub(super) fn off_screen(&self, d: &DRAWITEMSTRUCT, draw: impl FnOnce(HDC, RECT)) {
        let r = d.rcItem;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        unsafe {
            let dc = CreateCompatibleDC(Some(d.hDC));
            // in our own memory: GDI+ fetches a compatible one back from the driver for every shape, five times slower
            let head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let bmp = CreateDIBSection(None, &head, DIB_RGB_COLORS, &mut std::ptr::null_mut(), None, 0).unwrap_or_default();
            let old = SelectObject(dc, bmp.into());
            let all = RECT { left: 0, top: 0, right: w, bottom: h };
            FillRect(dc, &all, self.bar_brush);
            draw(dc, all);
            let _ = BitBlt(d.hDC, r.left, r.top, w, h, Some(dc), 0, 0, SRCCOPY);
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(dc);
        }
    }

    /// A site on the home page: its picture on a small plate, and its name.
    fn draw_tile(&self, dc: HDC, row: &Row, r: RECT, hot: bool, focus: bool) {
        let (th, p) = (self.theme, |v| self.px(v));
        if hot {
            fill_round(dc, r, p(12), th.hover);
        } else if !self.store.text("backdrop").is_empty() {
            fill_round(dc, r, p(12), th.card); // the name has to be readable on any picture
        }
        if focus {
            ring(dc, r, p(12), p(2), th.accent_text);
        }
        let left = (r.left + r.right - p(52)) / 2;
        let plate = RECT { left, right: left + p(52), top: r.top + p(6), bottom: r.top + p(58) };
        fill_round(dc, plate, p(14), th.card);
        ring(dc, plate, p(14), p(1), th.control);
        let name = RECT { left: r.left + p(2), right: r.right - p(2), top: r.top + p(61), bottom: r.bottom - p(5) };
        match &row.badge {
            Some(Badge::Letter(_)) if let Some(icon) = (if let Act::Open(url) = &row.act { self.face_or_ask(url, p(32)) } else { self.face(&row.note, p(32)) }) => {
                self.draw_face(dc, icon, plate.left + p(10), plate.top + p(10));
            }
            Some(Badge::Letter(c)) => {
                // the same site always has the same colour
                let site = row.note.split('/').next().unwrap_or("").bytes().fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
                self.label(dc, c.encode_utf8(&mut [0; 4]), self.big, th.hue(site), plate, DT_CENTER);
            }
            Some(Badge::Icon(i)) => self.icon_of(dc, *i, th.accent_text, plate, p(26)),
            _ => {}
        }
        self.label(dc, &row.title, self.small, th.text, name, DT_CENTER);
        if hot && row.gone.is_some() {
            self.icon(dc, icons::CLOSE, th.text, RECT { left: r.right - p(26), right: r.right - p(4), top: r.top + p(4), bottom: r.top + p(26) });
        }
    }

    /// `card`: the row is part of a group with a background, and is its first or last.
    pub(super) fn draw_row_on(&self, dc: HDC, row: &Row, r: RECT, hot: bool, focus: bool, card: Option<(bool, bool)>) {
        if let Some(art) = row.art {
            return self.draw_art(dc, art, row, r, hot, focus);
        }
        if row.tile {
            return self.draw_tile(dc, row, r, hot, focus);
        }
        let (th, p, t) = (self.theme, |v| self.px(v), |v| self.tx(v));
        let mut left = r.left + p(12);
        if row.head {
            return self.label(dc, &row.title, self.font, th.dim, RECT { left, top: r.bottom - t(26), bottom: r.bottom - t(6), ..r }, DT_LEFT);
        }
        if let Some((first, last)) = card {
            // the rounding that isn't wanted is outside this row, where nothing is drawn
            let all = RECT { top: if first { r.top } else { r.top - p(20) }, bottom: if last { r.bottom } else { r.bottom + p(20) }, ..r };
            fill_round(dc, all, p(10), th.card);
            ring(dc, all, p(10), p(1), th.control);
            if !last {
                fill(dc, RECT { left, right: r.right - p(12), top: r.bottom - 1, bottom: r.bottom }, th.hover);
            }
            if hot {
                fill_round(dc, RECT { left: r.left + p(4), top: r.top + p(2), right: r.right - p(4), bottom: r.bottom - p(3) }, p(6), th.hover);
            }
        } else if hot {
            fill_round(dc, r, p(8), th.hover);
        }
        if focus {
            fill_round(dc, RECT { left: r.left + p(4), right: r.left + p(7), top: r.top + p(14), bottom: r.bottom - p(14) }, p(1), th.accent_text);
        }
        if let Some(badge) = &row.badge {
            let y = (r.top + r.bottom - p(28)) / 2;
            let b = RECT { left, top: y, right: left + p(28), bottom: y + p(28) };
            fill_round(dc, b, p(6), th.control);
            match badge {
                Badge::Letter(c) => match self.face(if let Act::Open(url) = &row.act { short(url) } else { &row.note }, p(18)) {
                    Some(face) => self.draw_face(dc, face, b.left + p(5), b.top + p(5)),
                    None => self.label(dc, c.encode_utf8(&mut [0; 4]), self.font, th.text, b, DT_CENTER),
                },
                Badge::Icon(i) => self.icon(dc, *i, th.text, b),
                Badge::Extension(id) => self.draw_extension(dc, id, th.text, b),
            }
            left += p(40);
        }
        let mut right = r.right - p(12);
        if row.gone.is_some() || row.more {
            right = r.right - p(40);
            // the only thing to do with these, so it always shows
            if hot || matches!(row.gone, Some(Gone::AdsAllowed(_) | Gone::Hidden(_) | Gone::Awake(_))) {
                self.icon(dc, if row.more { icons::DOTS } else { icons::CLOSE }, th.text, RECT { left: right, right: r.right, ..r });
            }
        }
        if let Some(on) = row.on {
            let (w, h) = (p(38), p(20));
            let (x, y) = (right - w, (r.top + r.bottom - h) / 2);
            let all = RECT { left: x, top: y, right: x + w, bottom: y + h };
            // off is only an outline, so that the shape tells it too and not the colour alone
            if on { fill_round(dc, all, h / 2, th.accent) } else { ring(dc, all, h / 2, p(2), th.dim) }
            let (k, edge) = if on { (x + w - h + p(3), p(3)) } else { (x + p(5), p(5)) };
            fill_round(dc, RECT { left: k, top: y + edge, right: k + h - 2 * edge, bottom: y + h - edge }, h / 2, if on { th.card } else { th.dim });
            right -= p(56);
        }
        if row.pill && row.right.is_empty() {
            self.icon(dc, icons::NEXT, th.dim, RECT { left: right - p(26), right, ..r });
            right -= p(34);
        } else if row.pill {
            let menu = row.opens_menu();
            let b = RECT { left: right - self.text_width(&row.right) - p(if menu { PILL + 22 } else { PILL }), top: (r.top + r.bottom - t(30)) / 2, right, bottom: (r.top + r.bottom + t(30)) / 2 };
            fill_round(dc, b, p(6), th.control);
            self.label(dc, &row.right, self.font, th.text, RECT { left: b.left + p(12), ..b }, DT_LEFT);
            if menu {
                self.icon(dc, icons::DOWN, th.text, RECT { left: right - p(26), right: right - p(10), ..b });
            }
            right = b.left - p(12);
        } else if !row.right.is_empty() {
            let w = self.text_width(&row.right).min((right - left) / 2);
            self.label(dc, &row.right, self.font, th.dim, RECT { left: right - w - p(8), right: right - p(4), ..r }, DT_RIGHT);
            right -= w + p(20);
        }
        let name = if row.note.is_empty() { RECT { left, right, ..r } } else { RECT { left, right, top: r.top + t(5), bottom: r.top + t(25) } };
        if row.long {
            let lines = self.title_lines(&row.title, r.right - r.left);
            let side = if lines > 1 && right_to_left(&row.title) { DT_RIGHT } else { DT_LEFT };
            self.write(dc, &row.title, self.font, th.text, RECT { bottom: name.top + lines * self.line(), ..name }, DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS | side);
        } else {
            self.label(dc, &row.title, self.font, th.text, name, DT_LEFT);
        }
        self.label(dc, &row.note, self.small, th.dim, RECT { left, right, top: r.bottom - t(24), bottom: r.bottom - t(4) }, DT_LEFT);
        if let Some(share) = row.bar {
            let track = RECT { left, right: r.right - p(12), top: r.bottom - p(5), bottom: r.bottom - p(2) };
            fill_round(dc, track, p(1), th.control);
            fill_round(dc, RECT { right: left + (track.right - left) * share.min(1000) as i32 / 1000, ..track }, p(1), th.accent_text);
        }
    }
}

/// In the order of `SECTIONS`.
const SECTION_ICONS: [Icon; SECTIONS.len()] = [icons::HOME, icons::SUN, icons::NEW_TAB, icons::TABS, icons::SHIELD, icons::LOCK, icons::SEARCH, icons::PERSON, icons::PUZZLE, icons::DOWNLOAD, icons::CHIP, icons::WRENCH, icons::INFO];

fn bar_name(b: &Entry) -> &str {
    layout::bar_name(b)
}

/// Marks text that is drawn from left to right whatever it is made of, such as the name of a file: its ending belongs at the right.
pub(super) const FROM_LEFT: char = '\u{200e}';

/// Whether the first letter belongs to Hebrew, Arabic or their relatives.
pub(super) fn right_to_left(s: &str) -> bool {
    !s.starts_with(FROM_LEFT) && s.chars().find(|c| c.is_alphabetic()).is_some_and(|c| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fefc}'))
}

pub(super) fn fill(dc: HDC, r: RECT, color: u32) {
    unsafe {
        let brush = CreateSolidBrush(rgb(color));
        FillRect(dc, &r, brush);
        let _ = DeleteObject(brush.into());
    }
}

/// A picture in memory to draw on. GDI+ is much faster on one of these than on what `CreateCompatibleBitmap` makes.
pub(super) fn canvas(screen: HDC, w: i32, h: i32) -> HBITMAP {
    let head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    unsafe { CreateDIBSection(Some(screen), &head, DIB_RGB_COLORS, &mut std::ptr::null_mut(), None, 0) }.unwrap_or_default()
}

/// How much of the usual rounding corners get, in percent.
static ROUND: AtomicI32 = AtomicI32::new(100);

/// What is left of this rounding.
pub(super) fn cut(radius: i32) -> i32 {
    (radius * ROUND.load(Relaxed) / 100).max(1)
}

/// Draw with other corners than the ones that were chosen.
pub(super) fn with_corners(percent: i32, draw: impl FnOnce()) {
    let usual = ROUND.swap(percent, Relaxed);
    draw();
    ROUND.store(usual, Relaxed);
}

/// The corners of a window that Windows rounds itself.
pub(super) fn corners(usual: DWM_WINDOW_CORNER_PREFERENCE) -> DWM_WINDOW_CORNER_PREFERENCE {
    if ROUND.load(Relaxed) == 0 { DWMWCP_DONOTROUND } else { usual }
}

/// A smooth-edged rounded rectangle, to fill or to draw (GDI's own has jagged corners).
fn rounded(dc: HDC, r: RECT, radius: i32, draw: impl FnOnce(*mut GpGraphics, *mut GpPath)) {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    // what is as round as it can be stays that way: switches, sliders, dots
    let radius = if radius * 2 + 1 < w.min(h) { cut(radius) } else { radius };
    let d = (radius * 2).min(w).min(h);
    if d <= 0 {
        return;
    }
    unsafe {
        let (mut g, mut path) = (std::ptr::null_mut(), std::ptr::null_mut());
        GdipCreateFromHDC(dc, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipCreatePath(FillModeAlternate, &mut path);
        for (x, y, a) in [(r.left, r.top, 180.), (r.right - d, r.top, 270.), (r.right - d, r.bottom - d, 0.), (r.left, r.bottom - d, 90.)] {
            GdipAddPathArcI(path, x, y, d, d, a, 90.);
        }
        GdipClosePathFigure(path);
        draw(g, path);
        GdipDeletePath(path);
        GdipDeleteGraphics(g);
    }
}

/// The curves at the foot of the active tab, to the left and the right of `r`, into the toolbar.
fn feet(dc: HDC, r: RECT, radius: i32, color: u32) {
    let s = cut(radius);
    if s <= 0 {
        return;
    }
    unsafe {
        let (mut g, mut path, mut brush) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
        GdipCreateFromHDC(dc, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipCreateSolidFill(0xff000000 | color, &mut brush);
        GdipCreatePath(FillModeAlternate, &mut path);
        // each is the corner between the tab and the toolbar, without a quarter of a circle; one pixel into both, so no seam shows
        for (x, circle, from, turn) in [(r.left + 1, r.left - 2 * s, 0., 90.), (r.right - 2, r.right - 1, 180., -90.)] {
            GdipAddPathArcI(path, circle, r.bottom - 2 * s, 2 * s, 2 * s, from, turn);
            GdipAddPathLine(path, x as f32, r.bottom as f32, x as f32, (r.bottom - s) as f32);
            GdipClosePathFigure(path);
        }
        GdipFillPath(g, brush as _, path);
        GdipDeletePath(path);
        GdipDeleteBrush(brush as _);
        GdipDeleteGraphics(g);
    }
}

pub(super) fn fill_round(dc: HDC, r: RECT, radius: i32, color: u32) {
    rounded(dc, r, radius, |g, path| unsafe {
        let mut brush = std::ptr::null_mut();
        GdipCreateSolidFill(0xff000000 | color, &mut brush);
        GdipFillPath(g, brush as _, path);
        GdipDeleteBrush(brush as _);
    });
}

/// Every point of `r` in the colour of its place, 0 to 1 to the right and down.
pub(super) fn shade(dc: HDC, r: RECT, color: impl Fn(f32, f32) -> u32) {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let dots: Vec<u32> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| color(x as f32 / (w - 1).max(1) as f32, y as f32 / (h - 1).max(1) as f32)).collect();
    let head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    unsafe { StretchDIBits(dc, r.left, r.top, w, h, 0, 0, w, h, Some(dots.as_ptr() as _), &head, DIB_RGB_COLORS, SRCCOPY) };
}

/// Water as high as `r`, three calm layers of it. (0, 0) of `dc` is at `at`.
pub(super) fn draw_water(dc: HDC, r: RECT, at: POINT, colors: [u32; 3]) {
    let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    let (left, top, bottom) = ((r.left - at.x) as f32, (r.top - at.y) as f32, (r.bottom - at.y) as f32);
    unsafe {
        let mut g = std::ptr::null_mut();
        GdipCreateFromHDC(dc, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        for (i, color) in colors.into_iter().enumerate() {
            let turn = i as f32 * 2.1;
            let points: Vec<PointF> = (0..=12).map(|n| {
                let x = n as f32 / 12.;
                PointF { X: left + w * x, Y: top + h * (0.12 + 0.3 * i as f32 + 0.07 * (x * 7. + turn).sin() + 0.025 * (x * 13. + 2. * turn).sin()) }
            }).collect();
            let (mut path, mut brush) = (std::ptr::null_mut(), std::ptr::null_mut());
            GdipCreatePath(FillModeAlternate, &mut path);
            GdipAddPathCurve(path, points.as_ptr(), points.len() as i32);
            GdipAddPathLine(path, left + w, bottom, left, bottom);
            GdipClosePathFigure(path);
            GdipCreateSolidFill(0xff000000 | color, &mut brush);
            GdipFillPath(g, brush as _, path);
            GdipDeleteBrush(brush as _);
            GdipDeletePath(path);
        }
        GdipDeleteGraphics(g);
    }
}

/// `part` of 1 is all of the second colour.
pub(super) fn mix(a: u32, b: u32, part: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |all, at| {
        let (a, b) = ((a >> at & 0xff) as f32, (b >> at & 0xff) as f32);
        all << 8 | (a + (b - a) * part).round() as u32
    })
}

/// From one colour to the next, evenly, to the right or `down`.
pub(super) fn blend(dc: HDC, r: RECT, radius: i32, down: bool, colors: &[u32]) {
    let colors: Vec<u32> = colors.iter().map(|c| 0xff000000 | c).collect();
    let at: Vec<f32> = (0..colors.len()).map(|i| i as f32 / (colors.len() - 1) as f32).collect();
    // it starts again at its end, so that is outside
    let (from, to) = (Point { X: r.left - 1, Y: r.top - 1 }, if down { Point { X: r.left - 1, Y: r.bottom + 1 } } else { Point { X: r.right + 1, Y: r.top - 1 } });
    rounded(dc, r, radius.max(1), |g, path| unsafe {
        let mut brush = std::ptr::null_mut();
        GdipCreateLineBrushI(&from, &to, colors[0], colors[1], WrapModeTile, &mut brush);
        GdipSetLinePresetBlend(brush, colors.as_ptr(), at.as_ptr(), at.len() as i32);
        GdipFillPath(g, brush as _, path);
        GdipDeleteBrush(brush as _);
    });
}

/// A line along the inside of the edge.
pub(super) fn ring(dc: HDC, r: RECT, radius: i32, wide: i32, color: u32) {
    let by = wide / 2;
    rounded(dc, RECT { left: r.left + by, top: r.top + by, right: r.right - by - 1, bottom: r.bottom - by - 1 }, radius - by, |g, path| unsafe {
        let mut pen = std::ptr::null_mut();
        GdipCreatePen1(0xff000000 | color, wide as f32, UnitWorld, &mut pen);
        GdipDrawPath(g, pen, path);
        GdipDeletePen(pen);
    });
}

impl Kind {
    fn icon(self) -> Option<Icon> {
        Some(match self {
            Kind::Home => icons::HOME,
            Kind::Marks => icons::STAR,
            Kind::History | Kind::Clear => icons::CLOCK,
            Kind::Downloads => icons::DOWNLOAD,
            Kind::Notes => icons::NOTE,
            Kind::Extensions => icons::PUZZLE,
            Kind::Settings | Kind::Permissions | Kind::Memory => icons::SLIDERS,
            Kind::Cookies | Kind::Check => icons::SHIELD,
            Kind::Help => icons::HELP,
            Kind::Qr => icons::FILE,
            Kind::Web => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_order() {
        assert!(right_to_left("\u{5e9}\u{5dc}\u{5d5}\u{5dd} world") && right_to_left("12: \u{645}"));
        assert!(!right_to_left("\u{200e}\u{5d3}\u{5d5}\u{5d7}.pdf"));
        assert!(!right_to_left("Hello \u{5e9}") && !right_to_left("123") && !right_to_left(""));
    }
}
