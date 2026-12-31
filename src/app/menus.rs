//! What is in every menu. `popup.rs` shows them.
use super::{icons::Icon, pages::{Act, Gone}, *};
use crate::settings::{Control, TIMES};

pub enum Item {
    Do(Ev, String),
    /// With a check mark, or room for one.
    Tick(Ev, String, bool),
    /// Grey: can't be done now, or only says something.
    Off(String),
    Line,
    More(String, Vec<Item>),
    /// One of the others with a picture before it.
    Pic(HBITMAP, Box<Item>),
    /// The same with an icon. A `Do` has the one of what it does anyway.
    With(Icon, Box<Item>),
    /// Smaller, the percentage, larger and full screen in one row. `None` when there is no page.
    Zoom(Option<i32>),
}
use Item::{Do, Line, More, Off, Pic, Tick, With, Zoom};

pub struct Menu {
    pub items: Vec<Item>,
    pub at: POINT,
    /// `at` is its right corner, not its left one.
    pub right: bool,
    /// What it hangs under: a click there while it is open only closes it.
    pub under: Option<Under>,
}

#[derive(Clone, Copy)]
pub enum Under {
    Part(Part),
    /// This much of the list of our own pages.
    Row(RECT),
    /// This much of another window of ours.
    Child(HWND, RECT),
}

pub(super) fn act(a: Action, name: impl Into<String>) -> Item {
    Do(Ev::Do(a), name.into())
}

fn with(icon: Icon, item: Item) -> Item {
    With(icon, item.into())
}

fn more(icon: Icon, name: impl Into<String>, items: Vec<Item>) -> Item {
    with(icon, More(name.into(), items))
}

/// Something that can't be done now, with the icon it always has.
pub(super) fn unable(ev: Ev, name: String) -> Item {
    match icon_of(&ev) {
        Some(i) => with(i, Off(name)),
        None => Off(name),
    }
}

/// The icon of what an item does.
pub(super) fn icon_of(ev: &Ev) -> Option<Icon> {
    use icons::*;
    Some(match ev {
        Ev::Do(a) => return icon_for(*a),
        Ev::OpenAt(_, How::Here) | Ev::DockSite(_) => GLOBE,
        Ev::OpenAt(_, How::Tab | How::Back) | Ev::NewIn(_) | Ev::AskOpenAll(_) => NEW_TAB,
        Ev::OpenAt(_, How::Window) => NEW_WINDOW,
        Ev::OpenAt(_, How::Private) => EYE_OFF,
        Ev::OpenAt(_, How::Side) => SPLIT,
        Ev::Beside(..) => PEOPLE,
        Ev::OpenGroup(_) => TABS,
        Ev::OpenFolder(_) | Ev::AskFolder(_) => FOLDER,
        Ev::AskBookmark(..) | Ev::AskTag(_) | Ev::AskNote(_) | Ev::AskKey(_) | Ev::AskRenameFolder(_) | Ev::AskLook(_) => PENCIL,
        Ev::AskJar(0) => PERSON,
        Ev::AskJar(_) => PENCIL,
        Ev::AskJarGone(_) | Ev::RemoveBookmark(_) | Ev::RemoveFolder(_) | Ev::ForgetSite(_) | Ev::Site(_, SiteDo::AskForget) => TRASH,
        Ev::Copy(..) => COPY,
        Ev::Later(..) => BOOKMARK,
        Ev::SearchFor(_) | Ev::SearchMenu(_) => SEARCH,
        Ev::TranslateText(_) => TRANSLATE,
        Ev::Note(..) => NOTE,
        Ev::Wallpaper(_) => PICTURE,
        Ev::MarkRead(..) => CHECK,
        Ev::MoveMark(_, by) => if *by < 0 { UP } else { DOWN },
        Ev::SortMarks(_) => SORT,
        Ev::OpenExtension(_) => PUZZLE,
        Ev::PinExtension(_, on) => if *on { PIN } else { PIN_OFF },
        Ev::SwitchExtension(_, on) => if *on { EYE } else { EYE_OFF },
        Ev::ExtensionOptions(_) => SLIDERS,
        Ev::AskRemoveExtension(_) => TRASH,
        Ev::FindSetting(_) => GEAR,
        Ev::Lend(..) => CLOCK,
        Ev::HideButton(_) => EYE_OFF,
        Ev::Site(_, SiteDo::Shortcut) | Ev::ProfileLink => OUT,
        Ev::Site(_, SiteDo::Unhide) | Ev::SetKey(_, Some(_)) => CLOSE,
        Ev::SetKey(..) => UNDO,
        Ev::DownloadDo(_, what) => match what {
            DownDo::Open | DownDo::Always => OUT,
            DownDo::Show => FOLDER,
            DownDo::Copy => COPY,
            DownDo::Again => RELOAD,
            DownDo::Clean | DownDo::Remove | DownDo::Bin => TRASH,
            DownDo::Cancel => CLOSE,
            DownDo::Press => return None,
        },
        Ev::Between(Between::CloseSpace) => CLOSE,
        _ => return None,
    })
}

fn icon_for(a: Action) -> Option<Icon> {
    use {Action as A, icons::*};
    Some(match a {
        A::NewTab | A::FleetingTab | A::On(_, TabDo::NewNext) | A::OnGroup(_, GroupDo::NewTab) => NEW_TAB,
        A::NewWindow | A::NormalWindow | A::On(_, TabDo::Out) | A::OnGroup(_, GroupDo::Out) => NEW_WINDOW,
        A::PrivateWindow => EYE_OFF,
        A::Reopen => UNDO,
        A::Star | A::Later | A::StarAll | A::Bookmarks | A::ToggleBar | A::On(_, TabDo::Later) | A::OnGroup(_, GroupDo::Keep) => BOOKMARK,
        A::KeepCopy | A::Downloads | A::SavePage | A::SavePdf => DOWNLOAD,
        A::History => CLOCK,
        A::Notes => NOTE,
        A::Find | A::SearchHere => SEARCH,
        A::Print => PRINTER,
        A::Shot | A::ShotPart | A::ShotFull => CAMERA,
        A::ReadPart => COPY,
        A::PickColour | A::NameWindow | A::SetHome | A::On(_, TabDo::Name) | A::OnGroup(_, GroupDo::Rename) => PENCIL,
        A::Reader => READER,
        A::ReadAloud | A::On(_, TabDo::Mute) => SPEAKER,
        A::MuteAll => MUTED,
        A::Translate => TRANSLATE,
        A::Pip => WINDOW,
        A::PlayPause => PLAY,
        A::Seek(n) if n < 0 => BACK,
        A::Seek(_) => FORWARD,
        A::Speed(n) => if n > 0 { UP } else { DOWN },
        A::CopyClean | A::CopyTitled | A::On(_, TabDo::Copy) => LINK,
        A::CopyAll | A::On(_, TabDo::Duplicate) => COPY,
        A::Share => SHARE,
        A::Qr => QR,
        A::Follow => BELL,
        A::DarkPage | A::DarkAll => MOON,
        A::AllowCopy => CHECK,
        A::Unstick | A::HidePart => EYE_OFF,
        A::HardReload | A::Reload | A::ReloadAll | A::On(_, TabDo::Reload) => RELOAD,
        A::Archive => CLOCK,
        A::PageInfo => INFO,
        A::Certificate => LOCK,
        A::FullScreen => FULL,
        A::ZoomIn | A::ZoomReset => ZOOM,
        A::ZoomOut => MINUS,
        A::SideBySide | A::SwapSides | A::Stack | A::On(_, TabDo::Side) => SPLIT,
        A::Dock => SIDE,
        A::SortTabs => SORT,
        A::CloseSame | A::CloseWindow | A::Quit | A::On(_, TabDo::Close | TabDo::Others | TabDo::Right | TabDo::Leave) | A::OnGroup(_, GroupDo::Close | GroupDo::Ungroup) => CLOSE,
        A::Unload | A::Memory | A::EngineTasks | A::On(_, TabDo::Unload) => CHIP,
        A::Gather | A::On(_, TabDo::NewGroup) => TABS,
        A::OnGroup(_, GroupDo::Fold) => DOWN,
        A::On(_, TabDo::Pin) => PIN,
        A::NewSpace | A::NextSpace => LAYERS,
        A::NewJar => PERSON,
        A::NewProfile => PEOPLE,
        A::DevTools | A::Source => CODE,
        A::ManageExtensions | A::AddFromStore => PUZZLE,
        A::Settings | A::ShowButtons | A::Permissions => GEAR,
        A::ClearData | A::DeleteRow => TRASH,
        A::Check => SAFE,
        A::Palette => COMMAND,
        A::Help => HELP,
        A::Home => HOME,
        A::Back => BACK,
        A::Forward => FORWARD,
        A::OpenFolder | A::ImportFile | A::ImportPasswords => FOLDER,
        _ => return None,
    })
}

/// The icon of one of the engine's items, by the name it has in there.
pub fn engine_icon(name: &str) -> Option<Icon> {
    use icons::*;
    Some(match name {
        "back" => BACK,
        "forward" => FORWARD,
        "reload" => RELOAD,
        "saveAs" | "saveLinkAs" | "saveImageAs" | "saveMediaAs" | "saveFrameAs" => DOWNLOAD,
        "print" => PRINTER,
        "undo" => UNDO,
        "redo" => REDO,
        "selectAll" => TEXT,
        "emoji" => SMILE,
        "moreTools" => DOTS,
        "cut" => CUT,
        "copy" | "copyImage" => COPY,
        "paste" | "pasteAndMatchStyle" => PASTE,
        "copyLinkLocation" | "copyImageLocation" | "copyMediaLocation" | "copyLinkToHighlight" | "copyVideoFrame" => LINK,
        "openLinkInNewTab" => NEW_TAB,
        "inspectElement" | "viewSource" => CODE,
        "magnifyImage" => ZOOM,
        _ => return None,
    })
}

/// Lines only between items: some were left out.
pub(super) fn tidy(items: Vec<Item>) -> Vec<Item> {
    let mut out: Vec<Item> = vec![];
    for i in items {
        if !matches!(i, Line) || out.last().is_some_and(|l| !matches!(l, Line)) {
            out.push(i);
        }
    }
    if matches!(out.last(), Some(Line)) {
        out.pop();
    }
    out
}

impl App {
    /// A command by its own name, or another, with its key.
    fn cmd_as(&self, a: Action, name: &str) -> Item {
        let key = command(a).map_or("", |c| c.key());
        let text = if key.is_empty() { name.to_string() } else { format!("{name}\t{key}") };
        if self.obstacle(a).is_some() { unable(Ev::Do(a), text) } else { act(a, text) }
    }

    pub(super) fn cmd(&self, a: Action) -> Item {
        if a == Action::Translate && self.front().is_some_and(|t| t.live.as_ref().is_some_and(|l| l.wanted())) {
            return self.cmd_as(a, "Show original page");
        }
        self.cmd_as(a, command(a).map_or("", |c| c.name))
    }

    /// Under a part of the window.
    pub(super) fn menu_under(&mut self, part: Part, right: bool, items: Vec<Item>) {
        let Some(r) = self.rect_of(part) else { return self.menu_at_mouse(items) };
        let mut at = POINT { x: if right { r.right } else { r.left }, y: r.bottom };
        let _ = unsafe { ClientToScreen(self.hwnd, &mut at) };
        // on other parts, such as a tab, a click does something else and still has to
        let under = Some(part).filter(|p| matches!(p, Part::Menu | Part::Shield | Part::Site | Part::Space | Part::Folder(_) | Part::MoreMarks)).map(Under::Part);
        self.show_menu(Menu { items, at, right, under });
    }

    pub(super) fn menu_at_mouse(&mut self, items: Vec<Item>) {
        let mut at = POINT::default();
        let _ = unsafe { GetCursorPos(&mut at) };
        self.show_menu(Menu { items, at, right: false, under: None });
    }

    /// Where a click on this row opens its menu.
    fn row_opens(&self, i: usize) -> Option<Under> {
        let (row, r) = (self.rows.get(i)?, self.row_rect(i));
        if row.opens_menu() || matches!(row.act, Act::Site(_)) { Some(Under::Row(r)) } else { row.more.then(|| Under::Row(RECT { left: r.right - self.px(40), ..r })) }
    }

    /// Under the button at the end of the chosen row.
    pub(super) fn menu_at_row(&mut self, items: Vec<Item>) {
        let Some(i) = self.selected_row().filter(|_| self.shows_list()) else { return self.menu_at_mouse(items) };
        let r = self.row_rect(i);
        let mut at = POINT { x: r.right - self.px(12), y: r.bottom - self.px(4) };
        let _ = unsafe { ClientToScreen(self.list, &mut at) };
        self.show_menu(Menu { items, at, right: true, under: self.row_opens(i) });
    }

    pub(super) fn main_menu(&mut self) {
        if self.bare {
            let c = |a| self.cmd(a);
            let url = self.front().map_or(String::new(), |t| t.url.clone());
            let m = vec![
                c(Action::Forward), c(Action::Find), c(Action::Print), c(Action::CopyClean), Do(Ev::OpenAt(url, How::Tab), "Open as a tab".into()), Line,
                Zoom(self.zoom_now()), Line, Tick(Ev::Do(Action::OnTop), "Keep window on top".into(), self.on_top), Tick(Ev::Do(Action::Glass), "See-through window".into(), self.glass), Line,
                c(Action::NewWindow), c(Action::Settings), c(Action::CloseWindow),
            ];
            return self.menu_under(Part::Menu, true, m);
        }
        let later = self.store.bookmarks.iter().filter(|b| b.place == LATER && b.time == 0).count();
        let marked = self.front().is_some_and(|t| self.store.is_bookmarked(&t.url));
        let c = |a| self.cmd(a);
        let mut m = vec![];
        if let Some(v) = &self.update {
            m.extend([with(icons::RELOAD, act(Action::Quit, format!("Close Aqualite. The next start opens {v}"))), Line]);
        }
        if web::NEWER.get() {
            m.extend([with(icons::RELOAD, act(Action::NewEngine, "Restart pages with the newer engine")), Line]);
        }
        m.extend([c(Action::NewTab), c(Action::NewWindow), c(Action::PrivateWindow), if self.store.private { act(Action::NormalWindow, "New normal window") } else { c(Action::Reopen) }, Line]);
        // what a narrow toolbar has no room for and isn't further down
        let gone = |part| self.wants(part) && self.rect_of(part).is_none();
        let web = self.front().is_some_and(|t| t.kind == Kind::Web);
        if self.bars() {
            m.extend((web && gone(Part::Forward)).then(|| c(Action::Forward)));
            m.extend((self.on(Setting::HomeButton) && gone(Part::Home)).then(|| c(Action::Home)));
            m.extend(gone(Part::Extensions).then(|| with(icons::PUZZLE, act(Action::Extensions, "Extensions"))));
            m.extend((web && gone(Part::Shield)).then(|| with(icons::SAFE, act(Action::ShieldMenu, "Ad blocking"))));
            m.extend((self.tabs.iter().any(|t| t.kind == Kind::Web) && gone(Part::Sound)).then(|| with(icons::SPEAKER, Do(Ev::Sound(volume::Input::Open), "Volume".into()))));
            m.extend((web && gone(Part::Dark)).then(|| with(icons::MOON, act(Action::DarkMenu, "Lighting"))));
            m.push(Line);
        }
        m.push(more(icons::BOOKMARK, "Bookmarks", vec![
            if marked { self.cmd_as(Action::Star, "Remove bookmark") } else { c(Action::Star) }, c(Action::Later), c(Action::KeepCopy), c(Action::StarAll), Line,
            Do(Ev::OpenFolder(LATER.into()), format!("Read later ({later})")), self.cmd_as(Action::Bookmarks, "All bookmarks"), Line,
            Tick(Ev::Do(Action::ToggleBar), format!("Show bookmarks bar\t{}", command(Action::ToggleBar).map_or("", |c| c.key())), self.on(Setting::Bar)),
            more(icons::DOWNLOAD, "Import bookmarks", self.import_items()),
        ]));
        m.extend([self.cmd_as(Action::History, "History and tabs"), c(Action::Downloads), c(Action::Notes), c(Action::ManageExtensions), c(Action::ClearData), Line, Zoom(self.zoom_now()), c(Action::Find), c(Action::Print), Line]);
        m.push(more(icons::FILE, "This page", vec![
            c(Action::SavePage), c(Action::SavePdf), Line, more(icons::CAMERA, "Pictures", vec![c(Action::Shot), c(Action::ShotPart), c(Action::ShotFull), Line, c(Action::ReadPart), c(Action::PickColour)]), Line,
            c(Action::Reader), c(Action::ReadAloud), c(Action::Translate),
            more(icons::PLAY, "Video and sound", vec![c(Action::Pip), Line, c(Action::PlayPause), act(Action::Seek(-10), "Back 10 seconds"), act(Action::Seek(10), "On 10 seconds"), c(Action::Seek(0)), Line, c(Action::Speed(5)), c(Action::Speed(-5))]), Line,
            c(Action::CopyClean), c(Action::Share), c(Action::Qr), Line, c(Action::DarkPage),
            more(icons::WRENCH, "Fix this page", vec![c(Action::AllowCopy), c(Action::Unstick), c(Action::HidePart), c(Action::HardReload), c(Action::Archive)]),
            more(icons::DOTS, "More", vec![c(Action::SearchHere), c(Action::CopyTitled), more(icons::BELL, "Follow for changes", self.follow_items()), c(Action::PageInfo)]),
        ]));
        m.push(more(icons::TABS, "Tabs", vec![
            with(icons::SEARCH, self.cmd_as(Action::History, "Search tabs")), Line, if self.beside().is_empty() { c(Action::SideBySide) } else { act(Action::SideBySide, "Stop side by side") },
            Tick(Ev::Do(Action::ToggleSide), "Tabs on the side".into(), self.on(Setting::Side)), Tick(Ev::Do(Action::OnTop), "Keep window on top".into(), self.on_top), Tick(Ev::Do(Action::Glass), "See-through window".into(), self.glass), Line,
            c(Action::SortTabs), c(Action::CloseSame), c(Action::CopyAll), c(Action::MuteAll), Line, c(Action::Unload), c(Action::Memory), Line,
            c(Action::NameWindow), c(Action::Gather),
        ]));
        m.push(more(icons::WINDOW, "Windows and logins", vec![
            more(icons::LAYERS, "Workspaces (sets of tabs)", self.space_items()), more(icons::SIDE, "Side panel", self.dock_items()), more(icons::APPS, "Sites as apps", self.app_items()),
            more(icons::PERSON, "Separate logins", self.jars_items()), more(icons::PEOPLE, "Profiles (separate everything)", self.profile_items()),
        ]));
        if self.on(Setting::DevTools) {
            m.push(more(icons::CODE, "Developer", vec![c(Action::DevTools), c(Action::Source), c(Action::EngineTasks)]));
        }
        m.extend([Line, c(Action::Palette), c(Action::Help), c(Action::Settings), c(Action::Quit)]);
        self.menu_under(Part::Menu, true, tidy(m));
    }

    /// Right-click, or the Menu key, on a part of the window.
    pub(super) fn part_menu(&mut self, part: Part) {
        let items = match part {
            Part::Tab(i) | Part::CloseTab(i) => self.tab_items(i),
            Part::Sound if self.front().is_none_or(|t| t.kind != Kind::Web) => vec![self.cmd(Action::PlayPause), self.cmd(Action::MuteAll)],
            Part::Mute(_) | Part::Sound => {
                let i = if let Part::Mute(i) = part { i } else { self.active };
                let t = &self.tabs[i];
                let site = host(&t.url).to_string();
                let mut m = vec![with(if t.sound.muted() { icons::SPEAKER } else { icons::MUTED }, act(Action::On(t.id, TabDo::Mute), if t.sound.muted() { "Unmute this tab" } else { "Mute this tab" }))];
                if t.is_site() {
                    let on = sites::with(|s| s.has(&t.url, sites::MUTED));
                    m.push(Tick(Ev::Site(site.clone(), SiteDo::Word(sites::MUTED, !on)), format!("Always mute {site}"), on));
                }
                m.push(more(icons::SLIDERS, "Tone", volume::TONES.iter().enumerate().map(|(i, n)| Tick(Ev::Tone(t.id, i as u8), n.to_string(), t.sound.tone == i as u8)).collect()));
                m.extend([self.cmd(Action::PlayPause), self.cmd(Action::MuteAll)]);
                m
            }
            Part::Group(id) => self.group_items(id),
            Part::Bookmark(i) => match self.store.bookmarks.get(i).cloned() {
                Some(b) => self.mark_items(&b),
                None => return,
            },
            Part::Folder(i) => match self.store.folders().get(i).map(|f| f.to_string()) {
                Some(f) => self.folder_items(&f),
                None => return,
            },
            Part::NewTab | Part::Hidden(_) => vec![self.cmd(Action::NewTab), more(icons::PERSON, "New tab with a separate login", self.jars_items()), self.cmd(Action::Reopen), self.cmd(Action::History), Line, self.cmd(Action::SortTabs), self.cmd(Action::CloseSame)],
            Part::Back | Part::Forward => {
                // kept by us, because the engine forgets its own list with the page
                let Some(t) = self.front().filter(|t| part == Part::Back && !t.trail.is_empty()) else { return };
                t.trail.iter().rev().take(12).map(|u| Do(Ev::OpenAt(u.clone(), How::Here), clip(short(u)))).collect()
            }
            Part::Reload => vec![self.cmd(Action::Reload), self.cmd(Action::HardReload), self.cmd(Action::ReloadAll)],
            Part::Home => vec![self.cmd(Action::Home), act(Action::SetHome, "Change home page...")],
            Part::Reader => vec![self.cmd(Action::Reader), self.cmd(Action::ReadAloud)],
            Part::Translate => self.live_items(),
            Part::Zoom => vec![Zoom(self.zoom_now()), Line, self.cmd(Action::ZoomReset)],
            Part::Star => vec![self.cmd(Action::Star), self.cmd(Action::Later), self.cmd(Action::StarAll), self.cmd(Action::Bookmarks)],
            Part::Downloads => vec![self.cmd(Action::Downloads), act(Action::OpenFolder, "Open downloads folder")],
            Part::Shield => return self.shield_menu(),
            Part::Dark => return self.act(Action::DarkMenu),
            Part::Site => return self.act(Action::SiteMenu),
            Part::Extensions => return self.toggle_exts(),
            Part::Pinned(i) => {
                let Some(id) = self.pinned(i).map(|e| e.id.clone()) else { return };
                let mut m = self.extension_items(&id);
                m.insert(m.len() - 2, act(Action::ManageExtensions, "Manage extensions"));
                m
            }
            Part::Menu => return self.main_menu(),
            Part::Space => return self.spaces_menu(),
            Part::DockEdge => vec![act(Action::Dock, "Close the side panel")],
            Part::Divider | Part::Divider2 => vec![self.cmd(Action::SwapSides), self.cmd(Action::Stack), act(Action::SideBySide, "Stop side by side")],
            _ => return,
        };
        let mut items = items;
        items.extend(self.hide_items(part));
        match self.focused() {
            Some(p) if p == part => self.menu_under(part, false, items),
            _ => self.menu_at_mouse(items),
        }
    }

    /// Where tabs can go: `new` for a window of their own, `to` for one that is there.
    fn window_items(&self, new: Action, can: bool, to: impl Fn(isize) -> Action) -> Item {
        let mut m = vec![if can { act(new, "New window") } else { unable(Ev::Do(new), "New window".into()) }];
        let there = self.neighbours();
        if !there.is_empty() {
            m.push(Line);
            m.extend(there.into_iter().take(12).map(|(h, name)| act(to(h.0 as isize), clip(&name))));
        }
        more(icons::OUT, "Move to another window", m)
    }

    fn space_items(&self) -> Vec<Item> {
        let mut m: Vec<Item> = self.mates().into_iter().map(|(h, name)| Tick(Ev::Between(Between::Space(h)), clip(&name), h == self.hwnd)).collect();
        if m.is_empty() {
            m.push(Off("Sets of tabs in one window, one at a time".into()));
        }
        m.extend([Line, self.cmd(Action::NewSpace), self.cmd(Action::NextSpace)]);
        if self.has_mates() {
            m.extend([act(Action::NameWindow, "Rename this one..."), Do(Ev::Between(Between::CloseSpace), "Close this one".into())]);
        }
        m
    }

    pub(super) fn spaces_menu(&mut self) {
        let items = self.space_items();
        self.menu_under(Part::Space, false, items);
    }

    fn tab_items(&self, i: usize) -> Vec<Item> {
        let Some(t) = self.tabs.get(i) else { return vec![] };
        let (id, site, last) = (t.id, t.is_site(), i + 1 == self.tabs.len());
        let on = |what, name: &str, can: bool| if can { act(Action::On(id, what), name) } else { unable(Ev::Do(Action::On(id, what)), name.into()) };
        let mut groups = vec![act(Action::On(id, TabDo::NewGroup), "New group...")];
        if !self.groups.is_empty() {
            groups.push(Line);
            groups.extend(self.groups.iter().map(|g| Tick(Ev::Do(Action::On(id, TabDo::Join(g.id))), clip(&self.group_name(g)), g.id == t.group)));
        }
        if t.group != 0 {
            groups.extend([Line, act(Action::On(id, TabDo::Leave), "Remove from group")]);
        }
        let paired = self.pair.as_ref().is_some_and(|p| p.ids.contains(&id));
        let rest = vec![
            if paired { act(Action::On(id, TabDo::Side), "Take out of side by side") } else { on(TabDo::Side, "Show side by side", site && i != self.active && self.front().is_some_and(Tab::is_site)) },
            self.window_items(Action::On(id, TabDo::Out), self.tabs.len() > 1, move |h| Action::On(id, TabDo::To(h))), Line,
            self.beside_item(i), self.jar_items(i), Line,
            on(TabDo::Unload, "Unload now", t.page().is_some() && !self.in_view(id)),
            if site { Tick(Ev::Do(Action::On(id, TabDo::Awake)), "Keep this site loaded".into(), sites::with(|s| s.has(&t.url, sites::AWAKE))) } else { Off("Keep this site loaded".into()) },
        ];
        vec![
            on(TabDo::NewNext, "New tab next to this", true), on(TabDo::Duplicate, "Duplicate", t.kind == Kind::Web), on(TabDo::Reload, "Reload", site), Line,
            on(TabDo::Pin, if t.pinned { "Unpin tab" } else { "Pin tab" }, true), on(TabDo::Mute, if t.sound.muted() { "Unmute tab" } else { "Mute tab" }, t.kind == Kind::Web),
            with(icons::TABS, if t.pinned { Off("Add to group".into()) } else { More("Add to group".into(), groups) }),
            on(TabDo::Name, "Name this tab...", true), Line,
            on(TabDo::Copy, "Copy address", site), on(TabDo::Later, "Save to Read later", site), more(icons::DOTS, "More", rest), Line,
            on(TabDo::Close, "Close tab", true), on(TabDo::Others, "Close other tabs", self.tabs.len() > 1),
            on(TabDo::Right, if self.on(Setting::Side) { "Close tabs below" } else { "Close tabs to the right" }, !last), self.cmd(Action::Reopen),
        ]
    }

    fn group_name(&self, g: &Group) -> String {
        if g.name.is_empty() { format!("{} group", HUES.get(g.hue).map_or("", |h| h.0)) } else { g.name.clone() }
    }

    fn group_items(&self, id: u32) -> Vec<Item> {
        let Some(g) = self.groups.iter().find(|g| g.id == id) else { return vec![] };
        let on = |what, name: &str| act(Action::OnGroup(id, what), name);
        vec![
            on(GroupDo::Fold, if g.folded { "Unfold" } else { "Fold" }), on(GroupDo::Rename, "Rename group..."),
            more(icons::PENCIL, "Colour", HUES.iter().enumerate().map(|(i, h)| Tick(Ev::Do(Action::OnGroup(id, GroupDo::Colour(i))), h.0.into(), i == g.hue)).collect()),
            on(GroupDo::NewTab, "New tab in group"), if self.tabs.iter().any(|t| t.group != id) { on(GroupDo::Out, "Move group to a new window") } else { unable(Ev::Do(Action::OnGroup(id, GroupDo::Out)), "Move group to a new window".into()) }, Line, on(GroupDo::Keep, "Save and close group"), on(GroupDo::Ungroup, "Ungroup"), on(GroupDo::Close, "Close group"),
        ]
    }

    /// Where a link can open.
    fn open_items(url: &str) -> Vec<Item> {
        let open = |how, name: &str| Do(Ev::OpenAt(url.into(), how), name.into());
        vec![open(How::Here, "Open"), open(How::Back, "Open in new tab"), open(How::Window, "Open in new window"), open(How::Private, "Open in private window"), open(How::Side, "Open side by side")]
    }

    pub(super) fn mark_items(&self, b: &Entry) -> Vec<Item> {
        let url = &b.url;
        let place = |name: &str, folder: &str| Tick(Ev::Bookmark(url.clone(), b.title.clone(), folder.into()), clip(name), b.place == folder);
        let mut folders = vec![place("Bookmarks bar", ""), place(LATER, LATER)];
        folders.extend(self.store.folders().into_iter().map(|f| place(f, f)));
        folders.extend([Line, Do(Ev::AskFolder(url.clone()), "New folder...".into())]);
        let mut m = Self::open_items(url);
        if b.place == LATER {
            let read = b.time > 0;
            m.extend([Line, Do(Ev::MarkRead(url.clone(), !read), if read { "Mark as unread" } else { "Mark as read" }.into())]);
            if self.has_copy(url) {
                m.push(Do(Ev::OpenAt(store::file_url(&self.copy_file(url).to_string_lossy()), How::Tab), "Open the saved copy".into()));
            }
        }
        let side = m.remove(4);
        let rest = vec![side, Do(Ev::AskTag(url.clone()), "Note or tags...".into()), Line, Do(Ev::MoveMark(url.clone(), -1), "Move up".into()), Do(Ev::MoveMark(url.clone(), 1), "Move down".into()), Do(Ev::SortMarks(b.place.clone()), "Sort all by name".into())];
        m.extend([Line, Do(Ev::AskBookmark(url.clone(), false), "Edit name...".into()), Do(Ev::AskBookmark(url.clone(), true), "Edit address...".into()), more(icons::FOLDER, "Move to folder", folders), more(icons::DOTS, "More", rest), Line,
            Do(Ev::Copy(url.clone(), "Address copied"), "Copy address".into()), Do(Ev::RemoveBookmark(url.clone()), "Remove".into())]);
        m
    }

    /// Open everything in a folder, after a question when that is a lot.
    fn open_all(&self, folder: &str) -> Item {
        let urls: Vec<String> = self.store.bookmarks.iter().filter(|b| b.place == folder).map(|b| b.url.clone()).collect();
        let n = urls.len();
        Do(Ev::AskOpenAll(urls), format!("Open all in new tabs ({n})"))
    }

    fn folder_items(&self, f: &str) -> Vec<Item> {
        vec![self.open_all(f), Do(Ev::OpenGroup(f.into()), "Open as a group of tabs".into()), Do(Ev::OpenFolder(f.into()), "Show as a list".into()), Line, Do(Ev::AskRenameFolder(f.into()), "Rename folder...".into()), Do(Ev::RemoveFolder(f.into()), "Remove folder".into())]
    }

    fn link_item(&self, b: &Entry) -> Item {
        Pic(self.menu_picture(self.face_or_ask(&b.url, self.px(16)), icons::FILE), Do(Ev::OpenAt(b.url.clone(), How::Here), clip_to(layout::bar_name(b), 40)).into())
    }

    fn folder_item(&self, f: &str, name: &str) -> Item {
        Pic(self.menu_picture(None, icons::FOLDER), More(clip(name), self.folder_menu(f)).into())
    }

    fn folder_menu(&self, f: &str) -> Vec<Item> {
        let mut m: Vec<Item> = self.store.folders_in(f).into_iter().map(|f| self.folder_item(f, store::leaf(f))).collect();
        m.extend(self.store.bookmarks.iter().filter(|b| b.place == f).take(200).map(|b| self.link_item(b)));
        m.extend([Line, self.open_all(f), Do(Ev::OpenGroup(f.into()), "Open as a group of tabs".into())]);
        m
    }

    /// The bookmarks in a folder of the bar, or the ones that don't fit there.
    pub(super) fn marks_menu(&mut self, part: Part) {
        let items = match part {
            Part::Folder(i) => match self.store.folders().get(i) {
                Some(f) => self.folder_menu(f),
                None => return,
            },
            _ => {
                let shown: Vec<Part> = self.parts().into_iter().map(|p| p.0).collect();
                let folders = self.store.folders();
                self.bar_widths.iter().filter(|b| !shown.contains(&b.0)).filter_map(|b| match b.0 {
                    Part::Folder(i) => folders.get(i).map(|f| self.folder_item(f, f)),
                    Part::Bookmark(i) => self.store.bookmarks.get(i).map(|b| self.link_item(b)),
                    _ => None,
                }).collect()
            }
        };
        self.menu_under(part, part == Part::MoreMarks, items);
    }

    fn import_items(&self) -> Vec<Item> {
        let mut m: Vec<Item> = store::import_sources().iter().enumerate().map(|(i, s)| act(Action::Import(i), s.0)).collect();
        if !m.is_empty() {
            m.push(Line);
        }
        m.push(act(Action::ImportFile, "From a file..."));
        m
    }

    pub(super) fn import_menu(&mut self) {
        let items = self.import_items();
        self.menu_at_row(items);
    }

    /// What a setting can be.
    pub(super) fn choices(&mut self, s: Setting) {
        let now = self.setting(s);
        let own = |v: usize| matches!(s.info().control, Control::Time) && !TIMES.iter().any(|t| t.0 == v);
        let items = s.choices().into_iter().filter(|(v, _)| !own(*v)).map(|(v, name)| Tick(Ev::Do(Action::Set(s, v)), name, v == now)).collect();
        self.menu_at_row(items);
    }

    /// The three dots of a row, right-click on it, or the Menu key.
    pub(super) fn row_menu(&mut self, i: usize) {
        let Some(r) = self.rows.get(i) else { return };
        let remove = || Do(Ev::Do(Action::DeleteRow), "Remove".into());
        let items = match (&r.gone, &r.act) {
            (Some(Gone::Bookmark(url)), _) => match self.store.bookmarks.iter().find(|b| b.url == *url) {
                Some(b) => self.mark_items(b),
                None => return,
            },
            (Some(Gone::Folder(f)), _) => self.folder_items(f),
            (Some(Gone::Down(n)), _) => self.down_items(*n),
            (Some(Gone::Note(n)), _) => {
                let mut m = vec![Do(Ev::AskNote(n.clone()), "Edit...".into()), Do(Ev::Copy(n.title.clone(), "Note copied"), "Copy text".into())];
                if !n.url.is_empty() {
                    m.push(Do(Ev::OpenAt(n.url.clone(), How::Tab), "Open its page".into()));
                }
                m.extend([Line, remove()]);
                m
            }
            (gone, Act::Open(url)) => {
                let mut m = Self::open_items(url);
                m.extend([Line, Do(Ev::Copy(url.clone(), "Address copied"), "Copy address".into()), Do(Ev::Later(url.clone(), r.title.clone()), "Save to Read later".into())]);
                if let Some(Gone::History(_)) = gone {
                    m.push(Do(Ev::ForgetSite(host(url).into()), format!("Forget everything from {}", clip(host(url)))));
                }
                if gone.is_some() {
                    m.push(remove());
                }
                m
            }
            (_, Act::Switch(id)) => match self.place(*id) {
                Some(i) => self.tab_items(i),
                None => return,
            },
            (None, Act::Do(a)) if command(*a).is_some() => {
                let own = self.store.read("keys.txt").iter().any(|e| command(*a).is_some_and(|c| c.id() == e.url));
                let mut m = vec![Do(Ev::AskKey(*a), "Change the shortcut...".into())];
                if command(*a).is_some_and(|c| !c.key().is_empty()) {
                    m.push(Do(Ev::SetKey(*a, Some(String::new())), "No shortcut".into()));
                }
                if own {
                    m.push(Do(Ev::SetKey(*a, None), "The one it came with".into()));
                }
                m
            }
            (Some(Gone::Look(name)), _) => vec![Do(Ev::AskLook(name.clone()), "Rename...".into()), Do(Ev::SaveLook(name.clone()), "Change it to what you have now".into()), Line, remove()],
            (Some(Gone::Extension(id)), _) => self.extension_items(id),
            (Some(_), _) => vec![remove()],
            _ => return,
        };
        let mut mouse = POINT::default();
        let _ = unsafe { GetCursorPos(&mut mouse) };
        let mut on = mouse;
        let _ = unsafe { ScreenToClient(self.list, &mut on) };
        if self.row_at(on) == Some(i) { self.show_menu(Menu { items, at: mouse, right: false, under: self.row_opens(i) }) } else { self.menu_at_row(items) }
    }
}

/// A name from outside, short enough for a menu.
pub(super) fn clip(s: &str) -> String {
    clip_to(s, 60)
}

fn clip_to(s: &str, most: usize) -> String {
    let s = s.replace(['\t', '\n', '\r'], " ");
    if s.chars().count() > most { s.chars().take(most - 2).chain(['.', '.', '.']).collect() } else { s }
}
