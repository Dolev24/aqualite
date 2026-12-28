//! Opening, closing, grouping and putting away tabs, and the panel for work outside them.
use super::*;

/// How many closed tabs can be opened again.
const CLOSED_MAX: usize = 100;

/// What `tabs.txt` remembers about a tab's place: pinned, or its group.
pub(super) fn place_text(t: &Tab, groups: &[Group]) -> String {
    let place = match groups.iter().find(|g| g.id == t.group) {
        _ if t.pinned => "pin".into(),
        Some(g) => format!("group|{}|{}|{}|{}", g.hue, g.folded as u8, g.id, g.name),
        None => String::new(),
    };
    boxes::with_jar(t.jar, if t.name.is_empty() { place } else { format!("name|{}|{place}", t.name.replace('|', "/")) })
}

/// The user's own name for a tab in such a text, and the rest.
pub(super) fn name_from(place: &str) -> (&str, &str) {
    let place = boxes::jar_from(place).1;
    place.strip_prefix("name|").and_then(|p| p.split_once('|')).unwrap_or(("", place))
}

/// The group in such a text.
pub(super) fn group_from(place: &str) -> Option<Group> {
    let mut p = place.strip_prefix("group|")?.splitn(4, '|');
    let mut next = || p.next();
    let (hue, folded, id) = (next()?.parse().ok()?, next()? == "1", next()?.parse().ok()?);
    Some(Group { id, name: next()?.into(), hue, folded })
}

impl App {
    pub(super) fn pins(&self) -> usize {
        self.tabs.iter().take_while(|t| t.pinned).count()
    }

    pub(super) fn add_tab(&mut self, at: usize, kind: Kind, url: String) -> u32 {
        let (id, places) = (next_id(), self.before_slide(&[]));
        let at = at.clamp(self.pins(), self.tabs.len());
        // in the middle of a group: it belongs there
        let group = match (at.checked_sub(1).and_then(|i| self.tabs.get(i)), self.tabs.get(at)) {
            (Some(a), Some(b)) if a.group == b.group => a.group,
            _ => 0,
        };
        self.active += (!self.tabs.is_empty() && at <= self.active) as usize;
        self.tabs.insert(at, Tab {
            id, kind, view: View::None, url, title: String::new(), name: String::new(), icon: HICON::default(), loading: false, can_back: false, can_forward: false,
            last_used: Instant::now(), suspended: false, unsaved: false, typed: Typed::Nothing, closing: false, opener: 0, trail: vec![], scroll: 0,
            coming: String::new(), visited: String::new(), waiting: false, player: false, volume: 0.5, sound: Volume::default(), site_muted: false, jar: 0, pinned: false, group,
            zoom: 1., speed: 1., insecure: None, picking: false, offers: (false, false), live: None, original: None, ahead: None, section: 0,
        });
        self.open_slide(places, id);
        id
    }

    /// Where a tab goes that belongs to no other.
    pub(super) fn new_place(&self) -> usize {
        if self.on(Setting::Next) { self.active + 1 } else { self.tabs.len() }
    }

    /// Where a tab opened from tab `id` goes: behind the ones opened from it before.
    pub(super) fn after(&self, id: u32) -> usize {
        let Some(i) = self.place(id) else { return self.tabs.len() };
        i + 1 + self.tabs[i + 1..].iter().take_while(|t| t.opener == id).count()
    }

    /// A tab for `url`, opened from tab `from`. It joins that one's group, unless it goes to the end.
    pub(super) fn add_from(&mut self, from: u32, url: String, how: How) -> u32 {
        let end = how == How::End;
        let id = self.add_tab(if end { self.tabs.len() } else { self.after(from) }, Kind::Web, url);
        let (group, jar) = self.tab(from).map_or((0, 0), |t| (t.group, t.jar));
        self.settle_jar(id, jar);
        if let Some(t) = self.tab(id) {
            (t.opener, t.group) = (from, if end { 0 } else { group });
        }
        if end {
            return id; // a group would pull it back to the others
        }
        let name = self.tab(from).filter(|t| group == 0 && !t.pinned && t.is_site()).map(|t| host(&t.url).trim_start_matches("www.").to_string());
        if let Some(name) = name.filter(|_| self.on(Setting::AutoGroup)) {
            self.new_group(vec![from, id], name);
        }
        id
    }

    /// The tab in front was opened with a middle click.
    pub(super) fn front_to_end(&mut self) {
        let mut t = self.tabs.remove(self.active);
        let id = t.id;
        (t.group, t.pinned) = (0, false);
        self.tabs.push(t);
        self.follow.set(true);
        self.tidy_tabs(id);
    }

    pub(super) fn remember_visit(&mut self, id: u32) {
        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id && !t.player) {
            t.visited = t.url.clone();
            let (url, title) = (t.url.clone(), t.title.clone());
            if !self.store.private && self.store.bookmarks.iter().any(|b| b.place == LATER && b.time == 0 && b.url == url) {
                self.store.change_bookmarks(|list| list.iter_mut().filter(|b| b.place == LATER && b.url == url).for_each(|b| b.time = now()));
            }
            if let Some(e) = self.store.visit(&url, &title, now()) {
                frames::push_others(|| Ev::Visit(e.clone()));
            }
        }
    }

    pub(super) fn select_id(&mut self, id: u32) {
        if let Some(i) = self.place(id) {
            self.select(i);
        }
    }

    pub(super) fn select(&mut self, i: usize) {
        self.drop_ahead();
        self.hide_drops();
        self.close_sound();
        self.close_dark(false);
        self.close_exts(false);
        self.handle(Ev::ClosePanel);
        self.focus = None;
        if let Some(old) = self.tabs.get_mut(self.active) {
            old.last_used = Instant::now();
        }
        let moved = i != self.active;
        if moved && self.on(Setting::Trim) && self.last_pressure.is_none_or(|t| t.elapsed() >= Duration::from_secs(10)) {
            if let Some(p) = self.tabs.get(self.active).filter(|t| t.is_site() && !t.loading && !t.suspended).and_then(Tab::page) {
                self.last_pressure = Some(Instant::now());
                p.pressure_moderate();
            }
        }
        if moved && self.on(Setting::AutoPip) {
            for (at, out) in [(self.active, true), (i, false)] {
                if let Some(t) = self.tabs.get(at).filter(|t| t.is_site()) && let Some(p) = t.page() {
                    p.ask(t.id, Tool::Quiet, &tools::pip_auto(out));
                }
            }
        }
        self.active = i;
        if moved {
            self.follow.set(true);
            if self.page_full {
                self.full_screen(false);
            }
            let _ = unsafe { SetWindowTextW(self.find, w!("")) };
        }
        let id = self.tabs[i].id;
        self.wake(id);
        for other in self.beside().iter().copied().chain(self.docked()).collect::<Vec<_>>() {
            self.wake(other);
        }
        self.show_address();
        self.window_title();
        if self.tabs[i].kind == Kind::Downloads {
            self.look_for_files();
        }
        self.fill_list();
        self.layout();
        if self.tabs[i].kind == Kind::Home { self.act(Action::FocusAddress) } else { self.focus_page() }
    }

    /// A tab that was put to sleep, or never loaded, starts now.
    pub(super) fn wake(&mut self, id: u32) {
        let Some(t) = self.tab(id) else { return };
        (t.suspended, t.last_used) = (false, Instant::now());
        if t.kind == Kind::Web && matches!(t.view, View::None) {
            self.start_page(id, None);
        }
    }

    pub(super) fn downloads_in(&self, id: u32) -> bool {
        self.busy_tabs().contains(&id)
    }

    /// Close a tab, unless something in it would be lost.
    pub(super) fn close_tab(&mut self, i: usize) {
        let id = self.tabs[i].id;
        let name = self.downs.borrow().iter().find(|d| d.tab == id && d.running()).map(Down::name);
        if let Some(name) = name {
            let more = format!("{name} isn't finished. Closing this tab stops it.");
            return ask(Ask::Confirm { main: "Stop the download?".into(), more, yes: "Close tab", no: "Keep open", then: Ev::CloseAnyway(id), other: None });
        }
        // asking a second time closes it at once: a page that hangs never answers
        let t = &mut self.tabs[i];
        if t.typed != Typed::Nothing && !t.closing && t.page().is_some() {
            t.closing = true;
            if let Some(p) = t.page() {
                return p.check_leaving(id);
            }
        }
        self.remove_tab(i);
    }

    pub(super) fn closing_checked(&mut self, id: u32, holds_text: bool) {
        let Some(i) = self.place(id).filter(|i| self.tabs[*i].closing) else { return };
        if !holds_text {
            return self.remove_tab(i);
        }
        self.tabs[i].closing = false;
        ask(Ask::Confirm { main: "Leave this page?".into(), more: "What you typed there will be lost.".into(), yes: "Close tab", no: "Stay", then: Ev::CloseAnyway(id), other: None });
    }

    /// Take a tab out of the list. What it left in `closed` isn't saved yet, nor is the window laid out.
    fn take_out(&mut self, i: usize) -> Tab {
        self.empty_jar(self.tabs[i].id);
        let mut t = self.tabs.remove(i);
        if let Some(popup) = t.drop_page().filter(|p| self.is_live(p.opener)) {
            popup.finish(None);
        }
        let _ = unsafe { DestroyIcon(t.icon) };
        self.offered.take_if(|o| o.0 == t.id);
        self.unpair(t.id);
        self.downs_died(Some(t.id));
        self.picked.retain(|id| *id != t.id);
        if t.is_site() && !self.bare && !self.brief(t.jar) {
            self.closed.push(Entry { time: now(), place: boxes::with_jar(t.jar, i.to_string()), ..Entry::new(&t.url, t.label()) });
        }
        if t.is_site() {
            self.forget_left(&t.url, t.jar);
        }
        self.groups.retain(|g| self.tabs.iter().any(|t| t.group == g.id));
        if let Some(Part::Tab(id) | Part::CloseTab(id) | Part::Mute(id)) = self.focus && id == t.id as usize {
            // on to the next one, so that Delete can be pressed again
            self.focus = self.tabs.get(i).or(self.tabs.last()).map(|t| Part::Tab(t.id as usize));
            self.tell_focus();
        }
        t
    }

    pub(super) fn remove_tab(&mut self, i: usize) {
        let (before, places) = (self.closed.len(), self.before_slide(&[self.tabs[i].id]));
        let t = self.take_out(i);
        if self.closed.len() > before {
            self.save_closed();
        }
        if self.tabs.is_empty() {
            if !self.on(Setting::KeepWindow) || self.bare {
                if !self.bare && !self.leaving && self.neighbours().is_empty() {
                    // only closing the window keeps its tabs; the ones still offered on the new tab stay offered
                    self.store.save_tabs(&self.last_tabs);
                    self.keep_session(self.last_tabs.clone()); // so that it knows, when a window of another kind stays open
                }
                return self.shut_down();
            }
            self.active = 0;
            self.add_tab(0, Kind::Home, String::new());
            return self.select(0);
        }
        if i == self.active {
            self.active = usize::MAX; // the old tab is gone, there is nothing to leave behind
            // on to the next one opened from the same page, and when there is none, back to that page
            let kin = self.tabs.get(i).is_some_and(|n| n.opener == t.opener);
            let from = self.place(t.opener).filter(|_| !kin);
            self.select(from.unwrap_or(i.min(self.tabs.len() - 1)));
        } else {
            self.active -= (i < self.active) as usize;
            self.layout();
        }
        self.start_slide(places);
        self.aim_again();
    }

    pub(super) fn save_closed(&mut self) {
        self.store.late("closed.txt", &mut self.closed);
        self.closed.drain(..self.closed.len().saturating_sub(CLOSED_MAX));
        if !self.store.private {
            self.store.save("closed.txt", &self.closed);
        }
    }

    /// Close several at once, which can be undone. The ones that are downloading stay.
    pub(super) fn close_many(&mut self, ids: Vec<u32>) {
        let ids: Vec<u32> = ids.into_iter().filter(|id| !self.downloads_in(*id)).collect();
        let places = self.before_slide(&ids);
        let stays = |t: &&Tab| !ids.contains(&t.id);
        let next = self.tabs[self.active..].iter().find(stays).or(self.tabs[..self.active].iter().rev().find(stays)).map(|t| t.id);
        let next = next.unwrap_or_else(|| self.add_tab(self.tabs.len(), Kind::Home, String::new()));
        self.select_id(next);
        let sites = self.tabs.iter().filter(|t| ids.contains(&t.id) && t.is_site() && !self.brief(t.jar)).count();
        for id in &ids {
            if let Some(i) = self.place(*id) {
                self.take_out(i);
                self.active -= (i < self.active) as usize;
            }
        }
        self.layout();
        self.start_slide(places);
        self.aim_again();
        if sites > 0 {
            self.save_closed();
            self.undo = Some(Undo::Tabs(sites.min(CLOSED_MAX)));
            self.say_with(format!("Closed {}.", many(ids.len(), "tab")), "Undo", Ev::Undo);
        }
    }

    pub(super) fn reopen(&mut self) {
        if let Some(rows) = several::closed_window(&mut self.closed) {
            self.save_closed();
            return self.between(Between::Open(New::Saved(rows)));
        }
        while self.closed.last().is_some_and(|e| self.brief(several::row_jar(e))) {
            self.closed.pop();
        }
        if let Some(e) = self.closed.pop() {
            let (jar, at) = boxes::jar_from(&e.place);
            let at = at.parse().unwrap_or(usize::MAX);
            let id = self.add_tab(at, Kind::Web, e.url);
            if let Some(t) = self.tab(id) {
                (t.title, t.jar) = (e.title, jar);
            }
            self.save_closed();
            self.select_id(id);
        }
    }

    pub(super) fn move_tab(&mut self, from: usize, to: usize) {
        let pins = self.pins();
        let (low, high) = if self.tabs[from].pinned { (0, pins) } else { (pins, self.tabs.len()) };
        let mut to = to.clamp(low, high - 1);
        let front = self.front().map_or(0, |t| t.id);
        let t = self.tabs.remove(from);
        let group = t.group;
        let near = |tabs: &[Tab], to: usize| (to.checked_sub(1).and_then(|i| tabs.get(i)).map_or(0, |t| t.group), tabs.get(to).map_or(0, |t| t.group));
        // a folded group is one thing to step over
        while let (a, b) = near(&self.tabs, to) && a == b && a != 0 && a != group && self.groups.iter().any(|g| g.id == a && g.folded) {
            to = if to >= from { to + 1 } else { to - 1 };
        }
        let (left, right) = near(&self.tabs, to);
        let alone = !self.tabs.iter().any(|t| t.group == group);
        self.tabs.insert(to, t);
        let t = &mut self.tabs[to];
        t.group = if t.pinned { 0 } else if left == right && left != 0 { left } else if alone || group == left || group == right { group } else { 0 };
        self.tidy_tabs(front);
    }

    /// Pinned tabs first, the tabs of a group together. `front` is the tab that stays in front.
    pub(super) fn tidy_tabs(&mut self, front: u32) {
        let mut rest = std::mem::take(&mut self.tabs);
        rest.sort_by_key(|t| !t.pinned);
        while !rest.is_empty() {
            let group = rest[0].group;
            let (same, other): (Vec<_>, Vec<_>) = if group == 0 {
                let other = rest.split_off(1);
                (rest, other)
            } else {
                rest.into_iter().partition(|t| t.group == group)
            };
            self.tabs.extend(same);
            rest = other;
        }
        self.groups.retain(|g| self.tabs.iter().any(|t| t.group == g.id));
        self.active = self.place(front).unwrap_or(0);
        self.layout();
    }

    /// The same for all chosen tabs. What makes no sense for several is done for the one.
    pub(super) fn tabs_do(&mut self, id: u32, what: TabDo) {
        let ids = self.marked(id);
        let front = self.front().map_or(0, |t| t.id);
        match what {
            TabDo::Close => return self.close_many(ids),
            TabDo::Out => return self.between(Between::Open(New::Tabs(ids))),
            TabDo::To(h) => return self.between(Between::Move(ids, HWND(h as _), usize::MAX)),
            TabDo::NewGroup => return ask(Ask::Text { label: "Name of the group".into(), text: String::new(), fits: |_| true, rule: "", then: Box::new(move |n| Ev::NewGroup(ids, n)) }),
            TabDo::Join(g) => {
                self.tabs.iter_mut().filter(|t| ids.contains(&t.id)).for_each(|t| (t.group, t.pinned) = (g, false));
                self.tidy_tabs(front);
            }
            TabDo::Pin => {
                let on = !self.tab(id).is_some_and(|t| t.pinned);
                self.tabs.iter_mut().filter(|t| ids.contains(&t.id)).for_each(|t| (t.group, t.pinned) = (0, on));
                self.tidy_tabs(front);
            }
            TabDo::Mute => {
                let on = !self.tab(id).is_some_and(|t| t.sound.muted());
                ids.iter().for_each(|id| self.change_sound(*id, |v| v.mute(on)));
            }
            TabDo::Copy => {
                let all: Vec<&str> = self.tabs.iter().filter(|t| ids.contains(&t.id) && t.is_site()).map(|t| t.url.as_str()).collect();
                self.handle(Ev::Copy(all.join("\r\n"), "Addresses copied"));
            }
            TabDo::Others => {
                self.close_many(self.tabs.iter().filter(|t| !ids.contains(&t.id) && !t.pinned).map(|t| t.id).collect());
            }
            TabDo::Reload | TabDo::Unload | TabDo::Later | TabDo::Leave => ids.into_iter().for_each(|id| self.tab_do(id, what)),
            _ => return self.tab_do(id, what),
        }
        self.picked.clear();
        self.repaint();
    }

    pub(super) fn tab_do(&mut self, id: u32, what: TabDo) {
        let Some(i) = self.place(id) else { return }; // it went away while its menu was open
        let (front, seen) = (self.front().map_or(0, |t| t.id), self.in_view(id));
        if what == TabDo::Side {
            return if self.unpair(id) { self.layout() } else { self.pair_up(front, id) };
        }
        let t = &mut self.tabs[i];
        match what {
            TabDo::NewNext => {
                let new = self.add_tab(i + 1, Kind::Home, String::new());
                self.select_id(new);
            }
            TabDo::Duplicate => {
                let (kind, url, trail, jar) = (t.kind, t.url.clone(), t.trail.clone(), t.jar);
                let new = self.add_tab(i + 1, kind, url);
                if let Some(t) = self.tab(new) {
                    (t.trail, t.jar) = (trail, jar);
                }
                self.select_id(new);
            }
            TabDo::Reload => match t.page() {
                Some(p) => drop(unsafe { p.wv.Reload() }),
                None => self.select(i),
            },
            TabDo::Pin => {
                (t.pinned, t.group) = (!t.pinned, 0);
                self.tidy_tabs(front);
            }
            TabDo::Mute => self.change_sound(id, Volume::toggle),
            TabDo::Unload if seen => self.say("This tab is open now.".into()),
            TabDo::Unload => {
                drop(t.drop_page());
                self.downs_died(Some(id));
                self.repaint();
            }
            TabDo::Awake => {
                let url = t.url.clone();
                let on = sites::with(|s| s.has(&url, sites::AWAKE));
                self.site_do(host(&url).into(), SiteDo::Word(sites::AWAKE, !on));
            }
            TabDo::Side => {} // done above
            TabDo::Copy => {
                let url = t.url.clone();
                self.handle(Ev::Copy(url, "Address copied"));
            }
            TabDo::Later => {
                let (url, title) = (t.url.clone(), t.label().to_string());
                self.handle(Ev::Later(url, title));
            }
            TabDo::NewGroup => {
                let name = host(&t.url).trim_start_matches("www.").to_string();
                ask(Ask::Text { label: "Name of the group".into(), text: name, fits: |_| true, rule: "", then: Box::new(move |n| Ev::NewGroup(vec![id], n)) });
            }
            TabDo::Join(g) => {
                t.group = g;
                self.tidy_tabs(front);
            }
            TabDo::Leave => {
                // behind the group, not in the middle of it
                let g = std::mem::take(&mut t.group);
                let t = self.tabs.remove(i);
                let at = self.tabs.iter().rposition(|t| t.group == g).map_or(i, |l| l + 1);
                self.tabs.insert(at, t);
                self.tidy_tabs(front);
            }
            TabDo::Close => self.close_tab(i),
            TabDo::Name => {
                let text = t.name.clone();
                ask(Ask::Text { label: "Name, note or emoji for this tab. Empty shows its title".into(), text, fits: |_| true, rule: "", then: Box::new(move |n| Ev::NameTab(id, n)) });
            }
            TabDo::Out => self.between(Between::Open(New::Tabs(vec![id]))),
            TabDo::To(h) => self.between(Between::Move(vec![id], HWND(h as _), usize::MAX)),
            TabDo::Others => {
                self.select(i);
                self.close_many(self.tabs.iter().filter(|t| t.id != id && !t.pinned).map(|t| t.id).collect());
            }
            TabDo::Right => self.close_many(self.tabs[i + 1..].iter().filter(|t| !t.pinned).map(|t| t.id).collect()),
        }
    }

    pub(super) fn new_group(&mut self, ids: Vec<u32>, name: String) {
        let g = next_id();
        let hue = (0..HUES.len()).find(|h| !self.groups.iter().any(|g| g.hue == *h)).unwrap_or(g as usize % HUES.len());
        self.tabs.iter_mut().filter(|t| ids.contains(&t.id)).for_each(|t| (t.group, t.pinned) = (g, false));
        self.groups.push(Group { id: g, name, hue, folded: false });
        self.picked.clear();
        let front = self.front().map_or(0, |t| t.id);
        self.tidy_tabs(front);
    }

    pub(super) fn group_do(&mut self, id: u32, what: GroupDo) {
        let Some(g) = self.groups.iter_mut().find(|g| g.id == id) else { return };
        let members: Vec<u32> = self.tabs.iter().filter(|t| t.group == id).map(|t| t.id).collect();
        match what {
            GroupDo::Fold => {
                g.folded = !g.folded;
                self.layout();
            }
            GroupDo::Colour(hue) => {
                g.hue = hue;
                self.repaint();
            }
            GroupDo::Rename => ask(Ask::Text { label: "Name of the group".into(), text: g.name.clone(), fits: |_| true, rule: "", then: Box::new(move |n| Ev::RenameGroup(id, n)) }),
            GroupDo::NewTab => {
                g.folded = false;
                let at = self.tabs.iter().rposition(|t| t.group == id).map_or(self.tabs.len(), |i| i + 1);
                let new = self.add_tab(at, Kind::Home, String::new());
                if let Some(t) = self.tab(new) {
                    t.group = id;
                }
                self.select_id(new);
            }
            GroupDo::Ungroup => {
                self.tabs.iter_mut().filter(|t| t.group == id).for_each(|t| t.group = 0);
                self.groups.retain(|g| g.id != id);
                self.layout();
            }
            GroupDo::Close => self.close_many(members),
            GroupDo::Keep => {
                let name = if g.name.trim().is_empty() { "Group".into() } else { g.name.clone() };
                let all: Vec<Entry> = self.tabs.iter().filter(|t| t.group == id && t.is_site()).map(|t| Entry { place: name.clone(), ..Entry::new(&t.url, t.label()) }).collect();
                if all.is_empty() {
                    return self.say("There is no website in this group.".into());
                }
                let kept = self.store.change_bookmarks(|list| {
                    list.retain(|b| b.place != name);
                    list.extend(all);
                });
                if kept.is_none() {
                    return;
                }
                self.marks_changed();
                self.close_many(members);
                self.say_with(format!("{name} is kept as a folder of bookmarks."), "Open again", Ev::OpenGroup(name));
            }
            GroupDo::Out => self.between(Between::Open(New::Tabs(members))),
        }
    }

    // ---- opening ----

    /// Save the page in front, which was put in Read later.
    pub(super) fn keep_copy(&self) {
        if let Some((t, p)) = self.front().and_then(|t| Some((t, t.page()?))).filter(|_| !self.store.private) {
            let _ = std::fs::create_dir_all(self.store.path("offline"));
            p.keep_copy(self.copy_file(&t.url));
        }
    }

    pub(super) fn open_at(&mut self, url: String, how: How) {
        if let Some(js) = url.strip_prefix("javascript:") {
            // only as a bookmark, which the user put there
            if let (true, Some(p), Some(js)) = (self.store.is_bookmarked(&url), self.live(), store::unescape(js, false)) {
                p.run(&js);
            }
            return;
        }
        let from = self.front().map_or(0, |t| t.id);
        match how {
            How::Here => self.open(url),
            How::Private if self.store.private => self.between(Between::Open(New::Open(url))),
            How::Private if url.starts_with("https://") || url.starts_with("http://") => self.start_program(&["--private", &url]),
            How::Private => {}
            How::Window => self.between(Between::Open(New::Open(url))),
            _ if self.bare => self.send_to_normal(Ev::OpenAt(url.clone(), How::Tab), New::Open(url)),
            How::Tab | How::Back | How::End | How::Side => {
                let want_jar = self.jar_for(&url).unwrap_or_else(|| self.tab(from).map_or(0, |t| t.jar));
                let scout = self.take_scout_for_tab(&url, want_jar);
                let mut id = self.add_from(from, url, how);
                let mut visited = false;
                if let Some(s) = scout {
                    visited = s.visited;
                    let new_id = s.id;
                    if let Some(t) = self.tab(id) {
                        t.view = s.view;
                        t.url = s.url;
                        t.title = s.title;
                        t.loading = s.loading;
                        t.can_back = s.can_back;
                        t.can_forward = s.can_forward;
                        t.zoom = s.zoom;
                        t.icon = s.icon;
                    }
                    self.rename_tab(id, new_id);
                    id = new_id;
                    self.fit_site(id);
                    self.apply_sound(id);
                }
                match how {
                    How::Back | How::End if self.on(Setting::Jump) => self.select_id(id),
                    How::Tab => self.select_id(id),
                    How::Side => self.pair_up(from, id),
                    _ => {
                        if self.tab(id).is_some_and(|t| matches!(t.view, View::None)) {
                            self.start_page(id, None);
                        }
                        self.layout();
                    }
                }
                if visited {
                    self.handle(Ev::Visited(id));
                }
            }
        }
    }

    pub(super) fn open(&mut self, url: String) {
        if self.take_ahead(&url) {
            return self.opened();
        }
        // a website that always opens in a container needs a page made for it
        let (now, fresh) = (self.tabs[self.active].jar, matches!(self.tabs[self.active].view, View::None));
        if let Some(jar) = self.jar_for(&url).filter(|j| *j != now) {
            if !fresh {
                let id = self.add_tab(self.active + 1, Kind::Web, url);
                self.settle_jar(id, jar);
                return self.select_id(id);
            }
            self.tabs[self.active].jar = jar;
        }
        let t = &mut self.tabs[self.active];
        t.leave(&url);
        t.kind = Kind::Web;
        t.url = url;
        let id = t.id;
        match &t.view {
            View::Live(p) => p.open(&t.url),
            View::Starting(_) => {} // opens `url` once it is up
            View::None => self.start_page(id, None),
        }
        self.opened();
    }

    fn opened(&mut self) {
        self.fill_list();
        self.show_address();
        self.window_title();
        self.layout();
        // leave the address bar even when there is no page to focus yet
        let _ = unsafe { SetFocus(Some(self.hwnd)) };
        self.focus_page();
    }

    /// A window without tabs can't show what its page opens, so another one does.
    pub(super) fn send_popup(&mut self, popup: Popup, how: How) {
        match self.neighbours().first() {
            Some((h, _)) => {
                // not by its opener, or it would come back here
                frames::push_to(*h, Ev::Adopt(popup, how));
                to_front(*h);
            }
            None => self.between(Between::Open(New::Popup(popup))),
        }
    }

    /// For what a page opens.
    pub(super) fn stays_behind(&self, how: How) -> bool {
        how != How::Tab && (self.on(Setting::Behind) || !self.on(Setting::Jump))
    }

    /// A tab for what a page in this window or another one opens.
    pub(super) fn adopt(&mut self, popup: Popup, how: How) {
        let from = popup.opener;
        // the page has no address until it is really there: before that its opener can write into it
        let id = self.add_from(from, String::new(), how);
        if let Some(t) = self.tab(id) {
            t.title = host(&popup.url).trim_start_matches("www.").to_string(); // it can take a while before the page has a name
            if popup.url.starts_with("http") {
                t.coming = popup.url.clone();
            }
            t.jar = popup.jar; // the engine only takes a page with the same cookies as its opener
        }
        self.start_page(id, Some(popup));
        if self.stays_behind(how) {
            self.repaint();
        } else {
            self.select_id(id);
        }
    }

    pub(super) fn open_list(&mut self, kind: Kind) {
        // an empty tab has nothing else to do
        let here = Some(self.active).filter(|i| self.tabs[*i].kind == Kind::Home && self.tabs[*i].trail.is_empty() && !self.tabs[*i].pinned);
        let i = self.tabs.iter().position(|t| t.kind == kind).or(here).unwrap_or_else(|| {
            let id = self.add_tab(self.new_place(), kind, String::new());
            self.place(id).unwrap_or(0)
        });
        if std::mem::replace(&mut self.tabs[i].kind, kind) != kind {
            self.tabs[i].section = 0;
        }
        let _ = unsafe { SetWindowTextW(self.find, w!("")) };
        self.select(i);
        let _ = unsafe { SetFocus(Some(if kind.hint().is_some() { self.find } else { self.list })) };
    }

    pub(super) fn arg_url(&self, arg: &str) -> Option<String> {
        // Windows would sign in to another PC for these, only to look whether the file is there
        let remote = arg.starts_with("\\\\") || arg.to_ascii_lowercase().starts_with("file:////");
        if remote { None } else if Path::new(arg).is_file() { Some(store::file_url(arg)) } else { resolve(arg, self.store.engine().1) }
    }

    /// From another program or the command line, so only ever a web address, a local file or a search.
    pub fn open_arg(&mut self, arg: &str) {
        if self.bare {
            return self.send_to_normal(Ev::OpenArg(arg.into()), New::Start(arg.into()));
        }
        let url = self.arg_url(arg);
        let first = self.tabs.is_empty();
        if first {
            self.restore_tabs();
            if url.is_none() && !self.tabs.is_empty() && self.on(Setting::Restore) {
                self.active = self.active.min(self.tabs.len() - 1);
                self.select(self.active);
            }
        }
        // only the pinned ones came back
        let empty = first && !self.on(Setting::Restore);
        let kind = if url.is_some() { Kind::Web } else { Kind::Home };
        if kind == Kind::Web || self.tabs.is_empty() || empty {
            let at = if self.on(Setting::OutNext) && !first { self.active + 1 } else { self.tabs.len() };
            let id = self.add_tab(at, kind, url.unwrap_or_default());
            self.select_id(id);
        }
        self.come_forward();
    }

    pub(super) fn come_forward(&self) {
        if self.parked {
            self.between(Between::Space(self.hwnd));
        } else if self.minimised() {
            let _ = unsafe { ShowWindow(self.hwnd, SW_RESTORE) };
        }
    }

    // ---- pages ----

    pub(super) fn start_page(&mut self, id: u32, popup: Option<Popup>) {
        if let Some(t) = self.tab(id) {
            t.view = View::Starting(popup);
            t.loading = true;
        }
        // after what is going on now: it takes a moment, and the tab is to be seen before that
        web::push_for(id, Ev::Launch(id));
    }

    /// Start the page for `id`, and the engine first if it isn't running.
    pub(super) fn launch(&mut self, id: u32) {
        let res = match web::engine() {
            Some(env) => web::create_page(&env, self.parent(id), id, self.store.private, self.jar_of(id)),
            None => {
                self.store.again("containers.txt");
                // or it would delete the cookies of all of them
                if !self.store.unread("containers.txt") {
                    boxes::tidy(&self.dir, &self.store.jars, self.store.private, self.on(Setting::ExitClear));
                }
                self.add_passwords();
                let text = |k: &str| self.store.text(k).to_string();
                let mut how = web::Engine { gpu: self.on(Setting::Gpu), extensions: self.on(Setting::RunExt), proxy: text("proxy"), language: text("language") };
                // private and normal windows share the engine's folder, and it refuses to start there twice in different ways
                let now = self.dir.join("engine.txt");
                if self.other_kind_runs() {
                    how = web::Engine::read(&std::fs::read_to_string(&now).unwrap_or_default());
                } else {
                    store::write_file(&now, &how.line());
                }
                web::create_env(&self.dir, how)
            }
        };
        if let Err(e) = res {
            self.engine_error(id, &e);
        }
    }

    /// Private windows while this one is normal, or the other way round. They are a program of their own on the same engine.
    pub(super) fn other_kind_runs(&self) -> bool {
        unsafe { FindWindowW(&crate::class_name(&self.dir, !self.store.private), None) }.is_ok()
    }

    fn jar_of(&self, id: u32) -> u8 {
        if id == self.engine.id {
            0
        } else if is_panel(id) {
            self.panel_jar
        } else if let Some(s) = self.scout.as_ref().filter(|s| s.id == id) {
            s.jar
        } else {
            self.tabs.iter().find(|t| t.id == id).map_or(0, |t| t.jar)
        }
    }

    fn parent(&self, id: u32) -> HWND {
        if is_panel(id) { self.panel_box } else { self.hwnd }
    }

    pub(super) fn env_ready(&mut self, res: Result<ICoreWebView2Environment>) {
        let mut waiting: Vec<u32> = self.tabs.iter().filter(|t| matches!(t.view, View::Starting(_))).map(|t| t.id).collect();
        if matches!(self.panel, View::Starting(_)) {
            waiting.push(self.panel_id);
        }
        if matches!(self.engine.view, View::Starting(_)) {
            waiting.push(self.engine.id);
        }
        if let Some(s) = self.scout.as_ref().filter(|s| matches!(s.view, View::Starting(_))) {
            waiting.push(s.id);
        }
        match res {
            Ok(env) => {
                self.engine_fault.clear();
                for id in waiting {
                    if let Err(e) = web::create_page(&env, self.parent(id), id, self.store.private, self.jar_of(id)) {
                        self.engine_error(id, &e);
                    }
                }
                self.clear_leftovers();
            }
            Err(e) => waiting.into_iter().for_each(|id| self.engine_error(id, &e)),
        }
    }

    fn engine_error(&mut self, id: u32, e: &Error) {
        self.engine_fault = format!("WebView2: {} ({:08x})", e.message(), e.code().0);
        if id == self.engine.id {
            self.engine_failed();
        } else if is_panel(id) {
            self.panel = View::None;
            self.jobs.clear();
            tell("The page engine didn't start. Close other programs and try again.".into());
        } else if self.scout.as_ref().is_some_and(|s| s.id == id) {
            self.drop_scout();
            return;
        }
        let popup = self.tab(id).and_then(Tab::drop_page);
        if let Some(popup) = popup.filter(|p| self.is_live(p.opener)) {
            popup.finish(None);
        }
        self.fill_list();
        self.layout();
    }

    pub(super) fn page_ready(&mut self, id: u32, res: Result<Page>) {
        let page = match res {
            Ok(p) if web::engine().is_none() => return p.close(), // of the engine that is leaving
            Ok(p) => p,
            Err(_) if web::engine().is_none() => return,
            Err(e) => return self.engine_error(id, &e),
        };
        if id == self.engine.id {
            self.engine.view = View::Live(page);
            return self.engine_next();
        }
        if is_panel(id) {
            if id != self.panel_id {
                return page.close(); // its window is gone
            }
            self.panel = View::Live(page);
            return self.next_job();
        }
        if let Some(url) = self.scout.as_ref().filter(|s| s.id == id && matches!(s.view, View::Starting(_))).map(|s| s.url.clone()) {
            let _ = unsafe { page.ctrl.SetParentWindow(self.hwnd) };
            let zoom = self.wanted_zoom(&url) as f64 / 100.;
            if (zoom - 1.).abs() > 0.004 {
                page.zoom(zoom);
            }
            page.set_sound(1., 0, true);
            page.backdrop_for(&url);
            page.show(self.scout_rect());
            page.open(&url);
            if let Some(s) = self.scout.as_mut().filter(|s| s.id == id) {
                s.zoom = zoom;
                s.view = View::Live(page);
            }
            return;
        }
        // the tab can have moved while its page was starting
        let _ = unsafe { page.ctrl.SetParentWindow(self.hwnd) };
        let size = ZOOMS[self.store.settings.get(Setting::Zoom).min(ZOOMS.len() - 1)];
        // it can also be given up while its page was starting
        let Some(t) = self.tab(id).filter(|t| matches!(t.view, View::Starting(_))) else { return page.close() };
        if size != 1. {
            page.zoom(size);
        }
        t.zoom = size;
        let (view, url) = (std::mem::replace(&mut t.view, View::Live(page)), t.source());
        self.fit_site(id); // before anything can play
        if self.is_ahead(id) {
            self.apply_sound(id);
        }
        let Some(page) = self.tabs.iter().find(|t| t.id == id).and_then(Tab::page) else { return };
        page.backdrop_for(if let View::Starting(Some(popup)) = &view { &popup.url } else { &url });
        match view {
            View::Starting(Some(popup)) if self.is_live(popup.opener) => {
                page.prepare_dark(&popup.url);
                popup.finish(Some(page));
                page.watch();
            }
            // its opener is gone. Only a website may be opened for another page
            View::Starting(Some(popup)) if popup.url.starts_with("https://") || popup.url.starts_with("http://") => page.open(&popup.url),
            View::Starting(Some(_)) => {}
            _ if url.is_empty() && self.is_ahead(id) => {}
            _ => page.open(&url),
        }
        self.layout();
        if self.is_active(id) && !self.is_ahead(id) && self.focus.is_none() && unsafe { GetFocus() } != self.edit {
            self.focus_page();
        }
    }

    // ---- the panel, and extensions ----

    /// The extension the open page is about, when that page is in the Chrome Web Store.
    pub(super) fn store_id(&self) -> Option<&str> {
        self.front().and_then(|t| ext::store_id(&t.url))
    }

    /// Do something that takes a running page, whichever it is.
    pub(super) fn with_page(&mut self, f: impl FnOnce(&Page) + 'static) {
        self.in_jar(0, f);
    }

    /// The same with a page of this container, which has its own cookies and permissions.
    pub(super) fn in_jar(&mut self, jar: u8, f: impl FnOnce(&Page) + 'static) {
        let fits = |t: &&Tab| t.jar == jar && t.page().is_some();
        match self.front().filter(fits).or_else(|| self.tabs.iter().find(fits)).and_then(|t| t.page()) {
            Some(p) => f(p),
            None => self.job_in(jar, Job::Run(Box::new(f))),
        }
    }

    pub(super) fn panel_job(&mut self, job: Job) {
        self.job_in(0, job);
    }

    fn job_in(&mut self, jar: u8, job: Job) {
        self.jobs.push((jar, job));
        if matches!(self.panel, View::None) {
            self.start_panel();
        }
    }

    /// For the first job.
    fn start_panel(&mut self) {
        let Some(job) = self.jobs.first() else { return };
        self.panel_jar = job.0;
        self.panel = View::Starting(None);
        self.launch(self.panel_id);
    }

    fn next_job(&mut self) {
        let View::Live(page) = &self.panel else { return };
        if self.jobs.first().is_none_or(|j| j.0 != self.panel_jar) {
            return self.close_panel();
        }
        match self.jobs.remove(0).1 {
            Job::Add(dir) => page.add_extension(dir),
            Job::Remove(id) => page.remove_extension(id),
            Job::Enable(id, on) => page.enable_extension(id, on),
            Job::Run(f) => {
                f(page);
                self.running = true;
            }
            Job::Show(id, url) => {
                page.open_popup(&url, self.front().map_or("", |t| &t.url));
                (self.panel_shown, self.panel_of) = (true, Some(id));
                // small, or what is as high as the window would keep it large
                (self.panel_fit, self.panel_waits) = ([self.px(25), 0, 0], true);
                self.place_panel();
                self.focus_page();
                unsafe { SetTimer(Some(self.hwnd), TIMER_PANEL, 1000, None) };
                self.repaint();
            }
        }
    }

    /// Put the pop-up under its icon, as large as it wants to be and there is room for; at most what Chrome allows.
    pub(super) fn place_panel(&self) {
        let (true, View::Live(page)) = (self.panel_shown, &self.panel) else { return };
        let (all, p) = (self.client(), |v| self.px(v));
        let top = self.strip_h() + self.bar_h() + p(2);
        let most = [(all.right - p(16)).clamp(0, p(800)), (all.bottom - p(8) - top).clamp(0, p(600))];
        let [w, h, bar] = self.panel_fit;
        // what is cut off gets a scrollbar, which takes from the other side
        let size = |v: i32, other: i32, i: usize| (v + if other > most[1 - i] { bar } else { 0 }).max(p(25)).min(most[i]);
        let (w, h) = (size(w, h, 0), size(h, w, 1));
        // under its icon, or the button of the list it was chosen in
        let icon = self.store.pins.iter().position(|x| self.panel_of.as_ref() == Some(x)).and_then(|i| self.rect_of(Part::Pinned(i)));
        let right = icon.or(self.rect_of(Part::Extensions)).map_or(all.right, |r| r.right).min(all.right - p(8)).max(w + p(8));
        let left = if self.panel_waits { -w - p(8) } else { right - w };
        let _ = unsafe { SetWindowPos(self.panel_box, Some(HWND_TOP), left, top, w, h, SWP_SHOWWINDOW | SWP_NOACTIVATE) };
        page.show(Some(RECT { left: 0, top: 0, right: w, bottom: h }));
    }

    /// The pop-up said what it wants to be.
    pub(super) fn panel_fits(&mut self, of: &str, fit: [i32; 3]) {
        if !self.panel_shown || self.panel_of.as_deref() != Some(of) {
            return; // of one that is closed
        }
        let least = self.px(25);
        // it can look different at its real width, so that comes first, and the height it has then
        if self.panel_waits && fit[0].max(least) != self.panel_fit[0].max(least) {
            self.panel_fit = [fit[0], 0, 0];
            return self.place_panel();
        }
        self.panel_fit = fit;
        self.reveal_panel();
    }

    /// No size came: the page takes long, or its scripts don't run.
    pub(super) fn panel_late(&mut self) {
        if self.panel_waits {
            self.panel_fit = [self.px(400), self.px(600), 0];
        }
        self.reveal_panel();
    }

    fn reveal_panel(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_PANEL) };
        self.panel_waits = false;
        self.place_panel();
    }

    /// Done with the current job. Starts over when there is more to do.
    pub(super) fn close_panel(&mut self) {
        if let View::Live(p) = std::mem::replace(&mut self.panel, View::None) {
            p.close();
        }
        (self.panel_shown, self.panel_waits, self.running) = (false, false, false);
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_PANEL) };
        if self.panel_of.take().is_some() {
            self.repaint();
        }
        let _ = unsafe { ShowWindow(self.panel_box, SW_HIDE) };
        self.start_panel();
    }

    /// The answer to a `Job::Run` has come.
    pub(super) fn job_done(&mut self) {
        if self.running {
            self.close_panel();
        }
    }

    /// Ask before an extension gets in, showing what it wants to be able to do.
    pub(super) fn review_offer(&mut self, offer: std::result::Result<ext::Offer, String>) {
        match offer {
            Err(e) => tell(e),
            Ok(o) => {
                let own = ext::home(&self.dir);
                let fresh = o.dir.extension().is_some_and(|e| e == "new") && o.dir.parent() == Some(&own);
                if o.dir.starts_with(&own) && !fresh {
                    return tell("That is a copy Aqualite made itself. Choose the folder you unpacked.".into());
                }
                ask(Ask::Confirm {
                    main: format!("Add {}?", o.name), more: format!("It will be able to:\n{}", o.wants), yes: "Add", no: "Cancel",
                    then: Ev::AddExtension(o.dir.clone()), other: Some(Ev::DiscardOffer(o.dir)),
                });
            }
        }
    }

    /// Look for newer versions of the extensions that came from a store.
    pub(super) fn update_extensions(&mut self, asked: bool) {
        let own = ext::home(&self.dir);
        let ids: Vec<String> = self.store.extensions.iter().filter(|e| e.dir.parent() == Some(&own)).filter_map(|e| Some(e.dir.file_name()?.to_string_lossy().into_owned())).collect();
        if asked {
            self.say(if ids.is_empty() { "Only extensions from a store can be updated." } else { "Looking for newer versions." }.into());
        }
        if !ids.is_empty() && !self.store.private {
            let dir = self.dir.clone();
            crate::in_background(self.hwnd, move || Some(News::Extensions(ext::updates(&dir, ids, &web::engine_version()), asked)));
        }
    }

    pub(super) fn extensions_found(&mut self, found: Vec<(ext::Offer, bool)>, asked: bool) {
        if found.is_empty() && asked {
            self.say("All extensions are up to date.".into());
        }
        for (offer, same) in found {
            if same {
                self.add_extension(offer.dir);
            } else if asked {
                self.review_offer(Ok(offer));
            } else {
                // it wants more than the user said yes to
                self.say_with(format!("The new version of {} wants to do more.", offer.name), "Look", Ev::Offer(Ok(offer)));
            }
        }
    }

    pub(super) fn add_extension(&mut self, mut dir: PathBuf) {
        // A fresh download is `<store id>.new` and takes the place of the copy that is there now.
        // WebView2 names an extension after its folder, so a newer version keeps its settings.
        if dir.starts_with(ext::home(&self.dir)) {
            let (target, old) = (dir.with_extension(""), dir.with_extension("old"));
            let _ = std::fs::remove_dir_all(&old);
            let had = std::fs::rename(&target, &old).is_ok();
            if std::fs::rename(&dir, &target).is_err() {
                if had {
                    let _ = std::fs::rename(&old, &target);
                }
                return tell("The extension could not be added. Restart Aqualite and try again.".into());
            }
            let _ = std::fs::remove_dir_all(&old);
            dir = target;
        }
        self.panel_job(Job::Add(dir));
    }

    /// Delete an extension's files, but only a copy we made ourselves.
    pub(super) fn delete_copy(&self, dir: &Path) {
        if dir.parent() == Some(&ext::home(&self.dir)) {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    // ---- putting tabs to sleep ----

    /// Background tabs are paused after a while, and unloaded completely some time later,
    /// unless they are playing sound, downloading or hold something the user typed.
    ///
    /// A page that the engine doesn't want to pause is in use, for a call for example, so that isn't unloaded either.
    pub(super) fn sleep_idle_tabs(&mut self) {
        let game = self.on(Setting::Game) && system::playing_game();
        let (after, close) = (if game { Duration::ZERO } else { self.sleep_after }, self.close_after);
        let shown: Vec<u32> = self.beside().iter().copied().chain(self.front().map(|t| t.id)).chain(self.docked()).collect();
        let away = game || self.parked || self.minimised() && self.on(Setting::Minimised);
        let busy: Vec<u32> = self.busy_tabs();
        let mut dropped = false;
        for t in &mut self.tabs {
            let (idle, front) = (t.last_used.elapsed(), shown.contains(&t.id));
            let Some(p) = t.page() else { continue };
            if t.player {
                continue; // runs until the channel goes offline, also through silent moments
            }
            if t.waiting && !front && idle >= after && !p.playing() {
                t.drop_page(); // an offline channel has nothing to keep
                dropped = true;
                continue;
            }
            if front && !away || idle < after || (t.loading && t.title.is_empty()) || busy.contains(&t.id) || sites::with(|s| s.has(&t.url, sites::AWAKE)) {
                continue;
            }
            if p.playing() {
                t.last_used = Instant::now();
            } else if !t.suspended {
                if t.typed == Typed::Fields {
                    p.check_unsaved(t.id);
                } else {
                    p.check_scroll(t.id);
                }
            } else if idle > close && !t.unsaved && !front {
                t.drop_page();
                dropped = true;
            }
        }
        if dropped && self.on(Setting::Trim) {
            system::trim_self();
        }
        self.repaint();
    }

    pub(super) fn minimised(&self) -> bool {
        self.parked || unsafe { IsIconic(self.hwnd) }.as_bool()
    }

    // ---- waiting for Twitch channels ----

    /// Once a minute, check the channels in tabs nobody is looking at.
    pub(super) fn look_for_streams(&mut self) {
        // the timer runs every 20 seconds, never quite on time
        if self.channels_checked.is_some_and(|t| t.elapsed() < Duration::from_secs(50)) {
            return;
        }
        let mut names: Vec<_> = self.tabs.iter()
            .filter(|t| !self.in_view(t.id) && t.kind == Kind::Web && (t.player || !t.page().is_some_and(Page::playing)))
            .filter_map(|t| twitch::channel(&t.url)).collect();
        names.sort();
        names.dedup();
        if !names.is_empty() {
            self.channels_checked = Some(Instant::now());
            check_channels(names);
        }
    }

    /// Start the sound of a channel that went live. One that was live all along stays silent: the
    /// user has seen that one, and may have paused it.
    pub(super) fn channels_checked(&mut self, found: Vec<(String, bool)>) {
        let seen: Vec<bool> = self.tabs.iter().map(|t| self.in_view(t.id)).collect();
        let is = |t: &Tab, live| twitch::channel(&t.url).is_some_and(|c| found.contains(&(c, live)));
        for (i, t) in self.tabs.iter_mut().enumerate().filter(|(_, t)| t.player && is(t, false)) {
            // the stream is over: go back to waiting for the next one
            t.title = twitch::channel(&t.url).unwrap_or_default();
            if i != self.active {
                t.drop_page();
            } else if let Some(p) = t.page() {
                p.open(&t.url);
                t.player = false;
            }
        }
        let mut busy = self.tabs.iter().any(|t| t.player);
        let mut start = None;
        for (i, t) in self.tabs.iter_mut().enumerate().filter(|(i, t)| !seen[*i] && t.kind == Kind::Web && !t.player) {
            let Some(name) = twitch::channel(&t.url) else { continue };
            match found.iter().find(|f| f.0 == name) {
                Some((_, false)) => {
                    if let (false, Some(p)) = (t.waiting, t.page()) {
                        p.ask_volume(t.id);
                    }
                    t.waiting = true;
                }
                Some((_, true)) if t.waiting => {
                    t.title = format!("\u{25CF} Live: {name}");
                    // one at a time: two streams through each other are no use to anyone
                    if !std::mem::replace(&mut busy, true) {
                        (t.player, t.suspended, t.last_used) = (true, false, Instant::now());
                        start = Some(i);
                    }
                }
                _ => {}
            }
        }
        if let Some(i) = start {
            self.layout(); // a frozen page has to be woken before it can go anywhere
            let t = &self.tabs[i];
            match &t.view {
                View::Live(p) => p.open(&t.source()),
                View::Starting(_) => {}
                View::None => self.start_page(t.id, None),
            }
        }
        self.repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_are_read_back() {
        let g = group_from("group|3|1|7|News | more").unwrap();
        assert_eq!((g.hue, g.folded, g.id, g.name.as_str()), (3, true, 7, "News | more"));
        assert!(group_from("pin").is_none() && group_from("").is_none() && group_from("group|x|1|7|a").is_none());
    }
}
