//! Two to four tabs that show at the same time.
use super::*;

pub(super) const MOST: usize = 4;

/// Three are one on the left and two on the right, four are two rows of two.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Split {
    pub ids: Vec<u32>,
    /// How much of the width the left ones get, in thousandths, and of the height the upper ones.
    pub wide: u16,
    pub tall: u16,
    /// Two of them above each other.
    pub rows: bool,
}

impl Split {
    fn new(a: u32, b: u32) -> Self {
        Split { ids: vec![a, b], wide: 500, tall: 500, rows: false }
    }

    /// The next one comes first.
    pub fn turn(&mut self) {
        self.ids.rotate_left(1);
        if self.ids.len() == 2 {
            (self.wide, self.tall) = (1000 - self.wide, 1000 - self.tall);
        }
    }

    /// Where each of them goes, and the lines between them, which can be dragged.
    fn cut(&self, all: RECT, line: i32, gap: i32, least: (i32, i32)) -> (Vec<RECT>, Vec<(Part, RECT)>) {
        let at = |from: i32, to: i32, share: u16, least: i32| {
            let least = least.min((to - from - line) / 2).max(0); // in a narrow window each has half
            from + ((to - from) * share as i32 / 1000).clamp(least, (to - from - least - line).max(least))
        };
        let (x, y) = (at(all.left, all.right, self.wide, least.0), at(all.top, all.bottom, self.tall, least.1));
        let all = RECT { top: all.top + gap, ..all }; // for the line that shows which one is in use
        let (left, right) = (RECT { right: x, ..all }, RECT { left: x + line, ..all });
        let upper = |r: RECT| RECT { bottom: y, ..r };
        let lower = |r: RECT| RECT { top: y + line + gap, ..r };
        let down = (Part::Divider, RECT { left: x, right: x + line, top: all.top - gap, bottom: all.bottom });
        let across = |r: RECT| (Part::Divider2, RECT { top: y, bottom: y + line, ..r });
        match self.ids.len() {
            2 if self.rows => (vec![upper(all), lower(all)], vec![across(all)]),
            2 => (vec![left, right], vec![down]),
            3 => (vec![left, upper(right), lower(right)], vec![down, across(right)]),
            _ => (vec![upper(left), upper(right), lower(left), lower(right)], vec![down, across(left), across(right)]),
        }
    }
}

impl App {
    fn cut(&self) -> (Vec<RECT>, Vec<(Part, RECT)>) {
        match &self.pair {
            Some(s) if !self.beside().is_empty() => s.cut(self.content(), self.px(6), self.px(2), (self.px(if s.ids.len() > 2 { 200 } else { 320 }), self.px(120))),
            _ => Default::default(),
        }
    }

    /// The tabs that are side by side now, and where.
    pub(super) fn panes(&self) -> Vec<(u32, RECT)> {
        let front = self.front().filter(|t| t.kind == Kind::Web).map(|t| (t.id, self.content()));
        let mut out: Vec<_> = self.beside().iter().copied().zip(self.cut().0).collect();
        if out.is_empty() {
            out.extend(front.filter(|_| !self.shows_list()));
        }
        out.extend(self.docked().zip(self.dock_rect()));
        out
    }

    pub(super) fn dividers(&self) -> Vec<(Part, RECT)> {
        let mut out = self.cut().1;
        if let Some(r) = self.dock_rect() {
            let x = if self.on(Setting::SideRight) { r.right } else { r.left - self.px(6) };
            out.push((Part::DockEdge, RECT { left: x, right: x + self.px(6), ..r }));
        }
        out
    }

    pub(super) fn drag_divider(&mut self, part: Part, p: POINT) {
        if part == Part::DockEdge {
            return self.drag_dock(p.x);
        }
        let all = self.content();
        let share = |at: i32, size: i32| (at * 1000 / size.max(1)).clamp(100, 900) as u16;
        if let Some(s) = &mut self.pair {
            if part == Part::Divider { s.wide = share(p.x - all.left, all.right - all.left) } else { s.tall = share(p.y - all.top, all.bottom - all.top) }
        }
        self.layout();
    }

    /// The front tab and the one used before it; again to stop.
    pub(super) fn side_by_side(&mut self) {
        let front = self.front().map_or(0, |t| t.id);
        if !self.beside().is_empty() {
            self.pair = None;
            return self.layout();
        }
        match self.tabs.iter().filter(|t| t.id != front && Some(t.id) != self.dock && t.is_site()).max_by_key(|t| t.last_used).map(|t| t.id) {
            Some(other) => self.pair_up(front, other),
            None => self.say("Open a second website first.".into()),
        }
    }

    /// `b` right of `a`. When one of them is side by side with others already, the other one joins.
    pub(super) fn pair_up(&mut self, a: u32, b: u32) {
        if self.client().right < self.px(660) {
            return self.say("Make the window wider first.".into());
        }
        let site = |id| self.tabs.iter().any(|t| t.id == id && t.kind == Kind::Web);
        if a == b || !site(a) || !site(b) {
            return self.say("Only websites can be side by side.".into());
        }
        match self.pair.take().filter(|s| s.ids.len() < MOST && s.ids.contains(&a) != s.ids.contains(&b)) {
            Some(mut s) => {
                if s.ids.contains(&a) { s.ids.push(b) } else { s.ids.insert(0, a) }
                self.pair = Some(s);
            }
            None => self.pair = Some(Split::new(a, b)),
        }
        for id in self.beside().to_vec() {
            self.wake(id);
        }
        self.layout();
    }

    /// This tab stands alone from now on. Says whether it didn't before.
    pub(super) fn unpair(&mut self, id: u32) -> bool {
        if self.dock == Some(id) && !self.tabs.iter().any(|t| t.id == id) {
            self.dock = None;
            self.keep_dock();
        }
        let Some(s) = self.pair.as_mut().filter(|s| s.ids.contains(&id)) else { return false };
        s.ids.retain(|i| *i != id);
        self.pair.take_if(|s| s.ids.len() < 2);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panes_fill_the_page() {
        let all = RECT { left: 100, top: 80, right: 1100, bottom: 880 };
        for n in 2..=MOST {
            for rows in [false, true] {
                let mut s = Split { ids: (1..=n as u32).collect(), rows, ..Split::new(1, 2) };
                let (panes, lines) = s.cut(all, 6, 2, (200, 120));
                assert_eq!(panes.len(), n);
                for (i, a) in panes.iter().enumerate() {
                    assert!(a.left >= all.left && a.right <= all.right && a.top >= all.top && a.bottom <= all.bottom && a.right - a.left >= 200 && a.bottom - a.top >= 120);
                    // none covers another one, or a line
                    let apart = |b: &RECT| a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top;
                    assert!(panes[i + 1..].iter().all(apart) && lines.iter().all(|l| apart(&l.1)), "{n} {rows}");
                }
                s.turn();
                assert_eq!(s.ids[0], 2);
            }
        }
    }
}
