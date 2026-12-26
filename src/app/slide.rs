//! The tabs on their way to new places, after one was opened or closed. It is there or gone at once, and a click counts for
//! where everything ends up: all of this is only drawn.
use super::*;

/// How long that takes, in seconds.
const TIME: f64 = 0.12;
/// How far it is at its first picture, so that this one already shows something moving.
const AHEAD: Duration = Duration::from_millis(16);

pub(super) struct Slide {
    /// Its first step. Not before that, because opening the next tab can take a moment, and more can come and go until then.
    start: Option<Instant>,
    /// Where everything goes is known.
    aimed: bool,
    /// Where the tabs are. When that changes meanwhile, they stand in their new places at once.
    area: RECT,
    /// Where everything was, with the lasting names of `key`.
    from: Vec<(Part, RECT)>,
    /// Tabs that were opened: they grow out of the end of the one before them.
    opened: Vec<u32>,
    ghosts: Vec<Ghost>,
}

impl Slide {
    /// A tab got the page that was loading ahead, and its id with it.
    pub(super) fn rename(&mut self, old: u32, new: u32) {
        self.opened.iter_mut().filter(|id| **id == old).for_each(|id| *id = new);
        self.from.iter_mut().filter(|f| f.0 == Part::Tab(old as usize)).for_each(|f| f.0 = Part::Tab(new as usize));
    }

    fn gone_by(&self) -> f64 {
        self.start.map_or(0., |s| s.elapsed().as_secs_f64())
    }
}

/// A picture of a tab that was closed or pushed out of the row, which gets smaller until it is gone.
struct Ghost {
    pic: HBITMAP,
    pinned: bool,
    from: RECT,
    to: RECT,
}

impl Drop for Ghost {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(self.pic.into()) };
    }
}

/// What to draw of a slide now.
#[derive(Default)]
pub(super) struct Slid {
    /// Pictures of tabs that are gone, where they go, and whether only within `room`.
    pub ghosts: Vec<(HBITMAP, RECT, bool)>,
    /// The tabs that aren't pinned stay in here, also those that come from outside the row.
    pub room: Option<RECT>,
    /// Came into the row just now, over what is still there.
    pub fresh: Vec<usize>,
    /// Still smaller than their contents.
    pub growing: Vec<(usize, RECT)>,
}

/// How much of the way is left after `t` seconds: fast at first, then slowing down.
fn left_over(t: f64) -> f64 {
    (1. - t / TIME).clamp(0., 1.).powi(3)
}

/// How far each side of something still is from its place.
fn off(from: RECT, to: RECT, rest: f64) -> [i32; 4] {
    [(from.left, to.left), (from.top, to.top), (from.right, to.right), (from.bottom, to.bottom)].map(|(a, b)| ((a - b) as f64 * rest).round() as i32)
}

fn moved(r: RECT, by: [i32; 4]) -> RECT {
    RECT { left: r.left + by[0], top: r.top + by[1], right: r.right + by[2], bottom: r.bottom + by[3] }
}

impl App {
    /// The name of a part that has a place in the row, whichever tabs come and go.
    fn key(&self, part: Part) -> Option<Part> {
        match part {
            Part::Tab(_) | Part::Group(_) | Part::NewTab => Some(self.lasting(part)),
            Part::Hidden(_) => Some(Part::Hidden(0)),
            _ => None,
        }
    }

    /// Remember where the tabs are drawn, just before these ones are closed, or another is opened. `None` when nothing is to move.
    pub(super) fn before_slide(&mut self, closing: &[u32]) -> Option<Slide> {
        let still = self.bare || self.leaving || !self.bars() || self.minimised() || !unsafe { IsWindowVisible(self.hwnd) }.as_bool() || self.drag.as_ref().is_some_and(|d| d.moved);
        if still || self.tabs.iter().all(|t| closing.contains(&t.id)) || !system::animates() || self.on(Setting::Battery) && system::unplugged() {
            return None;
        }
        let area = self.strip_area();
        let waiting = self.slide.take_if(|s| !s.aimed && s.area == area);
        if closing.is_empty() && waiting.is_some() {
            return waiting; // nothing has moved since
        }
        let mut parts = self.parts();
        if let Some(mut s) = waiting {
            for (part, r) in parts {
                if let Part::Tab(i) = part && closing.contains(&self.tabs[i].id) && let Some(from) = s.from.iter().find(|f| Some(f.0) == self.key(part)).map(|f| f.1) {
                    s.ghosts.push(self.shrinking(i, r, from));
                }
            }
            return Some(s);
        }
        let now = self.on_the_way(&mut parts);
        let places: Vec<RECT> = now.ghosts.iter().map(|g| g.1).collect();
        // what is still on its way goes on from where it is
        let (mut ghosts, mut opened) = self.slide.take().filter(|s| s.area == area).map_or((vec![], vec![]), |s| (s.ghosts, s.opened));
        opened.retain(|id| !closing.contains(id));
        ghosts.iter_mut().zip(places).for_each(|(g, at)| g.from = at);
        ghosts.retain(|g| g.from.right > g.from.left && g.from.bottom > g.from.top);
        let from = parts.iter().filter_map(|(part, r)| Some((self.key(*part)?, *r))).collect();
        for (part, r) in parts {
            if let Part::Tab(i) = part && closing.contains(&self.tabs[i].id) && r.right > r.left && r.bottom > r.top {
                ghosts.push(self.shrinking(i, r, r));
            }
        }
        Some(Slide { start: None, aimed: false, area, from, opened, ghosts })
    }

    /// Tab `i` as big as `size`, which goes away from `from`.
    fn shrinking(&mut self, i: usize, size: RECT, from: RECT) -> Ghost {
        // like any tab in the background, without the cross
        let (active, hover) = (std::mem::replace(&mut self.active, usize::MAX), self.hover.take());
        let pic = self.picture(i, size);
        (self.active, self.hover) = (active, hover);
        Ghost { pic, pinned: self.tabs[i].pinned, from, to: from }
    }

    /// The same for a tab that was just put into the list.
    pub(super) fn open_slide(&mut self, places: Option<Slide>, id: u32) {
        let places = places.map(|mut s| {
            s.opened.push(id);
            s
        });
        self.start_slide(places);
    }

    fn picture(&self, i: usize, r: RECT) -> HBITMAP {
        let all = RECT { left: 0, top: 0, right: r.right - r.left, bottom: r.bottom - r.top };
        unsafe {
            let dc = CreateCompatibleDC(None);
            let pic = draw::canvas(dc, all.right, all.bottom);
            let old = SelectObject(dc, pic.into());
            draw::fill(dc, all, self.strip_colour());
            self.draw_tab(dc, i, all);
            SelectObject(dc, old);
            let _ = DeleteDC(dc);
            pic
        }
    }

    /// Move everything to its new place, as soon as there is nothing else to do.
    pub(super) fn start_slide(&mut self, slide: Option<Slide>) {
        self.slide = slide;
        if self.slide.is_some() {
            // the main loop does it picture by picture; the timer is for while a menu holds that up
            unsafe { SetTimer(Some(self.hwnd), TIMER_SLIDE, 15, None) };
        }
    }

    /// Before the first picture, when the places are final: find out where the ones that are gone go.
    pub fn aim_slide(&mut self) {
        if self.slide.as_ref().is_none_or(|s| s.aimed) {
            return;
        }
        self.aim_again();
        let Some(mut s) = self.slide.take() else { return };
        let parts = self.parts();
        let stays = |key: &Part| parts.iter().any(|x| self.key(x.0) == Some(*key));
        let loose = |id: usize| self.place(id as u32).filter(|i| !self.tabs[*i].pinned);
        // an opened tab can push others out of a full row
        let (still, out): (Vec<_>, Vec<_>) = s.from.iter().filter_map(|(key, r)| match key {
            Part::Tab(id) if r.right > r.left && r.bottom > r.top => Some((loose(*id)?, *r, stays(key))),
            _ => None,
        }).partition(|x| x.2);
        if !still.is_empty() {
            let out: Vec<Ghost> = out.into_iter().map(|(i, r, _)| self.shrinking(i, r, r)).collect();
            s.ghosts.extend(out);
        }
        let side = self.on(Setting::Side);
        let (begin, end) = (|r: &RECT| if side { r.top } else { r.left }, |r: &RECT| if side { r.bottom } else { r.right });
        let place = |key: Part| parts.iter().find(|x| self.key(x.0) == Some(key)).map(|x| x.1);
        let pinned = |key: Part| matches!(key, Part::Tab(id) if self.tabs.iter().any(|t| t.id as usize == id && t.pinned));
        for g in &mut s.ghosts {
            // the end of the one before it, or the start of the row
            let before = s.from.iter().rev().filter(|(key, was)| !matches!(key, Part::NewTab | Part::Hidden(_)) && !pinned(*key) && end(was) <= begin(&g.from));
            let at = before.filter_map(|(key, _)| place(*key)).next().map_or(begin(&g.from), |r| end(&r));
            g.to = match () {
                _ if g.pinned => RECT { right: g.from.left, ..g.from },
                _ if side => RECT { top: at, bottom: at, ..g.from },
                _ => RECT { left: at, right: at, ..g.from },
            };
        }
        s.aimed = true;
        self.slide = Some(s);
    }

    pub fn sliding(&self) -> bool {
        self.slide.is_some()
    }

    pub fn slide_step(&mut self) {
        self.aim_slide();
        if let Some(s) = &mut self.slide {
            s.start.get_or_insert_with(|| Instant::now().checked_sub(AHEAD).unwrap_or_else(Instant::now));
        }
        if self.slide.as_ref().is_none_or(|s| s.gone_by() >= TIME) {
            self.slide = None;
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_SLIDE) };
        }
        let _ = unsafe { InvalidateRect(Some(self.hwnd), Some(&self.strip_area()), false) };
    }

    /// Put the parts where they are drawn at this moment.
    pub(super) fn on_the_way(&self, parts: &mut [(Part, RECT)]) -> Slid {
        let area = self.strip_area();
        let Some(s) = self.slide.as_ref().filter(|s| s.area == area && !self.drag.as_ref().is_some_and(|d| d.moved)) else { return Slid::default() };
        let rest = left_over(s.gone_by());
        let was = |part: Part| self.key(part).and_then(|key| s.from.iter().find(|f| f.0 == key)).map(|f| f.1);
        let item = |part: Part| matches!(part, Part::Group(_)) || matches!(part, Part::Tab(i) if !self.tabs[i].pinned);
        let start = parts.iter().find(|x| item(x.0)).map(|x| x.1);
        // what comes into the row goes along with its neighbour
        let mut last = parts.iter().filter(|x| item(x.0)).find_map(|(part, r)| Some(off(was(*part)?, *r, rest))).unwrap_or_default();
        let (mut own, mut fresh, mut growing, mut small) = ([0; 4], vec![], vec![], false);
        let (side, mut end) = (self.on(Setting::Side), None);
        for (n, (part, r)) in parts.iter_mut().enumerate() {
            let by = match *part {
                // on the right in their tab
                Part::CloseTab(_) | Part::Mute(_) if small => {
                    *r = RECT::default();
                    continue;
                }
                Part::CloseTab(_) | Part::Mute(_) => [own[2], (own[1] + own[3]) / 2, own[2], (own[1] + own[3]) / 2],
                part if self.key(part).is_some() => {
                    let old = was(part);
                    let opened = matches!(part, Part::Tab(i) if s.opened.contains(&self.tabs[i].id));
                    let nothing = || {
                        let at = end.unwrap_or(if side { r.top } else { r.left });
                        if side { RECT { top: at, bottom: at, ..*r } } else { RECT { left: at, right: at, ..*r } }
                    };
                    let old = old.or_else(|| opened.then(nothing));
                    own = old.map_or(last, |old| off(old, *r, rest));
                    small = false;
                    if opened {
                        let now = moved(*r, own);
                        small = now.right - now.left < self.px(60) || now.bottom - now.top < self.px(20);
                        growing.push((n, now));
                    }
                    if item(part) {
                        last = own;
                        end = old.map(|o| if side { o.bottom } else { o.right });
                        fresh.extend(old.is_none().then_some(n));
                    }
                    own
                }
                _ => continue,
            };
            *r = moved(*r, by);
        }
        let stop = parts.iter().filter(|x| matches!(x.0, Part::Hidden(_)) || !side && x.0 == Part::NewTab).map(|x| if side { x.1.top } else { x.1.left }).min();
        Slid {
            ghosts: s.ghosts.iter().map(|g| (g.pic, moved(g.to, off(g.from, g.to, rest)), !g.pinned)).collect(),
            room: start.map(|r| if side { RECT { top: r.top, bottom: stop.unwrap_or(area.bottom), ..area } } else { RECT { left: r.left, right: stop.unwrap_or(area.right), ..area } }),
            fresh,
            growing,
        }
    }
}

/// Draw only within `room`.
pub(super) fn within(dc: HDC, room: Option<RECT>, draw: impl FnOnce()) {
    let Some(r) = room else { return draw() };
    unsafe {
        let old = SaveDC(dc);
        IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
        draw();
        let _ = RestoreDC(dc, old);
    }
}

pub(super) fn draw_ghost(dc: HDC, pic: HBITMAP, r: RECT) {
    unsafe {
        let from = CreateCompatibleDC(Some(dc));
        let old = SelectObject(from, pic.into());
        let _ = BitBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(from), 0, 0, SRCCOPY);
        SelectObject(from, old);
        let _ = DeleteDC(from);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_stay_side_by_side() {
        let tab = |left, right| RECT { left, right, top: 6, bottom: 38 };
        // from 90 wide to 101 wide, with 90 of a closed one between them
        let (a, b) = ((tab(10, 100), tab(10, 111)), (tab(190, 280), tab(111, 212)));
        for t in [0., 0.03, 0.1, 0.119, 0.12, 5.] {
            let rest = left_over(t);
            let (a, b) = (moved(a.1, off(a.0, a.1, rest)), moved(b.1, off(b.0, b.1, rest)));
            let ghost = moved(tab(111, 111), off(tab(100, 190), tab(111, 111), rest));
            assert!((a.right - ghost.left).abs() <= 1 && (ghost.right - b.left).abs() <= 1, "{t}: {a:?} {ghost:?} {b:?}");
        }
        assert_eq!([left_over(0.), left_over(TIME), left_over(9.)], [1., 0., 0.]);
        assert!(left_over(TIME / 2.) < 0.2); // most of the way at once
    }
}
