//! Where everything goes, and what the mouse and the keyboard do there.
use super::*;

/// Things in a row that is too narrow for them: the first one shown and how many fit. It moves no further
/// than it takes to show `keep`, and leaves no empty room at the end.
fn window_of(sizes: &[i32], keep: Option<usize>, first: usize, room: i32) -> (usize, usize) {
    let fit = |from: usize| {
        let mut left = room;
        sizes[from..].iter().take_while(|s| { left -= **s; left >= 0 }).count()
    };
    let mut first = first.min(sizes.len());
    if let Some(k) = keep {
        first = first.min(k);
        while first < k && first + fit(first) <= k {
            first += 1;
        }
    }
    while first > 0 && first - 1 + fit(first - 1) == sizes.len() {
        first -= 1;
    }
    (first, fit(first))
}

/// The buttons that go first when the toolbar is too narrow for all of them. The main menu has them then.
const SPARE: [Part; 8] = [Part::Star, Part::Dark, Part::Downloads, Part::Sound, Part::Forward, Part::Home, Part::Shield, Part::Extensions];

/// How many of those have to go. `free` is what the address would have with all of them, `least` what it needs.
fn spared(widths: [i32; 8], free: i32, least: i32) -> usize {
    let mut free = free;
    widths.iter().take_while(|w| { let more = free < least; free += **w; more }).count()
}

/// How far the first section is below the toolbar, under the title of the Settings page.
const MENU_TOP: i32 = 76;

/// The parts of the window that a key press can reach, in order.
#[derive(Clone, Copy, PartialEq)]
enum Area { Address, Toolbar, Tabs, Bar, Notice, Menu, Page }

const AREAS: [Area; 7] = [Area::Address, Area::Toolbar, Area::Tabs, Area::Bar, Area::Notice, Area::Menu, Area::Page];

fn area_of(p: Part) -> Area {
    match p {
        Part::Tab(_) | Part::CloseTab(_) | Part::Mute(_) | Part::Group(_) | Part::Hidden(_) | Part::NewTab | Part::Search | Part::Space => Area::Tabs,
        Part::Bookmark(_) | Part::Folder(_) | Part::MoreMarks => Area::Bar,
        Part::Section(_) => Area::Menu,
        _ => Area::Toolbar,
    }
}

impl App {
    pub(super) fn px(&self, v: i32) -> i32 {
        v * self.dpi() / 96
    }

    pub(super) fn dpi(&self) -> i32 {
        // to test another scaling than the one of the screen
        #[cfg(debug_assertions)]
        if let Some(dpi) = std::env::var("AQUALITE_DPI").ok().and_then(|d| d.parse().ok()) {
            return dpi;
        }
        unsafe { GetDpiForWindow(self.hwnd) as i32 }
    }

    /// Heights of things with text in them, which grow with Windows' text size.
    pub(super) fn tx(&self, v: i32) -> i32 {
        self.px(v) * self.scale / 100
    }

    pub(super) fn client(&self) -> RECT {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        r
    }

    /// Height of the tabs on top; none when they are at the side.
    pub(super) fn strip_h(&self) -> i32 {
        if self.bare { self.px(34) } else if self.on(Setting::Side) { 0 } else { self.px(if self.on(Setting::Compact) { 32 } else { 38 }) }
    }

    pub(super) fn bar_h(&self) -> i32 {
        if self.bare { 0 } else { self.px(if self.on(Setting::Compact) { 34 } else { 40 }) }
    }

    /// Width of the tabs at the side.
    pub(super) fn column(&self) -> i32 {
        match self.on(Setting::Side) && self.bars() {
            false => 0,
            true if self.narrow() => self.px(48),
            true => self.px([220, 160, 300][self.setting(Setting::SideWidth).min(2)]),
        }
    }

    pub(super) fn narrow(&self) -> bool {
        self.client().right < self.px(720) || match self.setting(Setting::SideSmall) { 0 => false, 1 => true, _ => !self.side_open }
    }

    /// Only wide enough for something like a chat beside another window.
    pub(super) fn slim(&self) -> bool {
        self.client().right < self.px(460)
    }

    pub fn needs_width(&self) -> bool {
        self.on(Setting::Side) && !self.bare
    }

    /// Tabs that go to the side of a window that is too narrow for that.
    pub(super) fn widen(&self) {
        let mut r = RECT::default();
        unsafe {
            let still = self.restore.is_some() || self.minimised() || IsZoomed(self.hwnd).as_bool();
            if self.needs_width() && !still && GetWindowRect(self.hwnd, &mut r).is_ok() && r.right - r.left < self.px(436) {
                let _ = SetWindowPos(self.hwnd, None, 0, 0, self.px(436), r.bottom - r.top, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    }

    /// The toolbar and the tabs are there. In full screen only while the mouse is at the top.
    pub(super) fn bars(&self) -> bool {
        self.restore.is_none() || self.peeking
    }

    /// Where the tabs are.
    pub(super) fn strip_area(&self) -> RECT {
        let all = self.client();
        if !self.on(Setting::Side) {
            return RECT { bottom: self.strip_h(), ..all };
        }
        let w = self.column();
        let (left, right) = if self.on(Setting::SideRight) { (all.right - w, all.right) } else { (0, w) };
        RECT { left, right, top: self.bar_h(), bottom: all.bottom }
    }

    /// In full screen: show the toolbar when the mouse is at the top, and put it away when it is gone from there.
    pub(super) fn peek(&mut self) {
        let mut p = POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        let ours = unsafe { GetForegroundWindow() } == self.hwnd;
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        let typing = unsafe { GetFocus() } == self.edit || !self.drops.is_empty();
        let over = if self.peeking { p.y < self.strip_h() + self.bar_h() + self.bar_height() + self.px(12) || typing } else { (0..2).contains(&p.y) && (0..self.client().right).contains(&p.x) };
        if self.restore.is_some() && ours && over != self.peeking {
            self.peeking = over;
            self.layout();
        }
    }

    pub(super) fn bar_height(&self) -> i32 {
        let shown = self.on(Setting::Bar) && !(self.on(Setting::BarHome) && self.front().is_some_and(|t| t.kind != Kind::Home));
        if shown && !self.bar_widths.is_empty() && self.bars() { self.px(if self.on(Setting::Compact) { 26 } else { 32 }) } else { 0 }
    }

    pub(super) fn measure_bar(&mut self) {
        // the sizes of Brave: 150 at most with everything
        let wide = |s: &str, more: i32| (self.width_of(s, self.tab) + self.px(more)).min(self.px(150));
        let width = |b: &Entry| match self.setting(Setting::BarLook) { 0 => wide(bar_name(b), 34), 1 => wide(bar_name(b), 12), _ => self.px(28) };
        let (folders, mut out) = (self.store.folders(), Vec::<(Part, i32)>::new());
        for (i, b) in self.store.bookmarks.iter().enumerate().filter(|(_, b)| b.place != LATER) {
            if b.place.is_empty() {
                out.push((Part::Bookmark(i), width(b)));
                continue;
            }
            // a folder is where its first bookmark is
            let top = b.place.split(store::INSIDE).next();
            if let Some(n) = folders.iter().position(|f| Some(*f) == top) && !out.iter().any(|o| o.0 == Part::Folder(n)) {
                out.push((Part::Folder(n), wide(folders[n], 34)));
            }
        }
        self.bar_widths = out;
    }

    /// Where pages go: beside the side panel.
    pub(super) fn content(&self) -> RECT {
        let (r, gap) = (self.room(), self.px(6));
        match self.dock_rect() {
            Some(d) if d.left > r.left => RECT { right: d.left - gap, ..r },
            Some(d) => RECT { left: d.right + gap, ..r },
            None => r,
        }
    }

    pub(super) fn room(&self) -> RECT {
        let all = self.client();
        let top = if self.bars() { self.strip_h() + self.bar_h() + self.bar_height() } else { 0 };
        // what only shows for a moment pushes the page aside, so that doesn't have to be laid out again
        let down = if self.peeking { top } else { 0 };
        let (w, right) = (self.column(), self.on(Setting::SideRight));
        let over = if self.side_open && w > 0 { w - self.px(48) } else { 0 };
        let r = RECT { top, bottom: all.bottom + down, ..all };
        if right { RECT { left: -over, right: all.right - w, ..r } } else { RECT { left: w, right: all.right + over, ..r } }
    }

    pub(super) fn chip_text(&self, g: &Group) -> String {
        let n = self.tabs.iter().filter(|t| t.group == g.id).count();
        if g.folded || g.name.is_empty() { format!("{} {n}", g.name).trim().into() } else { g.name.clone() }
    }

    /// Group names and tabs that aren't pinned, in order. Of a folded group only the name, and the tab in front.
    fn strip_items(&self) -> Vec<Part> {
        let (mut out, mut last) = (vec![], 0);
        for (i, t) in self.tabs.iter().enumerate().filter(|(_, t)| !t.pinned) {
            let group = self.groups.iter().find(|g| g.id == t.group);
            if let Some(g) = group.filter(|g| g.id != last) {
                out.push(Part::Group(g.id));
            }
            last = t.group;
            if group.is_none_or(|g| !g.folded) || i == self.active {
                out.push(Part::Tab(i));
            }
        }
        out
    }

    /// The part of the items that fits, starting where the user left it.
    /// `lost`: something else is left out already.
    fn shown_items(&self, items: &[Part], sizes: &[i32], room: i32, lost: bool) -> (usize, usize) {
        let keep = items.iter().position(|p| *p == Part::Tab(self.active)).filter(|_| self.follow.get());
        let more = self.px(40);
        let mut out = window_of(sizes, keep, self.first_tab.get(), room);
        if out.1 < items.len() || lost {
            out = window_of(sizes, keep, self.first_tab.get(), room - more); // room for "+12"
        }
        self.first_tab.set(out.0);
        out
    }

    /// How many tabs are outside the strip.
    fn left_out(items: &[Part], (first, n): (usize, usize)) -> usize {
        items.iter().enumerate().filter(|(i, p)| matches!(p, Part::Tab(_)) && !(first..first + n).contains(i)).count()
    }

    /// Room for the word "Private".
    pub(super) fn private_room(&self) -> i32 {
        if !self.store.private || self.slim() { 0 } else { self.px(if self.client().right < self.px(700) { 36 } else { 84 }) }
    }

    fn strip_parts(&self, out: &mut Vec<(Part, RECT)>, captions: i32) {
        let (p, bottom, compact) = (|v| self.px(v), self.strip_h(), self.on(Setting::Compact));
        let (top, mid) = (p(if compact { 4 } else { 6 }), p(if compact { 18 } else { 22 }));
        let small = |right: i32| RECT { left: right - p(20), top: mid - p(10), right, bottom: mid + p(10) };
        let mut x = p(8);
        if self.has_mates() && !self.slim() {
            let w = (self.width_of(&self.name, self.tab) + p(30)).min(p(140));
            out.push((Part::Space, RECT { left: x, top: mid - p(12), right: x + w, bottom: mid + p(12) }));
            x += w + p(8);
        }
        let search = !self.on(Setting::HideSearch) && !self.slim();
        // always a bit of window left to drag it by, however many tabs there are
        let end = captions - if search { p(36) } else { 0 } - self.private_room() - p(if self.slim() { 24 } else { 44 });
        let (from, mut lost) = (x, 0);
        for (i, t) in self.tabs.iter().enumerate().take_while(|(_, t)| t.pinned) {
            let w = p(if t.sound.shows() { 60 } else { 40 });
            // with room behind them for one tab and the number of the others
            if x + w > end - p(36 + 130) && i != self.active {
                lost += 1;
                continue;
            }
            out.push((Part::Tab(i), RECT { left: x, top, right: x + w, bottom }));
            if t.sound.shows() {
                out.push((Part::Mute(i), small(x + p(54))));
            }
            x += w;
        }
        x += if x > from { p(8) } else { 0 };
        let room = end - p(36) - x;
        let items = self.strip_items();
        let chips: Vec<i32> = items.iter().map(|i| match i {
            Part::Group(id) => self.groups.iter().find(|g| g.id == *id).map_or(0, |g| self.width_of(&self.chip_text(g), self.tab).min(p(104)) + p(22)),
            _ => 0,
        }).collect();
        let n = chips.iter().filter(|w| **w == 0).count() as i32;
        let tw = self.tab_width.get().unwrap_or(((room - chips.iter().sum::<i32>()) / n.max(1)).clamp(p([40, 90, 140, 220][self.setting(Setting::TabSize).min(3)]).min(room - p(40)).max(p(40)), p(220)));
        let sizes: Vec<i32> = chips.iter().map(|w| if *w > 0 { *w } else { tw }).collect();
        let (first, shown) = self.shown_items(&items, &sizes, room, lost > 0);
        for (part, w) in items.iter().zip(&sizes).skip(first).take(shown) {
            match *part {
                Part::Tab(i) => {
                    out.push((Part::Tab(i), RECT { left: x, top, right: x + tw, bottom }));
                    if self.has_cross(i, tw) {
                        out.push((Part::CloseTab(i), small(x + tw - p(8))));
                    }
                    // it stays in its place when the cross comes, or a click on it would close the tab
                    if tw > p(80) && self.tabs[i].sound.shows() {
                        out.push((Part::Mute(i), small(x + tw - p(if self.on(Setting::HideCross) { 8 } else { 30 }))));
                    }
                }
                part => out.push((part, RECT { left: x + p(2), top: mid - p(10), right: x + w - p(4), bottom: mid + p(10) })),
            }
            x += w;
        }
        let hidden = Self::left_out(&items, (first, shown)) + lost;
        if hidden > 0 {
            out.push((Part::Hidden(hidden), RECT { left: x, top: mid - p(12), right: x + p(38), bottom: mid + p(12) }));
            x += p(40);
        }
        out.push((Part::NewTab, RECT { left: x + p(4), top: mid - p(14), right: x + p(32), bottom: mid + p(14) }));
        if search {
            out.push((Part::Search, RECT { left: captions - p(36), top: p(4), right: captions - p(4), bottom: bottom - p(4) }));
        }
    }

    /// The mouse is on this tab, or on a button of it.
    pub(super) fn over_tab(&self, i: usize) -> bool {
        matches!(self.hover, Some(Part::Tab(h) | Part::CloseTab(h) | Part::Mute(h)) if h == i)
    }

    /// Whether a tab that isn't pinned has its cross now: only the front one and the one under the mouse, as in Brave, and
    /// not where it would leave no room for the name.
    pub(super) fn has_cross(&self, i: usize, w: i32) -> bool {
        let (front, over) = (i == self.active, self.over_tab(i));
        !self.on(Setting::HideCross) && if self.on(Setting::Side) { front || over } else { front && w > self.px(if self.slim() { 54 } else { 44 }) || over && w > self.px(80) }
    }

    /// How many pages this one was opened from, one after the other, are still there.
    fn depth(&self, i: usize) -> i32 {
        let (mut i, mut n) = (i, 0);
        // not when it stands below tabs of another page
        let kin = |up: usize, i: usize| self.tabs[up + 1..i].iter().all(|t| self.tabs[up..i].iter().any(|o| o.id == t.opener));
        while let Some(up) = self.tabs[..i].iter().rposition(|t| t.id == self.tabs[i].opener).filter(|up| n < 4 && kin(*up, i)) {
            (i, n) = (up, n + 1);
        }
        n
    }

    fn side_parts(&self, all: &mut Vec<(Part, RECT)>, top: i32, bottom: i32) {
        let (x, mut out) = (self.strip_area().left, vec![]);
        self.side_rows(&mut out, top, bottom);
        all.extend(out.into_iter().map(|(part, r)| (part, RECT { left: r.left + x, right: r.right + x, ..r })));
    }

    fn side_rows(&self, out: &mut Vec<(Part, RECT)>, top: i32, bottom: i32) {
        let (p, w, narrow) = (|v| self.px(v), self.column(), self.narrow());
        let row = p(if self.on(Setting::Compact) { 30 } else { 36 });
        let mut y = top + p(4);
        if self.has_mates() && !narrow {
            out.push((Part::Space, RECT { left: p(8), top: y, right: w - p(8), bottom: y + p(28) }));
            y += p(32);
        }
        let search = !narrow && !self.on(Setting::HideSearch);
        out.push((Part::NewTab, RECT { left: p(8), top: y, right: if search { w - p(44) } else { w - p(8) }, bottom: y + p(32) }));
        if search {
            out.push((Part::Search, RECT { left: w - p(40), top: y, right: w - p(8), bottom: y + p(32) }));
        }
        y += p(38);
        let line = ((w - p(12)) / p(52)).max(1);
        let pins = self.tabs.iter().take_while(|t| t.pinned).count() as i32;
        for i in 0..pins {
            let (x, y) = (p(8) + i % line * p(52), y + i / line * p(40));
            out.push((Part::Tab(i as usize), RECT { left: x, top: y, right: (x + p(48)).min(w - p(4)), bottom: y + p(36) }));
        }
        y += (pins + line - 1) / line * p(40);
        let items = self.strip_items();
        let sizes = vec![row; items.len()];
        let (first, shown) = self.shown_items(&items, &sizes, bottom - p(4) - y, false);
        for part in items.iter().skip(first).take(shown) {
            let deep = if let (Part::Tab(i), true) = (*part, self.on(Setting::Tree) && !narrow) { self.depth(i) * p(12) } else { 0 };
            let r = RECT { left: p(8) + deep, top: y, right: w - p(8), bottom: y + row - p(2) };
            out.push((*part, r));
            if let (Part::Tab(i), false) = (*part, narrow) {
                let mid = (r.top + r.bottom) / 2;
                let small = |right: i32| RECT { left: right - p(20), top: mid - p(10), right, bottom: mid + p(10) };
                if self.has_cross(i, r.right - r.left) {
                    out.push((Part::CloseTab(i), small(r.right - p(6))));
                }
                if self.tabs[i].sound.shows() {
                    out.push((Part::Mute(i), small(r.right - p(28))));
                }
            }
            y += row;
        }
        let hidden = Self::left_out(&items, (first, shown));
        if hidden > 0 {
            out.push((Part::Hidden(hidden), RECT { left: p(8), top: y, right: w - p(8), bottom: y + row - p(2) }));
        }
    }

    pub fn has_sections(&self) -> bool {
        self.front().is_some_and(|t| t.kind == Kind::Settings)
    }

    /// Whether the menu of the Settings page has room for its names. Without it shows only icons, in as many
    /// columns as it takes to show them all.
    pub(super) fn names_sections(&self) -> bool {
        let area = self.content();
        area.right - area.left >= self.menu_wide() + self.px(500) && self.section_row() >= self.tx(28)
    }

    fn menu_wide(&self) -> i32 {
        self.tx(170) + self.px(56)
    }

    /// How high a line of that menu is, when each section has its own.
    fn section_row(&self) -> i32 {
        let area = self.content();
        self.tx(38).min((area.bottom - area.top - self.px(MENU_TOP + 8)) / SECTIONS.len() as i32)
    }

    fn section_parts(&self) -> Vec<(Part, RECT)> {
        let (area, p) = (self.content(), |v| self.px(v));
        if !self.has_sections() {
            return vec![];
        }
        if self.names_sections() {
            let (row, top) = (self.section_row(), area.top + p(MENU_TOP));
            return (0..SECTIONS.len()).map(|i| (Part::Section(i), RECT { left: area.left + p(12), right: area.left + self.menu_wide() - p(8), top: top + row * i as i32, bottom: top + row * (i as i32 + 1) - p(2) })).collect();
        }
        let lines = self.icon_lines();
        (0..SECTIONS.len()).map(|i| {
            let (x, y) = (area.left + p(8 + 38 * (i / lines) as i32), area.top + p(8 + 38 * (i % lines) as i32));
            (Part::Section(i), RECT { left: x, top: y, right: x + p(36), bottom: y + p(36) })
        }).collect()
    }

    fn icon_lines(&self) -> usize {
        let area = self.content();
        ((area.bottom - area.top - self.px(8)) / self.px(38)).clamp(1, SECTIONS.len() as i32) as usize
    }

    /// The room at the left of our own pages that is taken by a menu.
    pub(super) fn menu_width(&self) -> i32 {
        if !self.has_sections() {
            0
        } else if self.names_sections() {
            self.menu_wide()
        } else {
            self.px(8 + 38 * SECTIONS.len().div_ceil(self.icon_lines()) as i32)
        }
    }

    /// How far the search box is below the toolbar. On the Settings page it is above the title, because it looks through all sections.
    pub(super) fn find_top(&self) -> i32 {
        self.px(if self.has_sections() { 26 } else { 76 })
    }

    /// Every clickable part of the window and where it is. Painting and hit testing both use this.
    pub(super) fn parts(&self) -> Vec<(Part, RECT)> {
        let mut out = vec![];
        out.extend(self.dividers());
        out.extend(self.section_parts());
        let Some(tab) = self.front().filter(|_| self.bars()) else { return out };
        let (all, p, side, compact) = (self.client(), |v| self.px(v), self.on(Setting::Side), self.on(Setting::Compact));
        let (strip, w) = (self.strip_h(), all.right);
        let bar = strip + self.bar_h();
        let captions = w - p(46) * 3;
        for (i, part) in [Part::Min, Part::Max, Part::Close].into_iter().enumerate() {
            let x = captions + p(46) * i as i32;
            out.push((part, RECT { left: x, top: 0, right: x + p(46), bottom: p(32) }));
        }
        if self.bare {
            let button = |x: i32, w: i32| RECT { left: x, top: p(2), right: x + w, bottom: strip - p(2) };
            out.extend([(Part::Back, button(p(4), p(34))), (Part::Reload, button(p(40), p(34))), (Part::Menu, button(captions - p(36), p(34)))]);
            if tab.is_site() {
                out.push((Part::Site, button(p(76), p(if self.warns(tab) && !self.slim() { 112 } else { 28 }))));
            }
            return out;
        }
        if side { self.side_parts(&mut out, bar, all.bottom) } else { self.strip_parts(&mut out, captions) }
        let gap = p(if compact { 2 } else { 4 });
        let button = |x: i32, w: i32| RECT { left: x, top: strip + gap, right: x + w, bottom: bar - gap };
        // from the right; with the tabs at the side there has to be a bit of window left to drag it by
        let web = tab.kind == Kind::Web;
        let mut right = if side { captions - p(48) } else { w - p(6) };
        let mut buttons = vec![(Part::Menu, 34), (Part::Extensions, 34)];
        let pins = self.pins_on();
        if self.shows_downloads() {
            buttons.push((Part::Downloads, 34));
        }
        if web {
            buttons.extend([(Part::Sound, 34), (Part::Dark, 34), (Part::Shield, 52), (Part::Star, 34)]);
        } else if self.tabs.iter().any(|t| t.kind == Kind::Web) {
            buttons.push((Part::Sound, 34)); // for the sound of the other tabs
        }
        buttons.retain(|b| self.wants(b.0));
        let mut first: Vec<Part> = [Part::Back, Part::Forward, Part::Reload].into_iter().chain(self.on(Setting::HomeButton).then_some(Part::Home)).collect();
        let widths = SPARE.map(|s| buttons.iter().find(|b| b.0 == s).map_or(if first.contains(&s) { p(36) } else { 0 }, |b| p(b.1) + p(2)));
        let free = right - p(6 + 4 + 4) - p(36) * first.len() as i32 - buttons.iter().map(|b| p(b.1) + p(2)).sum::<i32>();
        let gone = &SPARE[..spared(widths, free, p(130))];
        first.retain(|f| !gone.contains(f));
        buttons.retain(|b| !gone.contains(&b.0));
        let mut left = p(6);
        for part in first {
            out.push((part, button(left, p(34))));
            left += p(36);
        }
        // the icons of extensions only take what the address can spare. The rest is in the list under the button
        let taken: i32 = buttons.iter().map(|b| p(b.1) + p(2)).sum();
        let fit = (right - taken - left - p(8 + 240)).max(0) / p(36);
        let place = buttons.iter().take_while(|b| matches!(b.0, Part::Menu | Part::Extensions)).count();
        let shown = pins.into_iter().take(fit as usize).rev().map(|i| (Part::Pinned(i), 34)).collect::<Vec<_>>();
        buttons.splice(place..place, shown);
        for (part, w) in buttons {
            right -= p(w);
            out.push((part, button(right, p(w))));
            right -= p(2);
        }
        let f = RECT { left: left + p(4), top: strip + p(5), right: (right - p(4)).max(left + p(60)), bottom: bar - p(5) };
        out.push((Part::Address, f));
        let long = f.right - f.left;
        if tab.is_site() {
            out.push((Part::Site, RECT { left: f.left + p(4), right: f.left + p(if self.warns(tab) && long > p(240) { 116 } else { 32 }), top: f.top + p(1), bottom: f.bottom - p(1) }));
        }
        let mut right = f.right - p(6);
        if tab.is_site() && long > p(180) && self.wants(Part::Copy) {
            out.push((Part::Copy, RECT { left: right - p(30), right, top: f.top + p(1), bottom: f.bottom - p(1) }));
            right -= p(32);
        }
        if web && long > p(180) && (tab.zoom - 1.).abs() > 0.004 {
            out.push((Part::Zoom, RECT { left: right - p(48), right, top: f.top + p(1), bottom: f.bottom - p(1) }));
            right -= p(52);
        }
        for (part, on) in [(Part::Translate, tab.offers.1 || tab.live.as_ref().is_some_and(|l| !l.auto)), (Part::Reader, tab.offers.0)] {
            if web && on && f.right - f.left > p(300) && self.wants(part) {
                out.push((part, RECT { left: right - p(30), right, top: f.top + p(1), bottom: f.bottom - p(1) }));
                right -= p(32);
            }
        }
        if self.bar_height() > 0 {
            let (mut x, h, w) = (self.room().left.max(0) + p(8), p(if compact { 24 } else { 28 }), self.room().right.min(w));
            let total: i32 = self.bar_widths.iter().map(|b| b.1 + p(4)).sum();
            let end = w - p(8) - if x + total > w - p(8) { p(34) } else { 0 };
            for (part, bw) in &self.bar_widths {
                if x + bw > end {
                    out.push((Part::MoreMarks, RECT { left: w - p(40), top: bar, right: w - p(8), bottom: bar + h }));
                    break;
                }
                out.push((*part, RECT { left: x, top: bar, right: x + bw, bottom: bar + h }));
                x += bw + p(4);
            }
        }
        out
    }

    /// Whether the address bar says "Not secure".
    pub(super) fn warns(&self, t: &Tab) -> bool {
        t.url.starts_with("http://") && !web::at_home(&t.url)
    }

    /// From the first download on, until the next start.
    pub(super) fn shows_downloads(&self) -> bool {
        self.downs.borrow().iter().any(Down::is_new)
    }

    pub(super) fn rect_of(&self, part: Part) -> Option<RECT> {
        self.parts().into_iter().find(|x| x.0 == part).map(|x| x.1)
    }

    pub(super) fn part_at(&self, p: POINT) -> Option<Part> {
        let top_strip = !self.on(Setting::Side);
        self.parts().into_iter().rev().find(|(part, r)| {
            // tabs are drawn a little lower, but react all the way up to the screen's edge
            let top = if top_strip && matches!(part, Part::Tab(_) | Part::NewTab | Part::Search | Part::Group(_) | Part::Hidden(_) | Part::Space) { 0 } else { r.top };
            unsafe { PtInRect(&RECT { top, ..*r }, p) }.as_bool()
        }).map(|x| x.0)
    }

    /// Lets Windows drag, snap and maximise the window by the tab strip.
    pub fn frame_hit(&self, p: POINT) -> u32 {
        match self.part_at(p) {
            Some(Part::Min) => HTMINBUTTON,
            Some(Part::Max) => HTMAXBUTTON,
            Some(Part::Close) => HTCLOSE,
            None if p.y < self.strip_h().max(if self.on(Setting::Side) { self.bar_h() } else { 0 }) && self.restore.is_none() => HTCAPTION,
            _ => HTCLIENT,
        }
    }

    pub fn on_divider(&self) -> bool {
        matches!(self.hover, Some(Part::Divider | Part::Divider2 | Part::DockEdge))
    }

    /// The one between two rows.
    pub fn on_divider2(&self) -> bool {
        self.hover == Some(Part::Divider2)
    }

    pub fn has_focus(&self) -> bool {
        self.focus.is_some()
    }

    /// Our own rows are on the screen, not a page.
    pub(super) fn shows_list(&self) -> bool {
        self.front().is_some_and(|t| t.kind != Kind::Web || !self.engine_fault.is_empty() && matches!(t.view, View::None))
    }

    pub(super) fn layout(&mut self) {
        if self.tabs.is_empty() {
            return;
        }
        self.active = self.active.min(self.tabs.len() - 1);
        let (area, minimised) = (self.content(), self.minimised());
        self.tabs[self.active].last_used = Instant::now();
        if minimised || self.tabs[self.active].kind != Kind::Home {
            self.drop_backdrop();
        }
        let mut panes: Vec<(u32, RECT)> = vec![];
        if !minimised {
            panes = self.panes();
        }
        let there = |t: &Tab| t.page().is_some_and(Page::is_there);
        let laid: Vec<_> = panes.iter().filter_map(|p| self.tabs.iter().find(|t| t.id == p.0 && t.kind == Kind::Web).map(|t| (p.0, p.1, there(t)))).collect();
        let before = std::mem::replace(&mut self.laid, laid);
        let uncovered = self.laid.iter().any(|x| !x.2 && !before.contains(x));
        if self.laid != before {
            // Below a page is what was drawn there last, such as the home page, and for one frame that comes up when the page
            // goes. Painting over it only then is too late.
            unsafe {
                let dc = GetDCEx(Some(self.hwnd), None, DCX_CACHE); // also where a page is
                self.laid.iter().for_each(|x| draw::fill(dc, x.1, self.theme.bar));
                ReleaseDC(Some(self.hwnd), dc);
            }
        }
        // what comes into view first, so that nothing shows through when the others go
        let (seen, rest): (Vec<_>, Vec<_>) = self.tabs.iter_mut().map(|t| (panes.iter().find(|p| p.0 == t.id).map(|p| p.1), t)).partition(|(pane, _)| pane.is_some());
        for (pane, t) in seen.into_iter().chain(rest) {
            if pane.is_some() {
                // the user is looking at this one now: from its sound alone to the real page
                (t.suspended, t.waiting) = (false, false); // being shown wakes it up
                if std::mem::take(&mut t.player) {
                    if let Some(p) = t.page() {
                        p.open(&t.url);
                    }
                }
            }
            if let Some(p) = t.page() {
                // pages can't start playing while hidden, so one that is there for its sound sits just outside the window
                let aside = t.player.then_some(RECT { left: -20, top: -20, right: -4, bottom: -11 });
                // at its full size, so that nothing moves when it is wanted
                let ahead = (t.ahead.is_some() || pane.is_some() && !p.is_there()).then_some(RECT { left: area.left - area.right - 8, right: -8, ..area });
                p.show(pane.filter(|_| p.is_there()).or(aside).or(ahead));
            }
        }
        if let Some(p) = self.scout.as_ref().and_then(ahead::Scout::page) {
            p.show(self.scout_rect());
        }
        if minimised {
            return;
        }
        let place = |h, r: RECT, show: bool| unsafe {
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | if show { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
            let _ = SetWindowPos(h, None, r.left, r.top, (r.right - r.left).max(0), (r.bottom - r.top).max(0), flags);
        };
        let parts = self.parts();
        let find = |part| parts.iter().find(|x| x.0 == part).map(|x| x.1);
        if let Some(f) = find(Part::Address) {
            let h = self.tx(20).min(f.bottom - f.top);
            let top = (f.top + f.bottom - h) / 2;
            let left = find(Part::Site).map_or(f.left + self.px(36), |s| s.right + self.px(4));
            let right = find(Part::Reader).or(find(Part::Translate)).or(find(Part::Zoom)).or(find(Part::Copy)).map_or(f.right - self.px(14), |z| z.left - self.px(4));
            place(self.edit, RECT { left, top, right, bottom: top + h }, true);
        } else {
            place(self.edit, RECT::default(), false);
        }
        let side = self.side();
        let finding = self.tabs[self.active].kind.hint().is_some();
        let (top, h) = (area.top + self.find_top(), self.tx(20).min(self.px(34)));
        place(self.find, RECT { left: side + self.px(38), top: top + (self.px(38) - h) / 2, right: self.right_edge() - self.px(14), bottom: top + (self.px(38) + h) / 2 }, finding);
        self.place_list();
        self.place_sound();
        self.place_unmark();
        self.place_panel();
        self.place_notice();
        self.set_clock();
        self.repaint();
        if uncovered {
            // at once, not when Windows finds the time
            self.aim_slide();
            unsafe {
                let dc = GetDC(Some(self.hwnd));
                self.paint(dc, self.client());
                ReleaseDC(Some(self.hwnd), dc);
            }
        }
    }

    pub(super) fn full_screen(&mut self, on: bool) {
        if on == self.restore.is_some() {
            return;
        }
        self.leave_part();
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_STYLE);
            let frame = WS_OVERLAPPEDWINDOW.0 as isize;
            if let Some(old) = self.restore.take() {
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, style | frame);
                if IsZoomed(self.hwnd).as_bool() {
                    // Windows takes a maximised window for one that is in its place already
                    let (mut mon, edge) = (MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }, crate::frame(self.hwnd));
                    let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut mon);
                    let r = mon.rcWork;
                    let _ = SetWindowPos(self.hwnd, None, r.left - edge, r.top - edge, r.right - r.left + 2 * edge, r.bottom - r.top + 2 * edge, SWP_NOZORDER | SWP_FRAMECHANGED);
                } else {
                    let _ = SetWindowPlacement(self.hwnd, &old);
                    let _ = SetWindowPos(self.hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
                }
            } else {
                let mut old = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let mut mon = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetWindowPlacement(self.hwnd, &mut old);
                let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut mon);
                self.restore = Some(old);
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, style & !frame);
                let r = mon.rcMonitor;
                // the page first, so that it never stands small in a large empty window
                if let Some(p) = self.live().filter(|p| self.beside().is_empty() && p.is_there()) {
                    p.show(Some(RECT { left: 0, top: 0, right: r.right - r.left, bottom: r.bottom - r.top }));
                }
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED);
            }
        }
        self.shine();
        (self.page_full, self.peeking) = (false, false);
        let watch = self.restore.is_some() && self.on(Setting::FullBar) && !self.bare;
        unsafe {
            if watch { SetTimer(Some(self.hwnd), TIMER_PEEK, 200, None); } else { let _ = KillTimer(Some(self.hwnd), TIMER_PEEK); }
        }
        self.layout();
        // the bars at once, not when Windows finds the time
        let _ = unsafe { UpdateWindow(self.hwnd) };
    }

    // ---- address bar ----

    /// The address to show; `full` while it is being edited.
    pub(super) fn address(&self, full: bool) -> String {
        let url = self.front().map_or("", Tab::shown);
        if let Some(words) = self.words_of(url) {
            return words;
        }
        let short = pages::short(url);
        // only what can be typed back to get the same page
        if full || self.on(Setting::FullAddress) || !url.starts_with("https://") || resolve(short, "").is_none_or(|u| u.trim_end_matches('/') != url.trim_end_matches('/')) {
            return url.into();
        }
        short.into()
    }

    pub(super) fn show_address(&self) {
        let _ = unsafe { SetWindowTextW(self.edit, &HSTRING::from(self.address(GetFocus() == self.edit))) };
    }

    /// Put something in the address bar as if it was typed.
    pub(super) fn type_address(&mut self, text: &str) {
        self.act(Action::FocusAddress);
        unsafe {
            let _ = SetWindowTextW(self.edit, &HSTRING::from(text));
            let end = text.encode_utf16().count();
            SendMessageW(self.edit, EM_SETSEL, Some(WPARAM(end)), Some(LPARAM(end as isize)));
        }
        self.suggest();
    }

    pub(super) fn typed_address(&self) -> Option<String> {
        let text = window_text(self.edit);
        let text = text.trim();
        if text.starts_with('>') {
            return None;
        }
        match self.short_search(text) {
            Some((_, engine, words)) => Some(store::search(words, engine)),
            None => resolve(text, self.store.engine().1),
        }
    }

    /// After a typed character: fill in the rest of a known address, selected so typing on replaces it.
    pub fn autocomplete(&self) {
        let typed = window_text(self.edit);
        let n = typed.encode_utf16().count();
        if !self.on(Setting::Suggest) {
            return;
        }
        unsafe {
            let sel = SendMessageW(self.edit, EM_GETSEL, None, None).0 as usize;
            if sel & 0xffff != n || sel >> 16 != n {
                return; // not typing at the end
            }
            if let Some(full) = self.store.complete(&typed) {
                let _ = SetWindowTextW(self.edit, &HSTRING::from(full.as_str()));
                SendMessageW(self.edit, EM_SETSEL, Some(WPARAM(full.encode_utf16().count())), Some(LPARAM(n as isize)));
            }
        }
    }

    pub(super) fn window_title(&self) {
        let name = self.front().map_or("", Tab::label);
        let private = if self.store.private { " (private)".into() } else if !self.profile().is_empty() { format!(" ({})", self.profile()) } else { String::new() };
        let text = if self.bare { format!("{name}{private}") } else if self.name.is_empty() { format!("{name} - Aqualite{private}") } else { format!("{} - {name} - Aqualite{private}", self.name) };
        let _ = unsafe { SetWindowTextW(self.hwnd, &HSTRING::from(text)) };
        if self.bare {
            self.show_unread(name);
        }
    }

    pub(super) fn focus_page(&self) {
        if let (true, View::Live(p)) = (self.panel_shown, &self.panel) {
            return p.focus();
        }
        // the pop-up that is about to come takes it: a page that gets it now would close that again
        if self.shown_extension().is_some() || self.keep_sound_focus() {
            return;
        }
        let Some(t) = self.front() else { return };
        let to = match (t.page(), t.kind) {
            (Some(p), Kind::Web) => return p.focus(),
            _ if t.kind.hint().is_some() => self.find,
            _ if !self.rows.is_empty() && self.shows_list() => self.list,
            (_, Kind::Web) => self.hwnd, // its page takes it once that is there, unless the address bar has it by then
            _ => self.edit,
        };
        // a window that is behind another one must not take the keyboard from it
        if unsafe { GetActiveWindow() } == self.hwnd || unsafe { GetForegroundWindow() } == self.hwnd || !unsafe { IsWindowVisible(self.hwnd) }.as_bool() {
            let _ = unsafe { SetFocus(Some(to)) };
        }
    }

    // ---- mouse ----

    /// What is at this point, once the mouse is there: the cross of a tab comes with the mouse.
    fn aimed(&mut self, at: Option<POINT>) -> Option<Part> {
        let part = at.and_then(|p| self.part_at(p));
        if !matches!(part, Some(Part::Tab(_))) {
            return part;
        }
        let was = std::mem::replace(&mut self.hover, part);
        let part = at.and_then(|p| self.part_at(p));
        self.hover = was;
        part
    }

    /// Tabs came or went under the mouse.
    pub(super) fn aim_again(&mut self) {
        self.hover = self.aimed(self.over);
        self.repaint();
    }

    pub(super) fn mouse_over(&mut self, at: Option<POINT>, dragging: bool) {
        self.over = at;
        let dragging = dragging && self.cross.is_none(); // the button is down on a cross, which goes nowhere
        let strip = self.strip_area();
        let outside = |p: POINT| !unsafe { PtInRect(&strip, p) }.as_bool();
        let open = self.setting(Setting::SideSmall) == 2 && self.on(Setting::Side) && !at.is_none_or(outside) && self.client().right >= self.px(720);
        if open != self.side_open && !dragging {
            self.side_open = open;
            self.layout();
        }
        if at.is_none_or(outside) && self.tab_width.get().is_some() {
            let from = self.before_slide(&[]);
            self.tab_width.set(None);
            self.start_slide(from);
            self.repaint();
        }
        if let (true, Some(line @ (Part::Divider | Part::Divider2 | Part::DockEdge)), Some(p)) = (dragging, self.hover, at) {
            return self.drag_divider(line, p);
        }
        if at.is_some_and(|p| dragging && (self.pull_icon(p) || self.pull_mark(p) || self.drag_to(p))) {
            return;
        }
        let part = self.aimed(at);
        if let (true, Some(Part::Bookmark(to)), Some(Part::Bookmark(from))) = (dragging, part, self.hover) {
            if from != to {
                self.store.change_bookmarks(|list| if from.max(to) < list.len() {
                    let b = list.remove(from);
                    list.insert(to, b);
                });
                self.hover = part;
                self.marks_changed();
            }
            return;
        }
        if part == self.hover {
            return;
        }
        self.hover = part;
        self.aim_at(if let Some(Part::Bookmark(i)) = part { self.store.bookmarks.get(i).map(|b| b.url.clone()) } else { None });
        self.repaint();
        self.show_tip(&part.map_or(String::new(), |p| self.tip_for(p)));
        // its memory, once the engine has told
        if let (Some(Part::Tab(i)), Some(env)) = (part, web::engine()) && self.tabs.get(i).is_some_and(|t| t.page().is_some()) && !dragging {
            let _ = web::processes(&env);
        }
    }

    /// What the tab under the mouse uses has become known, or the menu of Settings lost or got its names.
    pub(super) fn tip_again(&self) {
        if let Some(p @ (Part::Tab(_) | Part::Section(_))) = self.hover {
            self.show_tip(&self.tip_for(p));
        }
    }

    /// What a part of the window does, or shows.
    pub(super) fn tip_for(&self, part: Part) -> String {
        let cut = |s: &str, n| s.chars().take(n).collect::<String>();
        let Some(tab) = self.front() else { return String::new() };
        match part {
            Part::Tab(i) => {
                let Some(t) = self.tabs.get(i) else { return String::new() };
                let mut out = cut(t.label(), 200);
                if t.is_site() && t.label() != t.url {
                    out += &format!("\r\n{}", cut(pages::short(&t.url), 100));
                }
                if !t.name.is_empty() && !t.title.is_empty() {
                    out += &format!("\r\n{}", cut(&t.title, 200));
                }
                let state = if t.asleep() { "Asleep. Loads when you open it" } else if t.sound.playing { "Playing sound" } else { "" };
                for more in [state.to_string(), self.jar_tip(t.jar).unwrap_or_default()].iter().filter(|m| !m.is_empty()) {
                    out += &format!("\r\n{more}");
                }
                let mb = self.processes.iter().find(|p| t.page().is_some() && p.2.iter().any(|u| pages::short(u) == pages::short(&t.url)));
                mb.map_or(out.clone(), |p| format!("{out}\r\n{} MB of memory", p.1))
            }
            Part::CloseTab(_) => hint(Action::CloseTab),
            Part::Mute(_) if !self.on(Setting::ClickMute) => String::new(),
            Part::Mute(i) => self.mute_text(i).into(),
            Part::Group(id) => self.groups.iter().find(|g| g.id == id).map_or(String::new(), |g| {
                let names: Vec<String> = self.tabs.iter().filter(|t| t.group == id).take(12).map(|t| cut(t.label(), 60)).collect();
                format!("{}\r\n{}", if g.folded { "Show these tabs:" } else { "Hide these tabs:" }, names.join("\r\n"))
            }),
            Part::Space => "Workspaces".into(),
            Part::Section(_) if self.names_sections() => String::new(),
            Part::Section(i) => SECTIONS[i].into(),
            Part::Hidden(n) => format!("{n} more. Click to search them"),
            Part::NewTab => hint(Action::NewTab),
            Part::Search => hint(Action::History),
            Part::Bookmark(i) => self.store.bookmarks.get(i).map_or(String::new(), |b| cut(&format!("{}\r\n{}", b.title, pages::short(&b.url)), 300)),
            Part::Folder(i) => self.store.folders().get(i).map_or(String::new(), |f| f.to_string()),
            Part::MoreMarks => "More bookmarks".into(),
            Part::Back | Part::Forward | Part::Home => hint(match part { Part::Back => Action::Back, Part::Forward => Action::Forward, _ => Action::Home }),
            Part::Reload if tab.busy() => "Stop loading".into(),
            Part::Reload => hint(Action::Reload),
            Part::Site if self.warns(tab) => "Not secure: others on the network can read this page".into(),
            Part::Site => "Settings for this site".into(),
            Part::Copy => "Copy address".into(),
            Part::Reader => "Reader view (F9)".into(),
            Part::Translate if tab.live.as_ref().is_some_and(|l| l.wanted()) => "Show the original page. Right-click for languages".into(),
            Part::Translate => "Translate this page. Right-click for languages".into(),
            Part::Zoom => "Back to normal size (Ctrl+0)".into(),
            Part::Star if self.store.is_bookmarked(&tab.url) => "Remove bookmark (Ctrl+D)".into(),
            Part::Star => hint(Action::Star),
            Part::Dark if self.is_dark(&tab.url) => "Dark mode: on for this site. Middle-click to leave it out".into(),
            Part::Dark if tab.is_site() && self.darkens() => "Dark mode: off for this site. Middle-click to switch it on".into(),
            Part::Dark => "Lighting and dark mode".into(),
            Part::Shield => match shield::with(|s| s.state(&tab.url)) {
                shield::State::On => format!("Blocked on this page: {}. Middle-click to allow ads here", shield::with(|s| s.blocked(tab.id))),
                shield::State::Loading => "The blocking lists are still being made".into(),
                shield::State::OffHere => "Ads are allowed on this site. Middle-click to block them".into(),
                shield::State::OffEverywhere => "Blocking is off in Settings".into(),
            },
            Part::Downloads => self.downloads_tip(),
            Part::Sound => self.sound_tip(),
            Part::Extensions if self.store_id().is_some() => "Extensions. The one on this page can be added".into(),
            Part::Extensions => "Extensions".into(),
            Part::Pinned(i) => self.pinned(i).map_or(String::new(), |e| cut(&e.name, 200)),
            Part::Menu => hint(Action::Menu),
            Part::Address | Part::Divider | Part::Divider2 | Part::DockEdge | Part::Min | Part::Max | Part::Close => String::new(),
        }
    }

    fn show_tip(&self, text: &str) {
        let mut wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let info = TTTOOLINFOW { cbSize: size_of::<TTTOOLINFOW>() as u32, uFlags: TTF_SUBCLASS, hwnd: self.hwnd, uId: 1, rect: self.client(), lpszText: PWSTR(wide.as_mut_ptr()), ..Default::default() };
        unsafe {
            let l = Some(LPARAM(&info as *const _ as isize));
            SendMessageW(self.tip, TTM_DELTOOLW, None, l);
            if !text.is_empty() {
                SendMessageW(self.tip, TTM_SETMAXTIPWIDTH, None, Some(LPARAM(self.px(420) as isize))); // more than one line
                SendMessageW(self.tip, TTM_ADDTOOLW, None, l);
            }
        }
    }

    /// `keys`: 8 when Ctrl is down, 4 for Shift, as Windows counts them.
    pub(super) fn click(&mut self, p: POINT, keys: u32, twice: bool) {
        let (was_open, asked) = (self.close_sound(), self.close_unmark());
        let part = self.part_at(p);
        if part != Some(Part::Address) {
            self.hide_drops();
        }
        self.leave_part();
        let Some(part) = part else { return };
        let popup = self.shown_extension();
        (self.hover, self.over) = (Some(part), Some(p));
        self.handle(Ev::ClosePanel);
        match part {
            Part::Sound if was_open => {}
            Part::Star if asked => {}
            // a second click closes it, also when it hasn't come yet
            Part::Pinned(i) if popup.is_some() && self.pinned(i).map(|e| &e.id) == popup.as_ref() => self.jobs.retain(|j| !matches!(j.1, Job::Show(..))),
            // closes when the button is let go
            Part::CloseTab(i) => {
                self.cross = Some(self.tabs[i].id);
                self.repaint();
            }
            Part::Tab(i) if twice && self.on(Setting::DoubleClose) => self.close_tab(i),
            Part::Tab(i) if keys & 8 != 0 => self.pick(i, false),
            Part::Tab(i) if keys & 4 != 0 => self.pick(i, true),
            Part::Tab(i) => {
                if !self.picked.contains(&self.tabs[i].id) {
                    self.picked.clear();
                }
                self.select(i);
                (self.hover, self.focus) = (Some(part), None);
                self.grab(part, p);
            }
            Part::Group(_) => self.grab(part, p), // folds when the button is let go
            Part::Site => self.drop_state.icon = Some(p), // the same with its menu
            Part::Bookmark(_) | Part::Folder(_) => self.hold_mark(part, p),
            part => self.press(part),
        }
    }

    /// Ctrl and a click add a tab to the chosen ones, Shift all up to there.
    fn pick(&mut self, i: usize, up_to: bool) {
        let (id, front) = (self.tabs[i].id, self.tabs[self.active].id);
        if up_to {
            let (a, b) = (i.min(self.active), i.max(self.active));
            self.picked = self.tabs[a..=b].iter().map(|t| t.id).collect();
        } else if let Some(at) = self.picked.iter().position(|p| *p == id).filter(|_| id != front) {
            self.picked.remove(at);
        } else {
            for id in [front, id] {
                if !self.picked.contains(&id) {
                    self.picked.push(id);
                }
            }
        }
        if self.picked.len() < 2 {
            self.picked.clear();
        }
        self.repaint();
    }

    /// What a click or Enter on a part does.
    pub(super) fn press(&mut self, part: Part) {
        let Some(tab) = self.front() else { return };
        let loading = tab.busy();
        match part {
            Part::Tab(i) => self.select(i),
            Part::Mute(i) if !self.on(Setting::ClickMute) => self.select(i),
            Part::Mute(i) => self.change_sound(self.tabs[i].id, Volume::toggle),
            Part::CloseTab(i) => self.close_tab(i),
            Part::Group(id) => self.act(Action::OnGroup(id, GroupDo::Fold)),
            Part::Hidden(_) | Part::Search => self.act(Action::History),
            Part::NewTab => self.act(Action::NewTab),
            Part::Bookmark(i) => {
                if let Some(url) = self.store.bookmarks.get(i).map(|b| b.url.clone()) {
                    let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
                    self.open_at(url, if ctrl { How::Back } else { How::Here });
                }
            }
            Part::Folder(_) | Part::MoreMarks => self.marks_menu(part),
            Part::Back => self.act(Action::Back),
            Part::Forward => self.act(Action::Forward),
            Part::Reload => self.act(if loading { Action::Stop } else { Action::Reload }),
            Part::Home => self.act(Action::Home),
            Part::Address => self.act(Action::OpenAddress),
            Part::Site => self.act(Action::SiteMenu),
            Part::Zoom => self.act(Action::ZoomReset),
            Part::Reader => self.act(Action::Reader),
            Part::Copy => {
                let url = tab.url.clone();
                self.handle(Ev::Copy(url, "Address copied"));
            }
            Part::Translate => self.act(Action::Translate),
            Part::Star => self.act(Action::Star),
            Part::Shield => self.act(Action::ShieldMenu),
            Part::Dark => self.act(Action::DarkMenu),
            Part::Downloads => self.act(Action::Downloads),
            Part::Sound => self.open_sound(),
            Part::Extensions => self.act(Action::Extensions),
            Part::Pinned(i) => if let Some(id) = self.pinned(i).map(|e| e.id.clone()) { self.open_extension(id) },
            Part::Menu => self.act(Action::Menu),
            Part::Space => self.act(Action::Spaces),
            Part::Section(i) => self.go_section(i),
            Part::Divider | Part::Divider2 | Part::DockEdge | Part::Min | Part::Max | Part::Close => {} // the last three are handled as window frame buttons
        }
    }

    pub(super) fn window_wheel(&mut self, delta: i32, at: POINT) {
        let mut p = at;
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        if self.part_at(p) == Some(Part::Sound) {
            return self.sound_event(Input::Wheel(delta, Some(at)));
        }
        if !unsafe { PtInRect(&self.strip_area(), p) }.as_bool() {
            return;
        }
        // touchpads send small bits of a notch
        self.turned += delta;
        let notches = self.turned / 120;
        self.turned -= notches * 120;
        if notches == 0 {
            return;
        }
        if self.on(Setting::WheelTabs) {
            let to = (self.active as i32 - notches).clamp(0, self.tabs.len() as i32 - 1);
            return self.select(to as usize);
        }
        self.follow.set(false);
        self.first_tab.set((self.first_tab.get() as i32 - notches).max(0) as usize);
        self.repaint();
    }

    // ---- keyboard ----

    pub(super) fn leave_part(&mut self) {
        if self.focus.take().is_some() {
            self.repaint();
        }
    }

    /// The next part of the window that takes the keyboard: F6.
    pub(super) fn next_area(&mut self, back: bool) {
        let focus = unsafe { GetFocus() };
        let now = match self.focus {
            Some(p) => area_of(p),
            None if focus == self.edit => Area::Address,
            None if focus == self.notice => Area::Notice,
            None => Area::Page,
        };
        let start = AREAS.iter().position(|a| *a == now).unwrap_or(0);
        self.hide_drops();
        // from one page to the next, when there are several side by side
        let beside = self.beside().to_vec();
        let at = beside.iter().position(|id| self.is_active(*id)).unwrap_or(0);
        let next = if back { at.checked_sub(1) } else { Some(at + 1) };
        if let Some(i) = next.and_then(|n| beside.get(n)).and_then(|id| self.place(*id)).filter(|_| now == Area::Page) {
            self.active = i;
            self.show_address();
            self.repaint();
            return self.focus_page();
        }
        for n in 1..=AREAS.len() {
            let i = if back { start + AREAS.len() - n } else { start + n } % AREAS.len();
            let to = match AREAS[i] {
                Area::Address if self.bars() => {
                    self.focus = None;
                    self.act(Action::FocusAddress);
                    return self.repaint();
                }
                Area::Toolbar => Some(Part::Back),
                Area::Tabs => Some(Part::Tab(self.active)),
                Area::Bar => self.bar_widths.first().map(|b| b.0),
                Area::Menu => Some(Part::Section(self.front().map_or(0, |t| t.section))),
                Area::Notice if !self.news.is_empty() && self.news_button.is_some() => {
                    self.leave_part();
                    let _ = unsafe { SetFocus(Some(self.notice)) };
                    return;
                }
                Area::Page => {
                    if let Some(i) = if back { beside.last() } else { beside.first() }.and_then(|id| self.place(*id)) {
                        self.active = i;
                        self.show_address();
                    }
                    self.leave_part();
                    let _ = unsafe { SetFocus(Some(self.hwnd)) };
                    return self.focus_page();
                }
                _ => None,
            };
            if let Some(p) = to.filter(|p| self.rect_of(*p).is_some()) {
                self.focus = Some(self.lasting(p));
                let _ = unsafe { SetFocus(Some(self.hwnd)) };
                self.tell_focus();
                return self.repaint();
            }
        }
    }

    pub(super) fn part_key(&mut self, key: PartKey) {
        let Some(now) = self.focused() else { return };
        let mut row: Vec<(Part, RECT)> = self.parts().into_iter().filter(|x| area_of(x.0) == area_of(now) && !matches!(x.0, Part::Address | Part::Divider | Part::Divider2 | Part::DockEdge | Part::Min | Part::Max | Part::Close)).collect();
        row.sort_by_key(|x| (x.1.left, x.1.top));
        if self.on(Setting::Side) && area_of(now) == Area::Tabs {
            row.sort_by_key(|x| (x.1.top, x.1.left));
        }
        let at = row.iter().position(|x| x.0 == now).unwrap_or(0);
        let to = match key {
            PartKey::Left => at.saturating_sub(1),
            PartKey::Right => at + 1,
            PartKey::Menu if area_of(now) == Area::Menu => at + 1, // the Down key, and there is no menu to open
            PartKey::First => 0,
            PartKey::Last => row.len(),
            PartKey::Press => return self.press(now),
            PartKey::Menu => return self.part_menu(now),
            PartKey::Delete => {
                if let Part::Tab(i) | Part::CloseTab(i) | Part::Mute(i) = now {
                    self.close_tab(i);
                }
                return;
            }
            PartKey::Leave => {
                self.leave_part();
                return self.focus_page();
            }
        };
        self.focus = row.get(to.min(row.len().saturating_sub(1))).map(|x| self.lasting(x.0));
        self.tell_focus();
        self.repaint();
    }
}

pub(super) fn bar_name(b: &Entry) -> &str {
    if b.title.is_empty() { host(&b.url) } else { &b.title }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_active_tab_is_in_the_strip() {
        let w = |n| vec![10; n];
        assert_eq!(window_of(&w(5), Some(3), 0, 80), (0, 5)); // all fit
        assert_eq!(window_of(&w(20), Some(12), 0, 80), (5, 8));
        assert_eq!(window_of(&w(20), Some(7), 5, 80), (5, 8)); // in view already, so nothing moves
        assert_eq!(window_of(&w(20), Some(2), 5, 80), (2, 8));
        assert_eq!(window_of(&w(10), Some(9), 12, 80), (2, 8)); // the last ones were closed
        assert_eq!(window_of(&w(5), Some(4), 0, 5), (4, 0));
        assert_eq!(window_of(&w(20), None, 99, 80), (12, 8)); // scrolled to the end
        assert_eq!(window_of(&[30, 10, 10, 30], Some(3), 0, 50), (1, 3));
        assert_eq!(window_of(&[], None, 0, 50), (0, 0));
    }

    #[test]
    fn a_narrow_toolbar_keeps_its_address() {
        let widths = [36, 36, 0, 36, 36, 0, 54, 36]; // no downloads and no home button
        assert_eq!(spared(widths, 130, 130), 0);
        assert_eq!(spared(widths, 129, 130), 1);
        assert_eq!(spared(widths, 60, 130), 2);
        assert_eq!(spared(widths, 40, 130), 4);
        assert_eq!(spared(widths, -500, 130), 8);
    }
}
