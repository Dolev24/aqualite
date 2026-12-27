//! "Theme and colours" on the Settings page: what can be chosen is shown as it looks, not as a list of names.
//! Each picture is a row of the list box, so the keyboard and screen readers work as everywhere.
use super::{draw::{fill, fill_round, ring, with_corners}, pages::{matches, Act, Badge, Gone, Row}, *};
use crate::settings::{Group, Settings, CORNERS, OPACITIES};

/// The themes the user saved: a name, and what `write_look` makes of it.
const FILE: &str = "themes.txt";
/// The settings that belong to a theme, next to the four colours.
const PARTS: [Setting; 4] = [Setting::Theme, Setting::Accent, Setting::Opacity, Setting::Corners];

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Art {
    /// A small window in the colours of this choice; without one, in the user's own.
    Theme(Option<usize>),
    /// The same for one that was saved, which is in `Row::right`.
    Saved,
    Save,
    /// A dot in the colour of this choice.
    Accent(usize),
    /// And how many boxes share its line.
    Colour(Colour, i32),
    /// Back to the theme's own colours.
    Reset,
    Corners(usize),
    /// The arrow, and the hand over links.
    Cursor(usize),
    /// The arrow as large, or as solid, as this choice makes it.
    CursorSize(usize),
    CursorFade(usize),
    Opacity,
    /// The other cursors.
    MoreCursors,
    /// A small button above a list, three on a line.
    Tool,
}

impl Art {
    /// How many stand next to each other in a list `w` wide, how high they are, and the room under them, before the screen's scaling.
    pub fn size(self, w: i32) -> (i32, i32, i32) {
        match self {
            Art::Theme(_) | Art::Saved => (((w + 12) / 100).clamp(2, 7), 96, 12),
            Art::Accent(_) => (((w + 12) / 68).clamp(4, 11), 62, 0),
            Art::Colour(_, n) => (if w < 620 { 2 } else { n }, 52, 12),
            Art::Reset => Art::Colour(Colour::Back, 4).size(w),
            Art::Opacity | Art::Save | Art::MoreCursors => (1, 52, 12),
            Art::Tool => (if w < 460 { 1 } else { 3 }, 36, 8),
            Art::CursorSize(_) | Art::CursorFade(_) => (if w < 620 { 2 } else { 4 }, 60, 12),
            Art::Corners(_) | Art::Cursor(_) => (if w < 460 { 1 } else { 3 }, 52, 12),
        }
    }
}

/// All that makes a look, as "theme=3 accent=10 owncolour=#1d2b53". The same look is always the same text.
fn write_look(settings: &Settings, own: impl Fn(Colour) -> Option<u32>) -> String {
    let mut out: Vec<String> = PARTS.iter().map(|s| format!("{}={}", s.info().key, settings.get(*s))).collect();
    let used = |c: &Colour| *c != Colour::Accent || settings.get(Setting::Accent) == OWN_ACCENT;
    out.extend(Colour::ALL.into_iter().filter(used).filter_map(|c| Some(format!("{}=#{:06x}", c.key(), own(c)?))));
    out.join(" ")
}

/// What isn't there, or makes no sense, is as Aqualite comes.
fn read_look(text: &str) -> (Settings, [Option<u32>; 4]) {
    let (mut settings, mut own) = (Settings::default(), [None; 4]);
    for (key, value) in text.split(' ').filter_map(|p| p.split_once('=')) {
        match Colour::ALL.iter().find(|c| c.key() == key) {
            Some(c) => own[*c as usize] = read_colour(value),
            None if PARTS.iter().any(|s| s.info().key == key) => settings.read(key, value),
            None => {}
        }
    }
    (settings, own)
}

/// Whether these are one name.
fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The step that is nearest to `x` on a slider from `from` to `to`, from the least to all of it.
fn nearest(x: i32, from: i32, to: i32) -> usize {
    let (least, most) = (OPACITIES[OPACITIES.len() - 1] as f32, OPACITIES[0] as f32);
    let percent = least + (most - least) * ((x - from) as f32 / (to - from).max(1) as f32).clamp(0., 1.);
    (0..OPACITIES.len()).min_by_key(|i| ((OPACITIES[*i] as f32 - percent).abs() * 100.) as i32).unwrap_or(0)
}

/// Whether this setting is one that is looked for.
fn fits(w: &[String], s: Setting) -> bool {
    matches(w, &format!("{} {}", s.info().name, s.info().group.place()), &format!("{} {}", s.info().note, s.info().also))
}

fn picture(art: Art, title: &str, kind: &str, on: Option<bool>, act: Act) -> Row {
    Row { art: Some(art), tile: true, on, ..Row::new(title, kind, act) }
}

impl App {
    /// The rows that fit what is looked for.
    pub(super) fn look_rows(&self, w: &[String]) -> Vec<Row> {
        let (fits, row, place) = (|s| fits(w, s), picture, Group::Theme.place());
        let (mut out, saved, now) = (vec![], self.store.read(FILE), self.look_text());
        let own = self.has_colours();
        // a saved one says it, and not also the theme it was made from
        let plain = !saved.iter().any(|e| e.title == now);
        if fits(Setting::Theme) {
            out.push(Row::head(Group::Theme.heading()));
            let now = self.setting(Setting::Theme);
            out.extend(Setting::Theme.choices().into_iter().map(|(v, name)| row(Art::Theme(Some(v)), if v == AS_WINDOWS { "Like Windows" } else { &name }, "Theme", Some(plain && !own && v == now), Act::Set(Setting::Theme, v))));
            out.push(row(Art::Theme(None), "Your own", "Theme", Some(plain && own), Act::Do(Action::SetColour(Colour::Back))));
        }
        let mine: Vec<_> = saved.into_iter().filter(|e| fits(Setting::Theme) || matches(w, &e.url, "your saved theme")).map(|e| {
            let on = Some(e.title == now);
            Row { right: e.title.clone(), gone: Some(Gone::Look(e.url.clone())), ..row(Art::Saved, &e.url, "Your theme", on, Act::Look(e.title)) }
        }).collect();
        if out.is_empty() && !mine.is_empty() {
            out.push(Row::head("Your themes"));
        }
        out.extend(mine);
        if fits(Setting::Accent) {
            out.push(Row::head("Accent colour"));
            let now = self.setting(Setting::Accent);
            out.extend(Setting::Accent.choices().into_iter().map(|(v, name)| {
                let name = match v { 0 => "Default", _ if v == HUES.len() + 1 => "Windows", OWN_ACCENT => "Your own", _ => &name };
                row(Art::Accent(v), name, "Accent colour", Some(v == now), Act::Set(Setting::Accent, v))
            }));
        }
        let mut more = vec![];
        for (c, name, also) in [(Colour::Back, "Background", "toolbar menus pages dark light"), (Colour::Tabs, "Behind the tabs", "tab strip title bar frame"), (Colour::Text, "Text", "letters font")] {
            if matches(w, &format!("{} {place}", c.name()), &format!("{also} own change")) {
                let text = self.store.text(c.key());
                more.push(row(Art::Colour(c, 3 + own as i32), name, if text.is_empty() { "From the theme" } else { text }, None, Act::Do(Action::SetColour(c))));
            }
        }
        if own && matches(w, &format!("Reset colours {place}"), "takes your own colours away defaults undo theme") {
            more.push(row(Art::Reset, "Reset colours", "Back to the theme", None, Act::Do(Action::OwnLook)));
        }
        if fits(Setting::Opacity) {
            let i = Setting::Opacity.info();
            more.push(Row { art: Some(Art::Opacity), right: self.store.settings.name(Setting::Opacity), ..Row::new(i.name, i.note, Act::Do(Action::Choose(Setting::Opacity))) });
        }
        if fits(Setting::Corners) {
            let now = self.setting(Setting::Corners);
            more.extend(["Round corners", "Slightly round", "Square corners"].into_iter().enumerate().map(|(v, name)| row(Art::Corners(v), name, "Corners", Some(v == now), Act::Set(Setting::Corners, v))));
        }
        if matches(w, &format!("Save this look {place}"), "your own name keep") {
            more.push(row(Art::Save, "Save this look", "As a theme with a name: its colours, opacity and corners", None, Act::Do(Action::SaveLook)));
        }
        if !more.is_empty() {
            out.push(Row::head(if out.is_empty() { Group::Theme.heading() } else { "Make it your own" }));
            out.extend(more);
        }
        out
    }

    pub(super) fn cursor_rows(&self, w: &[String]) -> Vec<Row> {
        let (mut out, fits, row) = (vec![], |s| fits(w, s), picture);
        if fits(Setting::Cursor) {
            out.push(Row::head(Group::Cursor.heading()));
            let now = self.setting(Setting::Cursor);
            let (first, open) = (crate::cursor::HEADS[0].0, self.more_cursors);
            for (v, name) in Setting::Cursor.choices() {
                if v == first && w.is_empty() {
                    let chosen = if now >= first { format!("Now: {}", Setting::Cursor.choices()[now].1) } else { "Apple style, premium, fun, neon and modern".into() };
                    let title = if open { "Fewer cursors" } else { "More cursors" };
                    out.push(Row { right: if open { "open".into() } else { String::new() }, ..row(Art::MoreCursors, title, &chosen, None, Act::MoreCursors) });
                    if !open {
                        break;
                    }
                }
                out.extend(crate::cursor::HEADS.iter().find(|h| h.0 == v).map(|h| Row::head(h.1)));
                out.push(row(Art::Cursor(v), &name, "Mouse cursor", Some(v == now), Act::Set(Setting::Cursor, v)));
            }
        }
        for (s, art) in [(Setting::CursorSize, Art::CursorSize as fn(usize) -> Art), (Setting::CursorFade, Art::CursorFade)] {
            if fits(s) {
                out.push(Row::head(s.info().name));
                let now = (self.setting(Setting::Cursor) > 0).then(|| self.setting(s));
                out.extend(s.choices().into_iter().map(|(v, name)| row(art(v), &name, s.info().name, Some(Some(v) == now), Act::Set(s, v))));
            }
        }
        out
    }

    fn look_text(&self) -> String {
        write_look(&self.store.settings, |c| read_colour(self.store.text(c.key())))
    }

    /// Put on a theme that was saved.
    pub(super) fn wear(&mut self, text: &str) {
        let now = self.look_text();
        if now == text {
            return;
        }
        let lost = self.has_colours() && !self.store.read(FILE).iter().any(|e| e.title == now);
        let ((mut settings, mut texts), (new, own)) = (self.store.copy_settings(), read_look(text));
        PARTS.iter().for_each(|s| settings.set(*s, new.get(*s)));
        for c in Colour::ALL {
            // an accent that this one doesn't use stays for later
            if c != Colour::Accent || own[c as usize].is_some() {
                texts.insert(c.key().into(), own[c as usize].map_or(String::new(), |v| format!("#{v:06x}")));
            }
        }
        let old = self.store.swap_settings(Some((settings, texts)));
        self.load_theme();
        self.apply_settings();
        self.refill();
        if lost {
            self.undo = Some(Undo::Settings(old, None));
            self.say_with("Your unsaved colours made way for this theme.".into(), "Undo", Ev::Undo);
        }
    }

    /// Change the saved themes. With `said`, that can be undone.
    pub(super) fn change_looks(&mut self, change: impl FnOnce(&mut Vec<Entry>), said: Option<String>) {
        let Some((old, _)) = self.store.change(FILE, change) else { return }; // another window may have added some
        self.refill();
        if let Some(said) = said {
            self.undo = Some(Undo::Looks(old));
            self.say_with(said, "Undo", Ev::Undo);
        } else if matches!(self.undo, Some(Undo::Looks(_))) {
            // it would put back the list from before, without this change
            self.undo = None;
            self.say(String::new());
        }
    }

    /// Under a name that is there already it takes the place of the old one.
    pub(super) fn save_look(&mut self, name: &str) {
        let (name, text) = (name.trim().to_string(), self.look_text());
        self.change_looks(|list| match list.iter_mut().find(|e| same(&e.url, &name)) {
            Some(e) => e.title = text,
            None => list.push(Entry::new(name, text)),
        }, None);
    }

    pub(super) fn rename_look(&mut self, old: &str, new: &str) {
        if !same(old, new) && self.store.read(FILE).iter().any(|e| same(&e.url, new)) {
            return self.say(format!("There is a theme called {} already.", menus::clip(new.trim())));
        }
        self.change_looks(|list| list.iter_mut().filter(|e| e.url == old).for_each(|e| e.url = new.trim().into()), None);
    }

    /// From a backup, next to what there is.
    pub(super) fn add_looks(&mut self, more: Vec<Entry>) {
        self.change_looks(|list| more.into_iter().for_each(|e| if !list.iter().any(|x| same(&x.url, &e.url)) { list.push(e) }), None);
    }

    /// Where the middle of the slider's handle can be in its row.
    fn opacity_track(&self, r: RECT) -> (i32, i32) {
        let to = r.right - self.px(72);
        ((r.left + self.tx(300)).min((r.left + r.right) / 2), to)
    }

    /// Whether the mouse would take hold of the slider here.
    pub fn slides_at(&self, p: POINT) -> bool {
        self.row_at(p).is_some_and(|i| self.rows[i].art == Some(Art::Opacity) && p.x >= self.opacity_track(self.row_rect(i)).0 - self.px(12))
    }

    /// Only this window follows the mouse; `slid` saves it and tells the others.
    pub(super) fn slide(&mut self, x: i32) {
        if let Some(i) = self.rows.iter().position(|r| r.art == Some(Art::Opacity)) {
            let (from, to) = self.opacity_track(self.row_rect(i));
            self.store.settings.set(Setting::Opacity, nearest(x, from, to));
            self.rows[i].right = self.store.settings.name(Setting::Opacity);
            self.shine();
            self.select_row(i);
        }
    }

    pub(super) fn slid(&mut self) {
        self.change_setting(Setting::Opacity, self.setting(Setting::Opacity));
    }

    /// Left and Right on the slider. False when another row is chosen.
    pub(super) fn slide_by(&mut self, by: i32) -> bool {
        let Some(i) = self.selected_row().filter(|i| self.rows[*i].art == Some(Art::Opacity)) else { return false };
        let v = (self.setting(Setting::Opacity) as i32 - by).clamp(0, OPACITIES.len() as i32 - 1) as usize;
        if v != self.setting(Setting::Opacity) {
            self.change_setting(Setting::Opacity, v);
        }
        self.select_row(i);
        true
    }

    fn look_of(&self, theme: usize) -> Theme {
        let own = [None, None, None, read_colour(self.store.text(Colour::Accent.key()))];
        look(theme, self.setting(Setting::Accent), !system::dark(), false, system::accent(), own)
    }

    pub(super) fn draw_art(&self, dc: HDC, art: Art, row: &Row, r: RECT, hot: bool, focus: bool) {
        let (th, p, t) = (self.theme, |v| self.px(v), |v| self.tx(v));
        let chosen = row.on == Some(true);
        let plate = |round| {
            fill_round(dc, r, p(round), if hot { th.hover } else { th.card });
            // the one that is chosen has a line around it, so the shape tells it too and not the colour alone
            ring(dc, r, p(round), p(if chosen || focus { 2 } else { 1 }), if chosen || focus { th.accent_text } else { th.control });
        };
        let words = |left: i32, right: i32| {
            self.label(dc, &row.title, self.font, th.text, RECT { left, right, top: r.top + t(7), bottom: r.top + t(27) }, DT_LEFT);
            self.label(dc, &row.note, self.small, th.dim, RECT { left, right, top: r.top + t(26), bottom: r.bottom - t(5) }, DT_LEFT);
        };
        match art {
            Art::Theme(_) | Art::Saved => {
                let pic = RECT { bottom: r.bottom - t(24), ..r };
                let inner = RECT { left: pic.left + p(4), top: pic.top + p(4), right: pic.right - p(4), bottom: pic.bottom - p(4) };
                match art {
                    Art::Saved => {
                        let (s, own) = read_look(&row.right);
                        self.draw_window(dc, inner, &look(s.get(Setting::Theme), s.get(Setting::Accent), !system::dark(), false, system::accent(), own));
                    }
                    Art::Theme(Some(AS_WINDOWS)) => {
                        // it is one or the other, so it shows both
                        let middle = (inner.left + inner.right) / 2;
                        for (theme, part) in [(7, RECT { right: middle, ..inner }), (0, RECT { left: middle, ..inner })] {
                            unsafe {
                                let state = SaveDC(dc);
                                IntersectClipRect(dc, part.left, part.top, part.right, part.bottom);
                                self.draw_window(dc, inner, &self.look_of(theme));
                                let _ = RestoreDC(dc, state);
                            }
                        }
                    }
                    Art::Theme(Some(v)) => self.draw_window(dc, inner, &self.look_of(v)),
                    _ => {
                        self.draw_window(dc, inner, &th);
                        if !chosen {
                            let (x, y) = ((inner.left + inner.right) / 2, (inner.top + inner.bottom) / 2);
                            let b = RECT { left: x - p(13), right: x + p(13), top: y - p(13), bottom: y + p(13) };
                            fill_round(dc, b, p(13), th.accent_text);
                            self.icon(dc, icons::PENCIL, th.bar, b);
                        }
                    }
                }
                // some have the colour of the page around them
                ring(dc, inner, p(7), p(1), th.control);
                if chosen || hot || focus {
                    ring(dc, pic, p(10), p(2), if chosen || focus { th.accent_text } else { th.off });
                }
                self.label(dc, &row.title, self.small, if chosen { th.text } else { th.dim }, RECT { top: pic.bottom + p(2), ..r }, DT_CENTER);
                if hot && row.gone.is_some() {
                    let b = RECT { left: r.right - p(26), right: r.right - p(6), top: r.top + p(6), bottom: r.top + p(26) };
                    fill_round(dc, b, p(10), th.control);
                    self.icon(dc, icons::CLOSE, th.text, b);
                }
            }
            Art::Accent(v) => {
                let (x, y) = ((r.left + r.right) / 2, r.top + p(20));
                let dot = |size: i32| RECT { left: x - p(size), right: x + p(size), top: y - p(size), bottom: y + p(size) };
                let color = match v {
                    0 => look(self.setting(Setting::Theme), 0, !system::dark(), false, 0, [None; 4]).accent,
                    OWN_ACCENT => read_colour(self.store.text(Colour::Accent.key())).unwrap_or(th.control),
                    _ if v <= HUES.len() => th.hue(v - 1),
                    _ => system::accent(),
                };
                fill_round(dc, dot(12), p(12), color);
                if v == OWN_ACCENT && !chosen {
                    // black or white, whichever can be seen on it
                    let [.., bright] = theme::hsv(color);
                    self.icon(dc, icons::PLUS, if bright > 0.6 { 0 } else { 0xffffff }, dot(12));
                }
                if chosen || hot || focus {
                    ring(dc, dot(17), p(17), p(2), if chosen || focus { th.accent_text } else { th.off });
                }
                self.label(dc, &row.title, self.small, if chosen { th.text } else { th.dim }, RECT { top: r.top + p(38), ..r }, DT_CENTER);
            }
            Art::Colour(..) | Art::Reset | Art::Save => {
                plate(10);
                let y = (r.top + r.bottom - p(28)) / 2;
                let b = RECT { left: r.left + p(12), right: r.left + p(40), top: y, bottom: y + p(28) };
                if let Art::Colour(c, _) = art {
                    fill_round(dc, b, p(14), c.of(&th));
                    ring(dc, b, p(14), p(1), th.off);
                } else {
                    self.icon(dc, if art == Art::Save { icons::PLUS } else { icons::UNDO }, th.text, b);
                }
                words(b.right + p(10), r.right - p(8));
            }
            Art::MoreCursors => {
                plate(10);
                words(r.left + p(14), r.right - p(44));
                self.icon(dc, if row.right.is_empty() { icons::DOWN } else { icons::UP }, th.dim, RECT { left: r.right - p(38), right: r.right - p(12), ..r });
            }
            Art::Tool => {
                plate(8);
                let icon = match row.badge { Some(Badge::Icon(i)) => i, _ => icons::DOTS };
                self.icon(dc, icon, th.dim, RECT { left: r.left + p(6), right: r.left + p(34), ..r });
                let end = r.right - p(if row.opens_menu() { 28 } else { 8 });
                self.label(dc, &row.title, self.small, th.text, RECT { left: r.left + p(38), right: end, ..r }, DT_LEFT);
                if row.opens_menu() {
                    self.icon(dc, icons::DOWN, th.dim, RECT { left: end, right: r.right - p(8), ..r });
                }
            }
            Art::Corners(v) => {
                plate(10);
                let b = RECT { left: r.left + p(14), right: r.left + p(42), top: (r.top + r.bottom - p(28)) / 2, bottom: (r.top + r.bottom + p(28)) / 2 };
                with_corners(CORNERS[v], || {
                    // only the corner itself: the rest of the shape is cut off
                    unsafe {
                        let state = SaveDC(dc);
                        IntersectClipRect(dc, b.left, b.top, b.right, b.bottom);
                        ring(dc, RECT { left: b.left + p(4), top: b.top + p(4), right: b.right + p(30), bottom: b.bottom + p(30) }, p(16), p(3), if chosen { th.accent_text } else { th.dim });
                        let _ = RestoreDC(dc, state);
                    }
                });
                self.label(dc, &row.title, self.font, th.text, RECT { left: b.right + p(10), right: r.right - p(8), ..r }, DT_LEFT);
            }
            Art::Cursor(v) => {
                plate(10);
                let left = r.left + p(12);
                let places = [left, left + p(34)];
                match crate::cursor::pictures(crate::cursor::Look { choice: v, accent: th.accent, ..Default::default() }, p) {
                    Some(both) => for (picture, at) in both.into_iter().zip(places) {
                        self.draw_picture(dc, picture, RECT { left: at, right: at + p(32), ..r }, 255);
                        let _ = unsafe { DeleteObject(picture.into()) };
                    },
                    None => for (name, at) in [IDC_ARROW, IDC_HAND].into_iter().zip(places) {
                        if let Ok(c) = unsafe { LoadCursorW(None, name) } {
                            // its arrow begins in the corner, ours a little inside
                            let _ = unsafe { DrawIconEx(dc, at + p(8), (r.top + r.bottom) / 2 - p(10), HICON(c.0), 0, 0, 0, None, DI_NORMAL) };
                        }
                    },
                }
                self.label(dc, &row.title, self.font, th.text, RECT { left: left + p(76), right: r.right - p(8), ..r }, DT_LEFT);
            }
            Art::CursorSize(_) | Art::CursorFade(_) => {
                plate(10);
                let mut look = self.cursor();
                look.choice = look.choice.max(1);
                if let Art::CursorSize(v) = art { look.size = v }
                if let Art::CursorFade(v) = art { look.fade = v }
                let left = r.left + p(10);
                for (i, picture) in crate::cursor::pictures(look, p).into_iter().flatten().enumerate() {
                    if i == 0 {
                        self.draw_picture(dc, picture, RECT { left, right: left + p(48), ..r }, 255);
                    }
                    let _ = unsafe { DeleteObject(picture.into()) };
                }
                self.label(dc, &row.title, self.font, th.text, RECT { left: left + p(56), right: r.right - p(8), ..r }, DT_LEFT);
            }
            Art::Opacity => {
                plate(10);
                let (from, to) = self.opacity_track(r);
                words(r.left + p(14), from - p(20));
                let (percent, y) = (OPACITIES[self.setting(Setting::Opacity)] as i32, (r.top + r.bottom) / 2);
                let x = from + (to - from) * (percent - 50) / 50;
                let line = |a: i32, b: i32, color| fill_round(dc, RECT { left: a, right: b, top: y - p(2), bottom: y + p(2) }, p(2), color);
                line(from - p(2), to + p(2), th.off);
                line(from - p(2), x, th.accent);
                fill_round(dc, RECT { left: x - p(8), right: x + p(8), top: y - p(8), bottom: y + p(8) }, p(8), th.accent);
                self.label(dc, &row.right, self.font, th.text, RECT { left: to + p(14), right: r.right - p(12), ..r }, DT_RIGHT);
            }
        }
    }

    /// A small Aqualite in these colours: tabs, toolbar with the address, and a page with text and a button.
    fn draw_window(&self, dc: HDC, r: RECT, c: &Theme) {
        let p = |v| self.px(v);
        let (strip, bar) = (r.top + p(12), r.top + p(25));
        let at = |left, top, wide, high| RECT { left, top, right: left + wide, bottom: top + high };
        fill_round(dc, r, p(7), c.strip);
        // round at the bottom only
        unsafe {
            let state = SaveDC(dc);
            IntersectClipRect(dc, r.left, strip, r.right, r.bottom);
            fill_round(dc, r, p(7), c.page);
            fill(dc, RECT { top: strip, bottom: bar, ..r }, c.bar);
            let _ = RestoreDC(dc, state);
        }
        // too small for round corners to be seen, and plain ones are drawn many times faster
        fill(dc, at(r.left + p(7), r.top + p(4), p(26), p(8)), c.bar);
        fill(dc, at(r.left + p(12), r.top + p(8), p(14), p(2)), c.text);
        fill(dc, RECT { left: r.left + p(18), right: r.right - p(8), top: strip + p(4), bottom: bar - p(3) }, c.field);
        fill(dc, at(r.left + p(8), strip + p(5), p(4), p(4)), c.accent_text);
        let wide = r.right - r.left - p(16);
        fill(dc, at(r.left + p(8), bar + p(8), wide * 3 / 5, p(3)), c.text);
        fill(dc, at(r.left + p(8), bar + p(15), wide * 2 / 5, p(3)), c.dim);
        fill(dc, at(r.right - p(26), bar + p(16), p(18), p(8)), c.accent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opacity_slider() {
        assert_eq!([-50, 100, 200, 300, 900].map(|x| OPACITIES[nearest(x, 100, 300)]), [50, 50, 75, 100, 100]);
        // a click where the handle stands changes nothing
        for (i, percent) in OPACITIES.iter().enumerate() {
            assert_eq!(nearest(100 + 200 * (*percent as i32 - 50) / 50, 100, 300), i);
        }
    }

    #[test]
    fn looks_there_and_back() {
        let mut s = Settings::default();
        let own = |c| [Some(0x1d2b53), None, Some(0xffffff), Some(0xffb040)][c as usize];
        assert_eq!(write_look(&s, own), "theme=0 accent=0 opacity=0 corners=0 owncolour=#1d2b53 owntext=#ffffff"); // the accent isn't in use
        [(Setting::Theme, 3), (Setting::Accent, OWN_ACCENT), (Setting::Opacity, 4), (Setting::Corners, 2)].into_iter().for_each(|(k, v)| s.set(k, v));
        let text = write_look(&s, own);
        let (back, colours) = read_look(&text);
        assert_eq!((back, colours), (s, [Some(0x1d2b53), None, Some(0xffffff), Some(0xffb040)]));
        // a file that somebody changed: nothing but the look, and nothing that isn't there
        assert_eq!(read_look("theme=99 opacity=x block=0 owncolour=red = nonsense"), (Settings::default(), [None; 4]));
        assert!(same(" Night ", "night") && !same("Night", "Nights"));
    }

    #[test]
    fn what_there_is_fills_its_lines() {
        assert_eq!((Setting::Theme.choices().len() + 1) % Art::Theme(None).size(760).0 as usize, 0);
        assert_eq!(Setting::Cursor.choices().len() % Art::Cursor(0).size(760).0 as usize, 0);
        assert_eq!((Setting::CursorSize.choices().len(), Setting::CursorFade.choices().len()), (crate::cursor::SIZES.len(), crate::cursor::FADES.len()));
        assert_eq!(Setting::Accent.choices().len(), Art::Accent(0).size(760).0 as usize);
    }
}
