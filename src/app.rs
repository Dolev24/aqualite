//! Tabs, toolbar and everything the user can do.
mod access;
mod ahead;
mod bar;
mod boxes;
mod card;
pub use boxes::WORDS as JAR_WORDS;
mod dark;
mod draw;
mod drop;
mod emoji;
mod extra;
mod exts;
mod faces;
pub mod icons;
mod layout;
mod library;
mod looks;
mod menus;
mod pages;
mod popup;
mod privacy;
mod scroll;
mod several;
mod split;
mod site;
mod slide;
mod tabs;
mod theme;
mod live;
mod translate;
pub use live::MOST as LIVE_MOST;
mod unmark;
mod volume;
mod webapps;

pub use menus::{Item, engine_icon};
pub use pages::now;
pub use popup::{menu_idle, menu_letter, menu_news, show_menu};
pub use {boxes::profile_name, privacy::locked};
pub use several::{Between, New, animate, between, landed, open, towed};
pub use bar::News;
pub use card::{Card, show_card};
pub use {access::{answer, over}, drop::{Thing, accept, refuse}};
#[cfg(debug_assertions)]
pub use drop::pretend;
use split::Split;
pub use theme::{AS_WINDOWS, Colour, HUES, OWN_ACCENT, THEMES, read_colour};
pub use volume::Input;

use crate::{
    TIMER_CLOCK, TIMER_KEY, TIMER_LEAVE, TIMER_NOTICE, TIMER_AHEAD, TIMER_PANEL, TIMER_PEEK, TIMER_SCROLL, TIMER_SLIDE, WM_MENU, ask::{Ask, ask, tell}, check_channels, commands::{Needs, command, hint}, ext::{self, Installed}, fetch_extension,
    settings::{SAVERS, SECTIONS, Setting, TABLE, ZOOMS}, commands, frames, shield, sites, store::{self, Entry, LATER, Store, host, resolve}, system, tools, twitch, update, web::{self, Asking, Page, Permit, Popup, Process, is_panel},
};
use dark::DarkMenu;
use library::{Down, Undo};
use looks::Art;
use menus::Menu;
use pages::{Row, short};
use scroll::Scroll;
use several::{Drag, next_id, to_front};
use std::{cell::{Cell, RefCell}, path::{Path, PathBuf}, rc::Rc, time::{Duration, Instant}};
use theme::{Theme, look};
use volume::{Sound, Volume};
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2DownloadOperation, ICoreWebView2Environment};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*, GdiPlus::{FillModeAlternate, GdipAddPathArcI, GdipCreateFromHDC, GdipCreatePath, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath, GdipFillPath, GdipSetSmoothingMode, SmoothingModeAntiAlias}},
        UI::{Controls::*, HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi}, Accessibility::NotifyWinEvent, Input::KeyboardAndMouse::*, Shell::{FOLDERID_Downloads, FOLDERID_Pictures}, WindowsAndMessaging::*},
    },
    core::*,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    // ---- in the command table ----
    NewTab, CloseTab, Reopen, NextTab, PrevTab, LastTab, MoveTab(i32), History, Pin, Mute, MuteAll, Unload, NameTab, SideBySide, Stack, SwapSides, ToggleSide, SortTabs, CloseSame, ReloadAll, CopyAll,
    Find, Reload, HardReload, Back, Forward, Home, Print, SavePdf, SavePage, Shot, ShotFull, Reader, ReadAloud, Translate, Pip, NewJar, FleetingTab, Dock, NewProfile, CopyDetails, WithWindows, SetProxy, SetLanguage, SetDeepl, ShotPart, ReadPart, PickColour, PlayPause, Seek(i32), CopyTitled, Share, Follow, Glass, ShowButtons,
    /// Faster or slower, by this many times 5%.
    Speed(i32),
    DarkPage, DarkAll, DarkMenu, AllowCopy, Unstick, HidePart, CopyClean, Qr, PageInfo, Archive, SearchHere, SiteMenu, ShieldMenu, ZoomIn, ZoomOut, ZoomReset,
    OpenAddress, Palette, PasteGo,
    Star, Later, KeepCopy, Dedupe, SaveHistory, ImportPasswords, StarAll, Bookmarks, ToggleBar, Downloads, Notes,
    NewWindow, PrivateWindow, NormalWindow, CookiesPage, Check, QuietNotes, Panic, LockPrivate, Certificate, FreeTab, FullScreen, OnTop, NameWindow, Gather, CloseWindow, NewSpace, NextSpace, Spaces, OpenFile, Settings, ManageExtensions, Permissions, ClearData, Memory, NextPart, PrevPart, Menu, Help, Quit,
    DevTools, Source, EngineTasks,
    // ---- others ----
    Tab(usize), Stop, Go, GoNewTab, GoCom(&'static str), SearchMenu, AddSearch, CancelEdit, FocusAddress, FocusPage, NextDrop, PrevDrop, DropDrop, DropDrag,
    OpenRow, DeleteRow, ToggleRow, RowMenu, MoveMark(i32), FocusList, ClearFind, Undo,
    /// Up or down the list by this many rows, pages or headings.
    MoveRow(i32), PageRows(i32), HeadRows(i32), SideRow(i32),
    /// A key while a part of the window has the focus.
    PartKey(PartKey),
    Extensions, AddFromStore, AddFromFolder, UpdateExtensions, Choose(Setting), Set(Setting, usize), Update, NewEngine, NoticeButton, SplitWider(i32),
    ImportMenu, Import(usize), ImportFile, Export, SetHome, SetSearch, SetFolder, OpenFolder, MakeDefault, Backup, Restore, Reset, Licences, HideStart, LastTabs, ClearFrom, ClearNow, RefreshLists, OwnRules, OwnLists, Backdrop, SetColour(Colour), OwnLook, SaveLook, AddNote, CopyError, GetEngine,
    On(u32, TabDo), OnGroup(u32, GroupDo),
}

impl Action {
    /// Things a window without tabs has no place for.
    fn needs_tabs(self) -> bool {
        matches!(self, Action::NewTab | Action::Reopen | Action::History | Action::Bookmarks | Action::Downloads | Action::Notes | Action::Settings | Action::ManageExtensions | Action::Permissions | Action::ClearData
            | Action::Memory | Action::Help | Action::Qr | Action::OpenAddress | Action::FocusAddress | Action::Palette | Action::SearchHere | Action::OpenFile | Action::SideBySide | Action::Extensions)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TabDo {
    NewNext, Duplicate, Reload, Pin, Mute, Unload, Awake, Side, Copy, Later, NewGroup, Join(u32), Leave, Close, Others, Right,
    /// Into a new window, or into one that is there.
    Out, To(isize),
    /// A name, note or emoji of the user's own.
    Name,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum GroupDo { Fold, Rename, Colour(usize), NewTab, Ungroup, Close, Out, Keep }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PartKey { Left, Right, First, Last, Press, Menu, Delete, Leave }

/// Where a link goes. `Back` is a tab in the background, and `End` the same at the far right, for a middle click.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How { Here, Tab, Back, End, Private, Window, Side }

/// What a script in a page was asked to do.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool { Reader, Aloud, Pip, Speed, AllowCopy, Unstick, Info, Pick, Search, Offers, Quiet, Play, Seek, Colour, Sample, Area(bool) }

pub enum Ev {
    Do(Action),
    /// For whichever window this tab or panel is in by then.
    For(u32, Box<Ev>),
    Between(Between),
    /// Another window wrote this file.
    Changed(String),
    /// Another window visited this page.
    Visit(Entry),
    /// All pages are gone.
    EngineReset,
    /// Windows has brought a newer one than the one that runs.
    NewEngine,
    /// Said for as long as something is held over this place.
    Hint(&'static str),
    NameWindow(String),
    /// From another program. The second is for a window with only the page.
    OpenWindow(String, bool),
    Env(Result<ICoreWebView2Environment>),
    PageReady(u32, Result<Page>),
    Loading(u32, bool),
    /// Its old address, and the better one to load.
    Instead(u32, String, String),
    NewDocument(u32),
    /// Back or Forward brought a page that was kept.
    Kept(u32),
    Visited(u32),
    /// Couldn't be loaded; the number is the website's own answer, or 0.
    Failed(u32, i32),
    Url(u32, String),
    Title(u32, String),
    CanMove(u32, bool, bool),
    Icon(u32, Vec<u8>),
    Zoomed(u32, f64),
    Blocked(u32),
    Popup(Popup, How),
    /// The same, from a page in a window without tabs.
    Adopt(Popup, How),
    OpenTab(String),
    OpenAt(String, How),
    OpenAll(Vec<String>),
    /// The same, after a question when there are many.
    AskOpenAll(Vec<String>),
    /// Forget every visit to a site.
    ForgetSite(String),
    /// Open the Settings page with this in its search box.
    FindSetting(&'static str),
    ClearFrom(usize),
    /// The page closed itself.
    CloseTab(u32),
    CloseAnyway(u32),
    FullScreen(u32, bool),
    EngineDied(u32),
    Download(u32, ICoreWebView2DownloadOperation, Option<Asking>),
    DownloadNews(u32),
    SaveTo(u32, Option<PathBuf>),
    DownloadDo(u32, DownDo),
    /// Whether its fields hold anything, and how far it is scrolled.
    Idle(u32, bool, i64),
    Frozen(u32),
    Typed(u32, Typed),
    PopupRefused(u32),
    /// A key that the page may use first, and what it said about it.
    OfferKey(u32, Action),
    KeyUsed(u32, bool),
    KeyTimeout,
    /// The address bar or the search box lost the keyboard.
    Left(HWND),
    OpenExtension(String),
    /// An icon in the toolbar, or no longer.
    PinExtension(String, bool),
    SwitchExtension(String, bool),
    ExtensionOptions(String),
    AskRemoveExtension(String),
    Offer(std::result::Result<ext::Offer, String>),
    AddExtension(PathBuf),
    DiscardOffer(PathBuf),
    RemoveExtension(String),
    ExtensionAdded(std::result::Result<Installed, String>),
    ExtensionRemoved(String),
    ExtensionSwitched(String, bool),
    ExtensionFailed,
    Cleared(bool),
    ClosePanel,
    /// What a pop-up of this extension wants to be: width, height, and how wide its scrollbar is, in pixels of the screen.
    PanelFits(u32, String, [i32; 3]),
    PanelLate,
    PageFocus(u32),
    /// How far the wheel turned, and where the mouse is on the screen.
    Wheel(i32, POINT),
    /// The same over the tabs or the toolbar.
    WindowWheel(i32, POINT),
    ScrollBar(SCROLLBAR_COMMAND),
    RowHover(POINT),
    /// The mouse went down on a row/tile in our own list: start preloading early.
    RowPress(POINT),
    /// The slider on the Settings page is held, with the mouse this far from the left.
    RowSlide(i32),
    /// The mouse let go of the slider.
    RowSlid,
    RowClick(POINT, How),
    RowRight(POINT),
    RightClick(POINT),
    Suggest,
    Recents,
    UpdateCheck,
    ExtensionCheck,
    NoticeOver,
    Updated(update::Found, bool),
    HideDrops,
    DropHover(POINT),
    DropClick(POINT),
    Filter(HWND),
    Channels(Vec<(String, bool)>),
    Volume(u32, f64),
    Sound(Input),
    Unmark(unmark::Input),
    Hover(Option<POINT>, bool),
    /// Where, which keys and buttons are down, and whether it is the second in a row.
    Click(POINT, u32, bool),
    /// The mouse button is up, or (false) something took the mouse away.
    Released(bool),
    /// Let go over the window, at this place on the screen.
    Dropped(POINT, Vec<Thing>),
    /// From a screen reader: press this part, or only put the keyboard on it.
    Reach(Part, bool),
    MiddleClick(POINT),
    OpenArg(String),
    /// The right button in a page: what to show, and where in the page.
    PageMenu(u32, Vec<Item>, POINT),
    /// One of the engine's own items in there.
    Chosen(Rc<web::Choice>, i32),
    // ---- from the right-click menu of a page, and from questions ----
    Later(String, String),
    Copy(String, &'static str),
    SearchFor(String),
    /// Text, and the page it came from.
    Note(String, String),
    /// The old text and the new one.
    EditNote(Entry, String),
    AskNote(Entry),
    /// Address, title, folder.
    Bookmark(String, String, String),
    RemoveBookmark(String),
    MoveMark(String, isize),
    SortMarks(String),
    RenameBookmark(String, String),
    MoveUrl(String, String),
    AskBookmark(String, bool),
    AskFolder(String),
    RenameFolder(String, String),
    AskRenameFolder(String),
    RemoveFolder(String),
    OpenFolder(String),
    StarAll(String),
    SetText(&'static str, String),
    NewGroup(Vec<u32>, String),
    NameTab(u32, String),
    News(News),
    AddEngine(Entry),
    /// Read or not, of a page in Read later.
    MarkRead(String, bool),
    /// A tab into this container.
    ToJar(u32, u8),
    NewIn(u8),
    AskJar(u8),
    AskJarGone(u8),
    NameJar(u8, String),
    DeleteJar(u8),
    JarGone(u8),
    /// This tab's page once more next to it, with another login.
    Beside(u32, u8),
    /// A website always in this container, or 0.
    AlwaysJar(String, u8),
    DockSite(String),
    Profile(String),
    ProfileLink,
    /// How the reader view should look, as numbers.
    ReaderSet(String),
    ReadPicture(Vec<u8>),
    TranslateText(String),
    /// The box for a translation is on this tab's page: its number, the page's language and the text around the words.
    TranslationShown(u32, u32, String, String),
    /// Languages chosen in the box: its number, from and to.
    TranslateAs(u32, String),
    /// What the hidden page made of the words.
    Translated(u32, String),
    /// The page in this tab has its text.
    Parsed(u32),
    /// The page in this tab has drawn something for the first time.
    Drawn(u32),
    /// It asks for something, so it has to be seen: a name and a password.
    ShowNow(u32),
    /// The page in this tab has been there for a moment.
    Recolour(u32),
    /// Not for the empty page that a pop-up is first.
    Loaded(u32),
    /// Make the page of this tab.
    Launch(u32),
    /// The address bar or the search box had to be drawn while this was busy.
    PaintEdit(HWND),
    /// A page that is being translated wants these texts.
    LiveTexts(u32, String),
    /// Whether it is the language of the page, and which.
    LiveAs(bool, &'static str),
    LiveAlways(&'static str),
    LiveOff(u32),
    LiveMenu,
    Wallpaper(String),
    HideButton(&'static str),
    EditFile(PathBuf),
    Tone(u32, u8),
    /// Site and name of all cookies.
    Cookies(Vec<(String, String)>),
    Certificate(Vec<u8>),
    /// Allow this kind of thing on this site for an hour.
    Lend(String, i32),
    SoundAgain,
    Say(String),
    SetLists(String),
    /// The mouse pulls the row at this place away.
    RowDrag(POINT),
    ExportHistory(PathBuf),
    /// Open these pages as a group with this name.
    OpenPages(Vec<Entry>, String),
    /// Start the downloads again that the end of the last run cut off.
    DownsAgain(Vec<u32>),
    AskTag(String),
    Tag(String, String),
    /// A page was kept to read offline.
    CopyKept(bool),
    /// Every search engine for these words.
    SearchMenu(String),
    /// The right button on a suggestion.
    DropRight(POINT),
    /// Everything in this folder of bookmarks as a group of tabs.
    OpenGroup(String),
    /// Whether another workspace is in the place of this window now.
    Parked(bool),
    /// Look whether the mouse is at the top, in full screen.
    Peek,
    RenameGroup(u32, String),
    OpenFile(PathBuf),
    ImportFile(PathBuf),
    ImportPasswords(PathBuf),
    Export(PathBuf),
    Backup(PathBuf),
    Restore(PathBuf),
    ClearNow,
    /// A site and what to change about it.
    Site(String, SiteDo),
    Permits(Vec<Permit>),
    PermitSet,
    /// Work for a page that has no other answer is over.
    JobDone,
    /// A link from tab `id` that belongs in another container.
    Elsewhere(u32, String, How),
    Processes(Vec<Process>),
    Answer(u32, Tool, serde_json::Value),
    HidePart(u32, String, String),
    /// The dark reader in a page asks something.
    Dark(u32, crate::dark::Asked),
    DarkMenu(dark::Input),
    Exts(exts::Input),
    Saved(Option<PathBuf>, bool),
    ShowFile(PathBuf),
    Copied(u32),
    /// The setting is the one that has to be on for it.
    Gesture(u32, Action, Setting),
    AskKey(Action),
    /// `None` is the one it came with.
    SetKey(Action, Option<String>),
    /// A colour while it is being chosen; `None` when that is over.
    TryColour(Option<(Colour, String)>, HWND),
    /// Keep what the window looks like now as a theme with this name.
    SaveLook(String),
    AskLook(String),
    RenameLook(String, String),
    Undo,
    /// Time to look whether what is being typed can load already.
    Ahead,
    Started, Close, Tick, Layout, Moved, Focus, Theme, Repaint, SleepCheck, Shutdown, Leave,
}

impl Ev {
    /// The tab it is about, which can be in any window.
    pub fn tab(&self) -> Option<u32> {
        match self {
            Ev::PageReady(id, _) | Ev::Loading(id, _) | Ev::Instead(id, ..) | Ev::NewDocument(id) | Ev::Dark(id, _) | Ev::Kept(id) | Ev::Visited(id) | Ev::Failed(id, _) | Ev::Url(id, _) | Ev::Title(id, _) | Ev::CanMove(id, ..)
            | Ev::Icon(id, ..) | Ev::Zoomed(id, _) | Ev::Blocked(id) | Ev::CloseTab(id) | Ev::CloseAnyway(id) | Ev::FullScreen(id, _) | Ev::Download(id, ..) | Ev::Idle(id, ..) | Ev::Frozen(id)
            | Ev::Typed(id, _) | Ev::PopupRefused(id) | Ev::OfferKey(id, _) | Ev::KeyUsed(id, _) | Ev::PageFocus(id) | Ev::PanelFits(id, ..) | Ev::Volume(id, _) | Ev::Sound(Input::Playing(id, _) | Input::Limited(id, _) | Input::Set(id, _) | Input::Slide(id, _))
            | Ev::Answer(id, ..) | Ev::HidePart(id, ..) | Ev::Copied(id) | Ev::TranslationShown(id, ..) | Ev::TranslateAs(id, _) | Ev::Translated(id, _) | Ev::Parsed(id) | Ev::Drawn(id) | Ev::ShowNow(id) | Ev::Loaded(id) | Ev::Recolour(id) | Ev::LiveTexts(id, _) | Ev::LiveOff(id) | Ev::Gesture(id, ..) | Ev::Popup(Popup { opener: id, .. }, _) => Some(*id),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DownDo { Press, Open, Show, Copy, Always, Clean, Again, Remove, Bin, Cancel }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SiteDo {
    /// A word from `sites`, switched on or off.
    Word(&'static str, bool),
    Permit(i32, Option<bool>),
    /// The dark reader, on or off for it.
    Dark,
    Ads, Unhide, UndoHide, AskForget, Forget, Shortcut, AppGone,
    /// The menu of its bookmark.
    Marked,
}

/// What the user typed into a page.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Typed {
    Nothing,
    /// Into fields that `Page::check_unsaved` can look at.
    Fields,
    /// Into a frame or a part of the page that is closed to scripts.
    Hidden,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Home, Marks, History, Downloads, Notes, Extensions, Settings, Permissions, Cookies, Check, Clear, Memory, Help, Qr, Web }

impl Kind {
    /// The pages with a search box on top, and what it says.
    fn hint(self) -> Option<&'static str> {
        Some(match self {
            Kind::History => "Search open tabs, history and links",
            Kind::Marks => "Search bookmarks",
            Kind::Settings => "Search settings",
            Kind::Downloads => "Search downloads",
            Kind::Notes => "Write a note and press Enter",
            Kind::Help => "Search help",
            Kind::Cookies => "Search websites with cookies",
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Kind::Home => "New tab",
            Kind::Marks => "Bookmarks",
            Kind::History => "History and tabs",
            Kind::Downloads => "Downloads",
            Kind::Notes => "Notes",
            Kind::Extensions => "Extensions",
            Kind::Settings => "Settings",
            Kind::Permissions => "Site permissions",
            Kind::Cookies => "Cookies",
            Kind::Check => "Safety check",
            Kind::Clear => "Clear browsing data",
            Kind::Memory => "Memory used by tabs",
            Kind::Help => "Help",
            Kind::Qr => "QR code",
            Kind::Web => "",
        }
    }
}

/// A tab without a running page costs nothing but this struct.
enum View {
    None,
    Starting(Option<Popup>),
    Live(Page),
}

/// Work for the panel, a page outside the tabs that shows extension pop-ups. Other work that needs a
/// running page, like adding extensions, is done there too, because there may be no other.
enum Job {
    /// The id of the extension, and its page.
    Show(String, String),
    Add(PathBuf),
    Remove(String),
    Enable(String, bool),
    Run(Box<dyn FnOnce(&Page)>),
}

struct Tab {
    id: u32,
    kind: Kind,
    view: View,
    url: String,
    title: String,
    /// What the user calls it, instead of the title.
    name: String,
    icon: HICON,
    loading: bool,
    can_back: bool,
    can_forward: bool,
    last_used: Instant,
    suspended: bool,
    unsaved: bool,
    typed: Typed,
    /// Asked to close, but the page may have something to say about that.
    closing: bool,
    /// The tab this one was opened from.
    opener: u32,
    /// Addresses before this one, for Back after the page was unloaded: the engine forgets them with the page.
    trail: Vec<String>,
    /// How far down the page was when it was unloaded.
    scroll: i64,
    /// Where a tab goes that a page opened. Only to be shown, and only until its page is there: the opener can write into that one before.
    coming: String,
    /// The address that was written into the history last.
    visited: String,
    /// A Twitch channel that was offline since the user last looked at this tab.
    waiting: bool,
    /// The page is Twitch's small player, there only for its sound. `url` is still the channel's.
    player: bool,
    volume: f64,
    sound: Volume,
    /// Silent because its site is.
    site_muted: bool,
    /// The container its page is in; 0 for none.
    jar: u8,
    /// Pinned tabs come before all others.
    pinned: bool,
    /// 0, or the id of a `Group`. The tabs of a group are next to each other.
    group: u32,
    zoom: f64,
    /// How fast its videos play.
    speed: f64,
    /// The http:// address that was replaced by a secure one.
    insecure: Option<String>,
    /// The user is choosing something to hide in it.
    picking: bool,
    /// It is an article, and it is in a language the user doesn't read.
    offers: (bool, bool),
    /// Shown in another language.
    live: Option<live::Live>,
    /// The site that the user wants to read as it is, and its language.
    original: Option<(String, String)>,
    /// The address its page is loading out of sight, for an empty tab whose user is still typing it. Empty: none yet.
    ahead: Option<String>,
    /// What is open on the Settings page, by its place in `settings::SECTIONS`.
    section: usize,
}

struct Group {
    id: u32,
    name: String,
    hue: usize,
    folded: bool,
}

impl Tab {
    fn page(&self) -> Option<&Page> {
        if let View::Live(p) = &self.view { Some(p) } else { None }
    }

    /// Loading, as far as the user has to know.
    fn busy(&self) -> bool {
        self.loading && self.ahead.is_none()
    }

    /// The address to load, which for a tab that only plays sound isn't the one to show.
    fn source(&self) -> String {
        match twitch::channel(&self.url) {
            Some(c) if self.player => twitch::player(&c, self.volume),
            _ => self.url.clone(),
        }
    }

    fn label(&self) -> &str {
        match self.kind {
            _ if !self.name.is_empty() => &self.name,
            Kind::Web if self.title.is_empty() => &self.url,
            Kind::Web => &self.title,
            k => k.name(),
        }
    }

    /// A website that can be opened again by its address.
    fn is_site(&self) -> bool {
        self.kind == Kind::Web && !self.url.is_empty() && self.url != "about:blank"
    }

    /// The address to show: before its page is there, the one it goes to.
    fn shown(&self) -> &str {
        if self.is_site() {
            &self.url
        } else if self.kind == Kind::Web && !self.page().is_some_and(Page::is_there) {
            &self.coming
        } else {
            ""
        }
    }

    fn asleep(&self) -> bool {
        self.kind == Kind::Web && (self.suspended || matches!(self.view, View::None))
    }

    /// Notes where the tab goes next, so that Back can return here.
    fn leave(&mut self, to: &str) {
        if self.trail.last().is_some_and(|u| u == to) {
            self.trail.pop(); // went back
        } else if !self.url.is_empty() && self.url != to && self.url != "about:blank" {
            self.trail.push(self.url.clone());
            if self.trail.len() > 20 {
                self.trail.remove(0);
            }
        }
    }

    fn can_go_back(&self) -> bool {
        self.can_back || !self.trail.is_empty()
    }

    /// Shut the page down. Hands back the pop-up request it was started for, if still unanswered.
    fn drop_page(&mut self) -> Option<Popup> {
        let popup = match std::mem::replace(&mut self.view, View::None) {
            View::Live(p) => {
                p.close();
                None
            }
            View::Starting(popup) => popup,
            View::None => None,
        };
        shield::with(|s| s.forget(self.id));
        (self.loading, self.can_back, self.can_forward, self.suspended, self.player, self.closing, self.picking) = (false, false, false, false, false, false, false);
        (self.zoom, self.speed, self.typed, self.unsaved) = (1., 1., Typed::Nothing, false);
        self.sound.playing = false;
        self.ahead = None;
        popup
    }
}

/// Every part of the window that can be clicked.
#[derive(Clone, Copy, PartialEq, Hash, Debug)]
pub enum Part {
    Tab(usize), CloseTab(usize), Mute(usize), Group(u32), Hidden(usize), NewTab, Search, Bookmark(usize), Folder(usize), MoreMarks, Min, Max, Close,
    Back, Forward, Reload, Home, Address, Site, Zoom, Star, Shield, Downloads, Sound, Extensions, Menu, DockEdge, Divider,
    /// Between two rows of pages.
    Divider2,
    Reader, Translate, Dark,
    /// The icon of an extension, by its place in `Store::pins`.
    Pinned(usize),
    /// In the address bar: the page's address to the clipboard.
    Copy,
    /// The name of the workspace.
    Space,
    /// In the menu of the Settings page, by its place in `settings::SECTIONS`.
    Section(usize),
}

fn rgb(c: u32) -> COLORREF {
    COLORREF((c & 0xff) << 16 | c & 0xff00 | c >> 16)
}

/// The windows that `App` is made of.
pub struct Windows {
    pub hwnd: HWND,
    pub edit: HWND,
    pub find: HWND,
    pub list: HWND,
    pub scroll_bar: HWND,
    pub drop: HWND,
    pub notice: HWND,
    pub panel_box: HWND,
    pub tip: HWND,
}

pub struct App {
    hwnd: HWND,
    pub edit: HWND,
    /// Search box of our own pages.
    pub find: HWND,
    pub list: HWND,
    pub scroll_bar: HWND,
    scroll: Scroll,
    pull: Option<scroll::Pull>,
    /// Where each row goes, before scrolling.
    rects: Vec<RECT>,
    /// How many sites the home page had room for when its rows were made.
    room: usize,
    /// Where the mouse last was over the list.
    mouse: POINT,
    /// The address of the tile or bookmark under the mouse.
    aim: Option<String>,
    /// The preloading target currently waiting on `TIMER_AHEAD`, so repeated keystrokes don't push it back.
    ahead_want: RefCell<Option<String>>,
    /// One transient off-screen page preloading a bookmark or typed address over an active web tab.
    scout: Option<ahead::Scout>,
    /// The panes for websites as they were laid out last: tab, place, whether its page is there.
    laid: Vec<(u32, RECT, bool)>,
    /// Suggestions under the address bar.
    pub drop: HWND,
    /// Tells what has been done, at the bottom of the window, for a few seconds.
    pub notice: HWND,
    news: String,
    news_button: Option<(&'static str, Ev)>,
    undo: Option<Undo>,
    /// Window around the panel, so it can be kept on top of the page.
    panel_box: HWND,
    tip: HWND,
    dir: PathBuf,
    store: Store,
    /// Only one page: a web app, or a small window that a page opened. No tabs, no toolbar.
    bare: bool,
    /// Workspaces are windows with the same number here, of which only one shows. 0 when it is on its own.
    desk: u64,
    /// Another workspace is in its place now.
    parked: bool,
    /// Its tabs went to another window, and it is about to close.
    gone: bool,
    /// Given by the user, to tell windows apart.
    name: String,
    /// The version of the options that its pages have.
    applied: Cell<u32>,
    /// Why the page engine didn't start.
    engine_fault: String,
    tabs: Vec<Tab>,
    groups: Vec<Group>,
    active: usize,
    pair: Option<Split>,
    /// The first tab in the strip, when there are more than fit.
    first_tab: Cell<usize>,
    /// Keep the active tab in view, until the user scrolls the strip.
    follow: Cell<bool>,
    /// Tabs chosen with Ctrl or Shift, for doing something with all of them. Empty, or with the one in front.
    picked: Vec<u32>,
    drag: Option<Drag>,
    drop_state: drop::State,
    /// The number on the taskbar button of a site app.
    unread: Cell<u32>,
    /// Closed tabs, the last one at the end. `place` is where it was.
    closed: Vec<Entry>,
    panel: View,
    panel_id: u32,
    panel_shown: bool,
    /// The extension whose pop-up that is.
    panel_of: Option<String>,
    /// What it wants to be, see `Ev::PanelFits`.
    panel_fit: [i32; 3],
    /// It waits outside the window until its size is known.
    panel_waits: bool,
    /// Each with the container it is for.
    jobs: Vec<(u8, Job)>,
    panel_jar: u8,
    translating: Option<translate::Translating>,
    /// Translates whole pages.
    engine: live::Engine,
    /// A language for one is being downloaded.
    fetching_page: bool,
    /// A language is being downloaded.
    fetching: bool,
    /// How many answers "Clear browsing data" still waits for.
    clearing: usize,
    /// What the list box rows stand for, in the same order.
    rows: Vec<Row>,
    drops: Vec<Row>,
    /// A newer version that is in place for the next start.
    update: Option<String>,
    /// Waiting to hear whether the page used this key itself.
    offered: Option<(u32, Action)>,
    /// What is in the bookmarks bar, and how wide.
    bar_widths: Vec<(Part, i32)>,
    menu: Option<Menu>,
    hover: Option<Part>,
    /// The part of the window that has the keyboard, by its `lasting` name: tabs move and close meanwhile.
    focus: Option<Part>,
    /// Set while the window is full screen: how to put it back.
    restore: Option<WINDOWPLACEMENT>,
    /// The picture behind the home page, while that is in front.
    backdrop: std::cell::RefCell<faces::Backdrop>,
    /// The words to ask the search engine about, and what it answered last.
    asked: String,
    /// A question is on its way.
    asking: bool,
    engine_words: (String, Vec<String>),
    /// In full screen, with the toolbar out because the mouse is at the top.
    peeking: bool,
    /// The mouse is over the tabs at the side, which show more than icons then.
    side_open: bool,
    /// It was a page that asked for full screen.
    page_full: bool,
    on_top: bool,
    /// The tabs keep this width while they are being closed, so the next cross comes to the mouse.
    tab_width: Cell<Option<i32>>,
    /// Where the mouse last was over the suggestions.
    drop_mouse: POINT,
    /// Where the mouse is in the window.
    over: Option<POINT>,
    /// The tab whose cross is held down.
    cross: Option<u32>,
    slide: Option<slide::Slide>,
    /// All windows share one list.
    downs: Rc<RefCell<Vec<Down>>>,
    notes: Vec<Entry>,
    /// All mouse cursors show on the Settings page.
    more_cursors: bool,
    /// The folder that the Bookmarks page shows.
    folder: Option<String>,
    /// What to clear, in the order of `web::CLEAR_KINDS`, and how far back.
    clear: [bool; 6],
    clear_from: usize,
    permits: Vec<Permit>,
    jars: Vec<privacy::Jar>,
    glass: bool,
    /// A colour that is being chosen now.
    trying: Option<(Colour, String)>,
    /// The tab in the side panel, and how wide that is.
    dock: Option<u32>,
    dock_wide: i32,
    /// Show the menu of this site once `permits` are known.
    site_menu: Option<String>,
    processes: Vec<(u32, u64, Vec<String>)>,
    /// The commands used last from the command search.
    used: Vec<Action>,
    /// Nothing was kept here before this run.
    first_run: bool,
    /// The tabs of the last time, when they weren't opened again.
    last_tabs: Vec<Entry>,
    /// The panel is busy with a job that reports back.
    running: bool,
    /// Size of the text in Windows, in percent.
    scale: i32,
    /// What is left over of a turn of the wheel.
    turned: i32,
    leaving: bool,
    /// When background tabs are frozen, and when they are shut down.
    sleep_after: Duration,
    close_after: Duration,
    /// Counts 5-second sleep-timer ticks so heavier periodic work still runs every 20 seconds.
    sleep_ticks: u8,
    /// Trim newly frozen background renderer working sets on the next `Ev::Processes` report.
    trim_frozen: bool,
    /// Last time a moderate memory-pressure notification was sent (debounced to avoid spam).
    last_pressure: Option<Instant>,
    was_minimised: bool,
    channels_checked: Option<Instant>,
    sound: Sound,
    unmark: Option<unmark::Unmark>,
    dark: DarkMenu,
    exts: exts::Exts,
    theme: Theme,
    font: HFONT,
    tab: HFONT,
    small: HFONT,
    big: HFONT,
    clock: HFONT,
    icons: HFONT,
    field_brush: HBRUSH,
    bar_brush: HBRUSH,
}

impl Drop for App {
    fn drop(&mut self) {
        self.free_looks();
        self.drop_backdrop();
        for f in self.dark.fonts {
            let _ = unsafe { DeleteObject(f.into()) };
        }
        for t in &self.tabs {
            let _ = unsafe { DestroyIcon(t.icon) };
        }
        if let Some(s) = self.scout.take() {
            s.close();
        }
    }
}

impl App {
    pub fn new(w: Windows, dir: PathBuf, private: bool, bare: bool) -> Self {
        let mut store = Store::load(dir.clone(), private);
        commands::set_own(&store.read("keys.txt"));
        let first_run = !private && !dir.join("settings.txt").exists() && store.history.is_empty() && store.bookmarks.is_empty();
        store.trim_history(now());
        let mut app = Self {
            hwnd: w.hwnd, edit: w.edit, find: w.find, list: w.list, scroll_bar: w.scroll_bar, drop: w.drop, notice: w.notice, panel_box: w.panel_box, tip: w.tip,
            scroll: Scroll::default(), pull: None, rects: vec![], room: 0, mouse: POINT::default(), aim: None, ahead_want: RefCell::new(None), scout: None, laid: vec![], news: String::new(), news_button: None, undo: None,
            closed: if private { vec![] } else { store.read("closed.txt") }, notes: if private { vec![] } else { store.read("notes.txt") }, downs: Down::shared(&store),
            store, dir, bare, gone: false, desk: 0, parked: false, backdrop: Default::default(), asked: String::new(), asking: false, engine_words: Default::default(), peeking: false, side_open: false, name: String::new(), applied: Cell::new(0), picked: vec![], drag: None, drop_state: Default::default(), unread: Cell::new(0), engine_fault: String::new(), tabs: vec![], groups: vec![], active: 0, pair: None, first_tab: Cell::new(0), follow: Cell::new(true),
            panel: View::None, panel_id: web::PANELS + next_id(), panel_shown: false, panel_of: None, panel_fit: [0; 3], panel_waits: false, jobs: vec![], panel_jar: 0, translating: None, engine: live::Engine::new(), fetching_page: false, fetching: false, clearing: 0, rows: vec![], drops: vec![], update: None, offered: None, bar_widths: vec![], menu: None, hover: None, focus: None, restore: None,
            page_full: false, on_top: false, tab_width: Cell::new(None), drop_mouse: POINT::default(), over: None, cross: None, slide: None, more_cursors: false, folder: None,
            clear: [true, true, true, true, false, false], clear_from: 0, permits: vec![], jars: vec![], glass: false, trying: None, dock: None, dock_wide: 400, site_menu: None, processes: vec![], used: vec![], first_run, last_tabs: vec![], running: false, scale: 100, turned: 0, leaving: false,
            sleep_after: Duration::ZERO, close_after: Duration::ZERO, sleep_ticks: 0, trim_frozen: false, last_pressure: None, was_minimised: false, channels_checked: None, sound: Sound::default(), unmark: None, dark: DarkMenu::default(), exts: Default::default(), theme: look(0, 0, true, false, 0, [None; 4]),
            font: HFONT::default(), tab: HFONT::default(), small: HFONT::default(), big: HFONT::default(), clock: HFONT::default(), icons: HFONT::default(), field_brush: HBRUSH::default(), bar_brush: HBRUSH::default(),
        };
        app.apply_settings();
        app
    }

    fn on(&self, s: Setting) -> bool {
        self.store.settings.on(s) && !(self.bare && matches!(s, Setting::Side | Setting::Bar | Setting::Compact))
    }

    fn apply_settings(&mut self) {
        self.set_times();
        let private = self.store.private;
        shield::with(|s| s.configure(shield::Options {
            on: self.on(Setting::Ads), cookies: self.on(Setting::Cookies), social: self.on(Setting::Social), annoyances: self.on(Setting::Annoyances), trackers: self.on(Setting::Trackers), sign_in: self.on(Setting::SignIn), private,
        }));
        self.sync_pages();
        if private {
            let how = if self.on(Setting::Hide) { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
            let _ = unsafe { SetWindowDisplayAffinity(self.hwnd, how) };
        }
        for i in 0..self.tabs.len() {
            self.fit_site(self.tabs[i].id);
        }
        self.widen();
        self.layout();
    }

    /// How soon tabs are paused and unloaded.
    fn set_times(&mut self) {
        let time = |s| match self.store.settings.get(s) {
            0 => u64::MAX,
            secs => secs as u64,
        };
        let (mut freeze, mut close) = (time(Setting::Freeze), time(Setting::Close));
        if self.on(Setting::Battery) && system::unplugged() {
            (freeze, close) = (freeze.min(SAVERS[0].1 as u64), close.min(SAVERS[0].2 as u64));
        }
        // AQUALITE_SLEEP_SECS is only for testing
        if let Some(s) = std::env::var("AQUALITE_SLEEP_SECS").ok().and_then(|s| s.parse::<u64>().ok()) {
            (freeze, close) = (s, s * 6);
        }
        // a tab is frozen before it is shut down
        (self.sleep_after, self.close_after) = (Duration::from_secs(freeze.min(close)), Duration::from_secs(close));
    }

    fn cursor(&self) -> crate::cursor::Look {
        crate::cursor::Look { choice: self.setting(Setting::Cursor), size: self.setting(Setting::CursorSize), fade: self.setting(Setting::CursorFade), accent: self.theme.accent }
    }

    /// Pass the settings on to the pages.
    fn sync_pages(&self) {
        let on = |s| self.on(s);
        let cursor = self.cursor();
        crate::cursor::choose(cursor);
        let version = web::set_options(web::Options {
            private: self.store.private, passwords: on(Setting::Passwords), forms: on(Setting::Forms), gpc: on(Setting::Gpc), no_autoplay: on(Setting::Autoplay), underline: on(Setting::Underline),
            gestures: on(Setting::Gestures), letters: on(Setting::Letters), outline: on(Setting::Outline), json: on(Setting::Json), guard: on(Setting::Guard), slash: on(Setting::Slash), copy: on(Setting::CopyIcon), font: self.setting(Setting::PageFont), grey: on(Setting::Grey), cursor: crate::cursor::for_pages(cursor), hops: on(Setting::Hops), blend: on(Setting::Blend), site_keys: on(Setting::SiteKeys), mail: self.store.settings.get(Setting::Mail), https: on(Setting::Https), clean: on(Setting::CleanLinks), behind: on(Setting::Behind), ahead: on(Setting::Ahead) && !self.store.private, notify: on(Setting::Notify), dev_tools: on(Setting::DevTools),
            ask_save: on(Setting::AskSave), darken: self.darkens(), dark_version: crate::dark::with(|p| p.version), trim: on(Setting::Trim), tracking: self.store.settings.get(Setting::Tracking),
            bar: self.theme.bar, dark: match self.store.settings.get(Setting::PageLook) { 1 => false, 2 => true, _ => self.theme.dark },
            downloads: self.store.text("downloads").into(), engine: self.store.engine().0.into(),
        });
        if self.applied.replace(version) != version {
            // the one the user looks at first: tabs can share a process, and then each waits for those before it
            let (seen, rest): (Vec<_>, Vec<_>) = self.tabs.iter().partition(|t| self.in_view(t.id));
            seen.into_iter().chain(rest).filter_map(Tab::page).for_each(Page::apply);
            if let Some(p) = self.scout.as_ref().and_then(ahead::Scout::page) {
                p.apply();
            }
        }
    }

    pub fn setting(&self, s: Setting) -> usize {
        self.store.settings.get(s)
    }

    /// The tab in front; there always is one, except while starting up and closing down.
    fn front(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    fn live(&self) -> Option<&Page> {
        self.front().filter(|t| t.ahead.is_none()).and_then(Tab::page)
    }

    fn tab(&mut self, id: u32) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    fn place(&self, id: u32) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    /// Whether this tab's page runs, in any window.
    fn is_live(&self, id: u32) -> bool {
        self.has_page(id) || frames::find(|_, a| a.has_page(id).then_some(())).is_some()
    }

    /// The tabs that something is downloading in.
    fn busy_tabs(&self) -> Vec<u32> {
        self.downs.borrow().iter().filter(|d| d.running()).map(|d| d.tab).collect()
    }

    /// Chosen together with this tab, in the order of the strip.
    fn marked(&self, id: u32) -> Vec<u32> {
        if !self.picked.contains(&id) {
            return vec![id];
        }
        self.tabs.iter().map(|t| t.id).filter(|t| self.picked.contains(t)).collect()
    }

    fn is_active(&self, id: u32) -> bool {
        self.front().is_some_and(|t| t.id == id)
    }

    /// The tabs that are side by side, when the one in front is one of them.
    fn beside(&self) -> &[u32] {
        match (&self.pair, self.front()) {
            (Some(s), Some(t)) if t.kind == Kind::Web && s.ids.contains(&t.id) => &s.ids,
            _ => &[],
        }
    }

    /// Ask the engine to shed idle caches (moderate pressure keeps Back-Forward Cache intact)
    /// and trim Aqualite's own working set, debounced to avoid redundant work during rapid switching.
    pub(super) fn trim_memory(&mut self, page: Option<&Page>) {
        if !self.on(Setting::Trim) {
            return;
        }
        if self.last_pressure.is_none_or(|t| t.elapsed() >= Duration::from_secs(10)) {
            let live = page.or_else(|| self.tabs.iter().find(|t| !t.suspended).and_then(Tab::page));
            if let Some(p) = live {
                self.last_pressure = Some(Instant::now());
                p.pressure_moderate();
            }
        }
        system::trim_self();
    }

    fn on_minimise_change(&mut self) {
        let min = self.minimised();
        if min && !self.was_minimised {
            self.drop_ahead();
            self.trim_memory(None);
        }
        self.was_minimised = min;
    }

    /// Whether the user can see this tab now.
    fn in_view(&self, id: u32) -> bool {
        !self.minimised() && (self.is_active(id) || self.beside().contains(&id) || self.docked() == Some(id))
    }

    /// Why a command can't do anything now.
    fn obstacle(&self, a: Action) -> Option<&'static str> {
        match command(a)?.needs {
            Needs::Page if self.live().is_none() => Some("Open a website first."),
            Needs::Closed if self.closed.is_empty() => Some("No closed tabs yet."),
            Needs::NotPrivate if self.store.private => Some("Not in a private window."),
            _ => None,
        }
    }

    pub fn handle(&mut self, ev: Ev) {
        if self.gone && !matches!(ev, Ev::Leave) {
            // a page can still come up in a window that has just lost all its tabs
            if let Ev::PageReady(_, Ok(p)) = ev {
                p.close();
            }
            return;
        }
        // what a page does that nobody asked for yet
        if let Ev::Failed(id, _) | Ev::Popup(Popup { opener: id, .. }, _) | Ev::PopupRefused(id) | Ev::FullScreen(id, _) = &ev && self.is_ahead(*id) {
            if let Ev::Popup(popup, _) = ev {
                popup.finish(None); // while its opener is still there
            }
            return self.drop_ahead();
        }
        if let Ev::Download(id, ..) = &ev && (self.is_ahead(*id) || self.tab(*id).is_some_and(|t| t.kind == Kind::Home)) {
            if let Ev::Download(_, op, asking) = ev {
                let _ = unsafe { op.Cancel() };
                let _ = asking.map(|a| a.answer(None));
            }
            return self.drop_ahead();
        }
        match ev {
            // these are for `frames`
            Ev::For(_, ev) => self.handle(*ev),
            Ev::Between(b) => self.between(b),
            Ev::EngineDied(_) => {}
            Ev::Changed(name) => self.file_changed(&name),
            Ev::Visit(e) => self.store.history.push(e),
            Ev::Hint(text) => {
                if self.news != text && (!text.is_empty() || self.news.starts_with("Let go")) {
                    self.say(text.into());
                }
            }
            Ev::NameWindow(name) => {
                self.name = name;
                self.window_title();
                self.between(Between::Save);
            }
            Ev::OpenWindow(arg, app) => match self.arg_url(&arg).filter(|u| !app || u.starts_with("http")) {
                Some(url) => self.between(Between::Open(if app { New::App(url) } else { New::Open(url) })),
                None => self.between(Between::Open(New::Blank)),
            },
            Ev::Do(a) => self.act(a),
            Ev::Env(res) => self.env_ready(res),
            Ev::Launch(id) if self.tab(id).is_some_and(|t| matches!(t.view, View::Starting(_))) => self.launch(id),
            Ev::Launch(_) => {}
            Ev::PageReady(id, res) => self.page_ready(id, res),
            Ev::Loading(id, on) => {
                if let Some(s) = self.scout.as_mut().filter(|s| s.id == id) {
                    s.loading = on;
                    if !on {
                        self.drawn(id);
                    }
                    return;
                }
                if let Some(t) = self.tab(id) {
                    t.loading = on;
                }
                self.repaint();
            }
            Ev::Recolour(id) => {
                if let Some(p) = self.tab(id).and_then(|t| t.page()) {
                    p.recolour();
                }
            }
            Ev::Loaded(id) => {
                if let Some(p) = self.tab(id).and_then(|t| t.page()) {
                    p.settle(); // it can have nothing to draw
                }
            }
            Ev::Instead(id, from, to) => {
                if let Some(p) = self.scout.as_ref().filter(|s| s.id == id).and_then(ahead::Scout::page) {
                    p.open(&to);
                } else {
                    self.go_instead(id, from, to);
                }
            }
            Ev::NewDocument(id) => {
                if let Some(p) = self.scout.as_ref().filter(|s| s.id == id).and_then(ahead::Scout::page) {
                    p.new_document();
                    return;
                }
                if let Some(t) = self.tab(id) {
                    (t.typed, t.closing, t.picking, t.speed, t.offers) = (Typed::Nothing, false, false, 1., (false, false));
                    let came = t.page().is_some_and(Page::new_document);
                    if came && self.in_view(id) {
                        self.layout();
                    }
                }
                self.fit_site(id);
            }
            Ev::Kept(id) => if let Some(p) = self.tab(id).and_then(|t| t.page()) {
                p.catch_up();
                self.live_back(id);
            },
            Ev::DarkMenu(input) => self.dark_event(input),
            Ev::Exts(input) => self.exts_event(input),
            Ev::Dark(id, asked) => {
                if let Some(p) = self.scout.as_ref().filter(|s| s.id == id).and_then(ahead::Scout::page) {
                    p.answer(asked);
                } else if self.tab(id).and_then(|t| t.page()).is_some_and(|p| p.answer(asked)) {
                    self.repaint();
                    self.show_dark();
                }
            }
            Ev::Visited(id) if self.is_ahead(id) => {
                if let Some(s) = self.scout.as_mut().filter(|s| s.id == id) {
                    s.visited = true;
                }
            }
            Ev::Visited(id) => {
                if let Some(t) = self.tab(id) {
                    // the page before can still finish after this one was sent to its secure address
                    t.insecure.take_if(|u| host(u) == host(&t.url));
                    let to = std::mem::take(&mut t.scroll);
                    if let Some(p) = t.page().filter(|_| to > 0) {
                        p.run(&format!("scrollTo(0,{to})"));
                    }
                }
                self.look_alike(id);
                self.ask_offers(id);
                self.live_auto(id);
                self.remember_visit(id);
            }
            Ev::Failed(id, _) if id == self.engine.id => self.engine_failed(),
            Ev::Failed(id, _) if is_panel(id) && self.running => self.translated(""),
            Ev::Failed(id, code) => self.load_failed(id, code),
            Ev::Url(id, url) => {
                if let Some(s) = self.scout.as_mut().filter(|s| s.id == id) {
                    s.url = url;
                    return;
                }
                let button = self.rect_of(Part::Site);
                if let Some(t) = self.tab(id).filter(|t| !t.player) {
                    if t.ahead.is_none() {
                        t.leave(&url);
                    }
                    t.url = url;
                }
                if self.rect_of(Part::Site) != button {
                    self.layout(); // "Not secure" takes more room in the address bar
                }
                self.fit_site(id);
                if self.is_active(id) && unsafe { GetFocus() } != self.edit {
                    self.show_address();
                }
                self.repaint();
            }
            Ev::Title(id, title) => {
                if let Some(s) = self.scout.as_mut().filter(|s| s.id == id) {
                    s.title = title;
                    return;
                }
                if let Some(t) = self.tab(id).filter(|t| !t.player) {
                    t.title = title;
                    // moving around in YouTube or Reddit loads no new page, but does change the title
                    if !t.loading && t.visited != t.url && t.ahead.is_none() {
                        self.remember_visit(id);
                    }
                }
                if self.is_active(id) {
                    self.window_title();
                }
                self.repaint();
            }
            Ev::CanMove(id, back, forward) => {
                if let Some(s) = self.scout.as_mut().filter(|s| s.id == id) {
                    (s.can_back, s.can_forward) = (back, forward);
                    return;
                }
                if let Some(t) = self.tab(id) {
                    (t.can_back, t.can_forward) = (back, forward);
                }
                self.repaint();
            }
            Ev::Icon(id, png) => {
                let icon = web::icon_of(&png, self.px(16), self.theme.dark && web::look_of(&png).0);
                if let Some(s) = self.scout.as_mut().filter(|s| s.id == id) {
                    let url = s.url.clone();
                    let old = std::mem::replace(&mut s.icon, icon);
                    let _ = unsafe { DestroyIcon(old) };
                    self.keep_face(&url, &png);
                    return;
                }
                if let Some(url) = self.tab(id).filter(|t| !t.player).map(|t| t.url.clone()) {
                    self.keep_face(&url, &png);
                }
                let old = self.tab(id).map_or(icon, |t| std::mem::replace(&mut t.icon, icon));
                let _ = unsafe { DestroyIcon(old) };
                self.repaint();
            }
            Ev::Zoomed(id, z) => {
                if let Some(s) = self.scout.as_mut().filter(|s| s.id == id) {
                    s.zoom = z;
                } else {
                    self.zoomed(id, z);
                }
            }
            Ev::Blocked(id) if self.is_active(id) => self.repaint(),
            Ev::Blocked(_) => {}
            Ev::OpenTab(url) => self.open_at(url, How::Tab),
            Ev::OpenAt(url, how) => self.open_at(url, how),
            Ev::OpenAll(urls) => urls.into_iter().for_each(|u| {
                self.add_tab(self.tabs.len(), Kind::Web, u); // loads when the user looks at it
                self.repaint();
            }),
            Ev::AskOpenAll(urls) if urls.len() > 15 => ask(Ask::Confirm { main: format!("Open {} tabs?", urls.len()), more: "They load when you look at them.".into(), yes: "Open", no: "Cancel", then: Ev::OpenAll(urls), other: None }),
            Ev::AskOpenAll(urls) => self.handle(Ev::OpenAll(urls)),
            Ev::ForgetSite(site) => self.forget_history(|e| host(&e.url) == site, "Removed from history."),
            Ev::FindSetting(text) => {
                self.open_list(Kind::Settings);
                if let Some(i) = SECTIONS.iter().position(|s| *s == text) {
                    return self.go_section(i);
                }
                // where it goes back to once the search is cleared
                if let Some(i) = TABLE.iter().find(|i| i.name == text) {
                    self.tabs[self.active].section = i.group.section();
                }
                let _ = unsafe { SetWindowTextW(self.find, &HSTRING::from(text)) };
            }
            Ev::ClearFrom(i) => {
                self.clear_from = i;
                self.refill();
            }
            Ev::Popup(popup, how) if self.other_jar(&popup.url, popup.jar) => {
                let (url, from) = (popup.url.clone(), popup.opener);
                popup.finish(None);
                self.handle(Ev::Elsewhere(from, url, how));
            }
            Ev::Elsewhere(_, url, _) if self.bare => self.open_at(url, How::Tab),
            Ev::Elsewhere(from, url, how) => {
                let id = self.add_from(from, url, how);
                if self.stays_behind(how) {
                    self.start_page(id, None);
                    self.layout();
                } else {
                    self.select_id(id);
                }
            }
            // it asked for a small window of its own
            Ev::Popup(popup, _) if popup.full || popup.size.is_some() && self.on(Setting::Popups) => self.between(Between::Open(New::Popup(popup))),
            Ev::Popup(popup, how) if self.bare => self.send_popup(popup, how),
            Ev::Popup(popup, how) | Ev::Adopt(popup, how) => self.adopt(popup, how),
            Ev::CloseTab(id) if is_panel(id) => self.close_panel(),
            Ev::CloseTab(id) | Ev::CloseAnyway(id) => {
                if let Some(i) = self.place(id) {
                    self.remove_tab(i);
                }
            }
            Ev::FullScreen(id, on) if self.is_active(id) => {
                // a page that leaves full screen must not end the user's own F11
                if on && self.restore.is_none() || !on && self.page_full {
                    self.full_screen(on);
                    self.page_full = on;
                }
            }
            Ev::FullScreen(..) => {}
            Ev::EngineReset => {
                self.drop_ahead();
                self.tabs.iter_mut().for_each(|t| drop(t.drop_page()));
                self.downs_died(None);
                self.close_panel();
                self.engine_close();
                self.select(self.active);
            }
            Ev::NewEngine => {
                self.repaint(); // the dot on the menu
                if !self.store.private || !self.other_kind_runs() {
                    self.say_with("A newer page engine is here, with security fixes.".into(), "Restart pages", Ev::Do(Action::NewEngine));
                }
            }
            Ev::Download(id, op, asking) => {
                self.download_started(id, op, asking);
                // a tab that was only made for this file closes with it: back to the page with the link
                let from = self.tab(id).filter(|t| !t.page().is_some_and(Page::is_there)).map(|t| t.opener);
                if let Some(from) = from.filter(|_| self.is_active(id)) {
                    self.select_id(from);
                }
            }
            Ev::DownloadNews(n) => self.download_news(n),
            Ev::SaveTo(n, to) => self.download_place(n, to),
            Ev::DownloadDo(n, what) => self.download_do(n, what),
            Ev::Idle(id, full, scroll) => {
                if self.tab(id).is_some_and(|t| t.closing) {
                    return self.closing_checked(id, full);
                }
                let looking = self.in_view(id);
                if let Some(t) = self.tab(id).filter(|_| !looking) {
                    t.unsaved = t.typed == Typed::Hidden || t.typed == Typed::Fields && full;
                    t.scroll = scroll;
                    if let Some(p) = t.page() {
                        p.suspend(id);
                    }
                }
            }
            Ev::Frozen(id) => {
                let looking = self.in_view(id);
                if let Some(t) = self.tab(id).filter(|_| !looking) {
                    t.suspended = true;
                    if self.on(Setting::Trim) {
                        self.trim_frozen = true;
                        if let Some(env) = web::engine() {
                            let _ = web::processes(&env);
                        }
                        system::trim_self();
                    }
                }
            }
            Ev::Typed(id, what) => {
                if let Some(t) = self.tab(id) {
                    t.typed = what;
                }
            }
            Ev::PopupRefused(id) => {
                if let Some(site) = self.front().filter(|t| t.id == id && self.news.is_empty()).map(|t| host(&t.url).to_string()) {
                    self.say_with(format!("{site} tried to open a window."), "Allow", Ev::Site(site, SiteDo::Word(sites::POPUPS, true)));
                }
            }
            Ev::OfferKey(id, a) => {
                self.offered = Some((id, a));
                unsafe { SetTimer(Some(self.hwnd), TIMER_KEY, 250, None) };
            }
            Ev::KeyUsed(id, used) => {
                if let Some((_, a)) = self.offered.take_if(|o| o.0 == id).filter(|_| !used) {
                    self.act(a);
                }
            }
            Ev::KeyTimeout => {
                let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_KEY) };
                // no answer: a PDF or a page without scripts
                if let Some((_, a)) = self.offered.take() {
                    self.act(a);
                }
            }
            Ev::Left(h) if h != self.edit => {}
            Ev::Left(_) => {
                // the page may have moved on in the meantime. While this is handled the bar can still have the focus
                let _ = unsafe { SetWindowTextW(self.edit, &HSTRING::from(self.address(false))) };
                self.repaint();
            }
            Ev::OpenExtension(id) => self.open_extension(id),
            Ev::PinExtension(id, on) => self.pin_extension(&id, on),
            Ev::SwitchExtension(id, on) => self.panel_job(Job::Enable(id, on)),
            Ev::ExtensionOptions(id) => self.extension_options(&id),
            Ev::AskRemoveExtension(id) => self.ask_remove_extension(id),
            Ev::Offer(offer) => self.review_offer(offer),
            Ev::AddExtension(dir) => self.add_extension(dir),
            Ev::DiscardOffer(dir) => self.delete_copy(&dir),
            Ev::RemoveExtension(id) => self.panel_job(Job::Remove(id)),
            Ev::ExtensionAdded(res) => {
                match res {
                    Ok(e) => {
                        self.store.again("extensions.txt");
                        let mut list = self.store.extensions.clone();
                        let known = list.iter().any(|x| x.id == e.id);
                        list.retain(|x| x.id != e.id);
                        let text = format!("{} {}.", if known { "Updated" } else { "Added" }, e.name);
                        list.push(e);
                        self.store.set_extensions(list);
                        self.extensions_changed();
                        if self.live().is_some() {
                            self.say_with(text, "Reload page", Ev::Do(Action::Reload));
                        } else {
                            self.say(text);
                        }
                    }
                    Err(e) => tell(format!("The extension could not be added. {e}")),
                }
                self.close_panel();
            }
            Ev::ExtensionRemoved(id) => {
                self.store.again("extensions.txt");
                let (gone, keep): (Vec<_>, Vec<_>) = self.store.extensions.drain(..).partition(|e| e.id == id);
                self.store.set_extensions(keep);
                gone.iter().for_each(|e| self.delete_copy(&e.dir));
                self.store.pin(&id, false);
                self.extensions_changed();
                self.close_panel();
            }
            Ev::ExtensionSwitched(id, on) => {
                self.store.again("extensions.txt");
                let mut list = self.store.extensions.clone();
                list.iter_mut().filter(|e| e.id == id).for_each(|e| e.on = on);
                self.store.set_extensions(list);
                self.extensions_changed();
                self.close_panel();
            }
            Ev::ExtensionFailed => {
                tell("The extension could not be changed. Try again.".into());
                self.close_panel();
            }
            Ev::Cleared(ok) => self.cleared(ok),
            Ev::Wheel(delta, at) => self.wheel(delta, at),
            Ev::WindowWheel(delta, at) => self.window_wheel(delta, at),
            Ev::ScrollBar(code) => self.bar_moved(code),
            Ev::RowHover(p) => self.row_hover(p),
            Ev::RowPress(p) => self.row_press(p),
            Ev::RowSlide(x) => self.slide(x),
            Ev::RowSlid => self.slid(),
            Ev::RowClick(p, how) => self.row_click(p, how),
            Ev::RowRight(p) => {
                if let Some(i) = self.row_at(p).filter(|i| !self.rows[*i].head) {
                    self.select_row(i);
                    self.row_menu(i);
                }
            }
            Ev::Suggest => {
                self.suggest();
                self.aim = None;
                self.warm_up();
                self.soon_ahead();
            }
            Ev::Ahead => self.look_ahead(),
            Ev::Recents if self.drops.is_empty() => self.recents(),
            Ev::Recents => {}
            Ev::HideDrops => self.hide_drops(),
            // Windows also reports a mouse that lies still when the list opens under it
            Ev::DropHover(p) if p == std::mem::replace(&mut self.drop_mouse, p) => {}
            Ev::DropHover(p) => {
                if let Some(i) = self.drop_at(p) {
                    self.select_drop(i);
                }
            }
            Ev::DropClick(p) => {
                if let Some(i) = self.drop_at(p) {
                    if self.on_cross(i, p) {
                        self.select_drop(i);
                        self.forget_drop();
                        // the next one moves up under the mouse, and shows its cross
                        if self.drops.get(i).is_some_and(|r| r.gone.is_some()) {
                            self.select_drop(i);
                        }
                    } else {
                        self.open_drop(i);
                    }
                }
            }
            Ev::Filter(h) if h == self.find && self.front().is_some_and(|t| t.kind != Kind::Notes) => self.fill_list(),
            Ev::Filter(_) => {}
            Ev::RightClick(p) => {
                if let Some(part) = self.part_at(p) {
                    self.part_menu(part);
                }
            }
            Ev::ClosePanel if self.panel_shown => {
                self.close_panel();
                self.focus_page();
            }
            Ev::ClosePanel => {}
            Ev::PanelFits(_, of, fit) => self.panel_fits(&of, fit),
            Ev::PanelLate => self.panel_late(),
            Ev::PageFocus(id) => {
                if self.scout.as_ref().is_some_and(|s| s.id == id) {
                    return;
                }
                self.drop_scout();
                self.end_pull();
                self.close_sound();
                self.close_dark(false);
                self.close_exts(false);
                self.handle(Ev::ClosePanel);
                self.leave_part();
                // a click into the other half
                if let Some(i) = self.place(id).filter(|_| self.beside().contains(&id)) {
                    self.active = i;
                    self.show_address();
                    self.window_title();
                    self.repaint();
                }
            }
            Ev::Channels(found) => self.channels_checked(found),
            Ev::Volume(id, v) => {
                if let Some(t) = self.tab(id) {
                    t.volume = v;
                }
            }
            Ev::Sound(input) => self.sound_event(input),
            Ev::Unmark(input) => self.unmark_event(input),
            Ev::Hover(at, dragging) => self.mouse_over(at, dragging),
            Ev::Click(p, keys, twice) => self.click(p, keys, twice),
            Ev::Released(up) => self.let_go(up),
            Ev::Dropped(at, held) => self.dropped(at, held),
            Ev::Reach(part, press) => self.reach(part, press),
            Ev::MiddleClick(p) => match self.part_at(p) {
                Some(Part::Tab(i) | Part::CloseTab(i) | Part::Mute(i)) => self.close_tab(i),
                Some(Part::Bookmark(i)) => drop(self.store.bookmarks.get(i).map(|b| b.url.clone()).map(|u| self.open_at(u, How::End))),
                Some(Part::Folder(i)) => drop(self.store.folders().get(i).map(|f| f.to_string()).map(|f| self.handle(Ev::OpenFolder(f)))),
                Some(Part::Home) => {
                    self.act(Action::NewTab);
                    self.act(Action::Home);
                    self.front_to_end();
                }
                Some(Part::Reload) => if let Some(id) = self.front().map(|t| t.id) {
                    self.act(Action::On(id, TabDo::Duplicate));
                    self.front_to_end();
                },
                Some(Part::Shield) => self.flip_shield(),
                Some(Part::Dark) => self.flip_dark(),
                _ => {}
            },
            Ev::OpenArg(arg) => self.open_arg(&arg),
            Ev::PageMenu(id, items, at) => {
                if let Some(Ok(at)) = self.tab(id).and_then(|t| Some(t.page()?.on_screen(at))) {
                    self.show_menu(Menu { items: menus::tidy(items), at, right: false, under: None });
                }
            }
            Ev::Chosen(choice, item) => choice.choose(item),
            Ev::Later(url, title) => {
                self.store.bookmark(&url, &title, LATER);
                self.marks_changed();
                self.say_with("Saved to Read later.".into(), "Show", Ev::OpenFolder(LATER.into()));
            }
            Ev::Copy(text, said) => {
                if system::copy(self.hwnd, &text) {
                    self.say(format!("{said}."));
                }
            }
            Ev::SearchFor(words) => self.open_at(store::search(&words, self.store.engine().1), How::Tab),
            Ev::Note(text, from) => drop(self.add_note(&text, &from)),
            Ev::EditNote(old, text) => drop(self.change_notes(|list| list.iter_mut().filter(|n| **n == old).for_each(|n| n.title.clone_from(&text)), None)),
            Ev::AskNote(note) => ask(Ask::Text { label: "Note".into(), text: note.title.clone(), fits: |t| !t.trim().is_empty(), rule: "Type something first.", then: Box::new(move |t| Ev::EditNote(note, t)) }),
            Ev::Bookmark(url, title, folder) => {
                self.store.bookmark(&url, &title, &folder);
                self.marks_changed();
            }
            Ev::RemoveBookmark(url) => {
                let Some(old) = self.store.remove_bookmark(&url) else { return };
                self.undo = Some(Undo::Bookmarks(old));
                self.marks_changed();
                self.say_with("Bookmark removed.".into(), "Undo", Ev::Undo);
            }
            Ev::Started => {
                self.tidy_files();
                self.offer_cut_downs();
                self.finish_forgetting();
                let now = env!("CARGO_PKG_VERSION");
                if self.store.text("seen") != now {
                    self.store.set_text("seen", now);
                    if !self.first_run {
                        self.say_with(format!("Aqualite is now version {now}."), "See what it can do", Ev::Do(Action::Help));
                    }
                }
            }
            Ev::MoveMark(url, by) => {
                self.store.move_bookmark(&url, by);
                self.marks_changed();
            }
            Ev::SortMarks(folder) => {
                let Some(old) = self.store.sort_bookmarks(&folder) else { return };
                self.undo = Some(Undo::Bookmarks(old));
                self.marks_changed();
                self.say_with("Sorted by name.".into(), "Undo", Ev::Undo);
            }
            Ev::RenameBookmark(url, title) => {
                self.store.change_bookmarks(|list| list.iter_mut().filter(|b| b.url == url).for_each(|b| b.title.clone_from(&title)));
                self.marks_changed();
            }
            Ev::MoveUrl(old, new) => {
                let Some(new) = (if new.starts_with("javascript:") { Some(new) } else { resolve(&new, "") }) else { return };
                self.store.change_bookmarks(|list| list.iter_mut().filter(|b| b.url == old).for_each(|b| b.url.clone_from(&new)));
                self.marks_changed();
            }
            Ev::AskBookmark(url, address) => {
                let Some(b) = self.store.bookmarks.iter().find(|b| b.url == url) else { return };
                ask(if address {
                    Ask::Text { label: "Address".into(), text: url.clone(), fits: is_address, rule: "Type an address, such as example.com", then: Box::new(move |t| Ev::MoveUrl(url, t)) }
                } else {
                    Ask::Text { label: "Name".into(), text: b.title.clone(), fits: |t| !t.trim().is_empty(), rule: "Type a name first.", then: Box::new(move |t| Ev::RenameBookmark(url, t)) }
                });
            }
            Ev::AskFolder(url) => ask(Ask::Text { label: "Name of the new folder. A slash puts it inside another: News / Tech".into(), text: String::new(), fits: |t| !t.trim().is_empty(), rule: "Type a name first.", then: Box::new(move |t| Ev::Bookmark(url, String::new(), t)) }),
            Ev::AskRenameFolder(old) => ask(Ask::Text { label: "Name of the folder. A slash puts it inside another: News / Tech".into(), text: old.clone(), fits: |t| !t.trim().is_empty(), rule: "Type a name first.", then: Box::new(move |t| Ev::RenameFolder(old, t)) }),
            Ev::RenameFolder(old, new) => {
                let new = new.split('/').map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(store::INSIDE);
                self.store.change_bookmarks(|list| list.iter_mut().filter(|b| store::within(&b.place, &old)).for_each(|b| b.place = format!("{new}{}", &b.place[old.len()..])));
                if self.folder.as_ref() == Some(&old) {
                    self.folder = Some(new);
                }
                self.marks_changed();
            }
            Ev::RemoveFolder(name) => {
                let Some(old) = self.store.change_bookmarks(|list| list.retain(|b| !store::within(&b.place, &name))) else { return };
                let n = old.len() - self.store.bookmarks.len();
                self.undo = Some(Undo::Bookmarks(old));
                self.folder = None;
                self.marks_changed();
                self.say_with(format!("Removed {name} and its {}.", many(n, "bookmark")), "Undo", Ev::Undo);
            }
            Ev::OpenFolder(name) => {
                self.folder = Some(name);
                self.open_list(Kind::Marks);
            }
            Ev::StarAll(name) => {
                let all: Vec<Entry> = self.tabs.iter().filter(|t| t.is_site()).map(|t| Entry { place: name.clone(), ..Entry::new(&t.url, t.label()) }).collect();
                let n = all.len();
                let saved = self.store.change_bookmarks(|list| {
                    list.retain(|b| b.place != name || !all.iter().any(|a| a.url == b.url));
                    list.extend(all);
                });
                if saved.is_none() {
                    return;
                }
                self.marks_changed();
                self.say_with(format!("Saved {} in {name}.", many(n, "tab")), "Show", Ev::OpenFolder(name));
            }
            Ev::SetText(key, value) => {
                let value = if matches!(key, "downloads" | "backdrop" | "proxy" | "language" | "deepl") || Colour::ALL.iter().any(|c| c.key() == key) || value.trim().is_empty() { value } else { resolve(&value, "").unwrap_or_default() };
                self.store.set_text(key, value.trim());
                if matches!(key, "proxy" | "language") {
                    self.say("It works from the next start of Aqualite.".into());
                }
                if key == "search" {
                    self.store.set(Setting::Engine, crate::settings::OWN_ENGINE);
                }
                if key == Colour::Accent.key() {
                    self.store.set(Setting::Accent, if value.trim().is_empty() { 0 } else { OWN_ACCENT });
                }
                if Colour::ALL.iter().any(|c| c.key() == key) {
                    self.trying = None;
                    self.load_theme();
                }
                self.apply_settings();
                self.refill();
            }
            Ev::SaveLook(name) => self.save_look(&name),
            Ev::AskLook(old) => ask(Ask::Text { label: "Name of the theme".into(), text: old.clone(), fits: |t| !t.trim().is_empty(), rule: "Type a name first.", then: Box::new(move |t| Ev::RenameLook(old, t)) }),
            Ev::RenameLook(old, new) => self.rename_look(&old, &new),
            Ev::TryColour(c, card) => {
                self.trying = c;
                self.load_colours();
                for h in [self.hwnd, self.edit, self.find, self.list, self.notice] {
                    let _ = unsafe { InvalidateRect(Some(h), None, false) };
                }
                if self.trying.is_some() {
                    let _ = unsafe { PostMessageW(Some(card), WM_APP, WPARAM(0), LPARAM(0)) };
                }
            }
            Ev::NewGroup(ids, name) => self.new_group(ids, name),
            Ev::News(n) => self.news_came(n),
            Ev::MarkRead(url, read) => {
                let time = if read { now() } else { 0 };
                self.store.change_bookmarks(|list| list.iter_mut().filter(|b| b.url == url).for_each(|b| b.time = time));
                self.refill();
            }
            Ev::AskTag(url) => {
                let text = self.store.tag(&url).to_string();
                ask(Ask::Text { label: "A note, or words to find this by".into(), text, fits: |_| true, rule: "", then: Box::new(move |t| Ev::Tag(url, t)) });
            }
            Ev::Tag(url, text) => {
                self.store.set_tag(&url, text.trim());
                self.refill();
            }
            Ev::CopyKept(ok) => {
                if ok { self.say_with("Saved to Read later, with a copy to read offline.".into(), "Show", Ev::OpenFolder(LATER.into())) } else { self.say("The copy could not be saved.".into()) }
            }
            Ev::AddEngine(e) => {
                let key = e.place.clone();
                let added = self.change_engines(|list| {
                    list.retain(|o| o.place != e.place);
                    list.push(e);
                });
                if added {
                    self.say(format!("Type :{key} and what you look for."));
                }
            }
            Ev::SearchMenu(words) => self.search_menu(Some(words)),
            Ev::DropRight(p) => {
                if let Some(i) = self.drop_at(p) {
                    self.select_drop(i);
                    self.search_menu(None);
                }
            }
            Ev::NameTab(id, name) => {
                if let Some(t) = self.tab(id) {
                    t.name = name.trim().into();
                }
                self.window_title();
                self.repaint();
            }
            Ev::OpenGroup(folder) => {
                let all: Vec<Entry> = self.store.bookmarks.iter().filter(|b| b.place == folder).cloned().collect();
                self.handle(Ev::OpenPages(all, store::leaf(&folder).into()));
            }
            Ev::Cookies(list) => self.cookies_known(list),
            Ev::Certificate(der) => self.between(Between::Certificate(der)),
            Ev::Lend(site, kind) => {
                self.site_do(site.clone(), SiteDo::Permit(kind, Some(true)));
                self.lend(&site::origin(&site), kind, self.jar_here());
            }
            Ev::SoundAgain => self.sound_again(),
            Ev::Say(text) => self.say(text),
            Ev::SetLists(text) => {
                let lists: Vec<&str> = text.split_whitespace().filter(|u| u.starts_with("https://")).collect();
                store::save_file(&self.dir.join(shield::OWN_LISTS), &lists.join("\n"));
                self.refill();
                crate::update_filters(true);
            }
            Ev::ReaderSet(text) => if tools::reader_options(&text).is_some() {
                self.store.set_text("reader", &text);
            },
            Ev::ReadPicture(png) => self.read_picture(png),
            Ev::TranslateText(words) => {
                let (key, id, to) = (self.store.text("deepl").to_string(), self.front().map_or(0, |t| t.id), crate::deepl::language(&locale()));
                if key.is_empty() {
                    self.translate_words(words);
                } else {
                    crate::in_background(self.hwnd, move || Some(News::Translated(id, crate::deepl::translate(&key, &words, &to))));
                }
            }
            Ev::TranslationShown(_, n, page, around) => self.translation_shown(n, page, around),
            Ev::TranslateAs(id, asked) => self.translate_as(id, &asked),
            Ev::Translated(id, answer) if id == self.engine.id => self.live_answer(&answer),
            Ev::Parsed(id) => self.live_next(id),
            Ev::Drawn(id) => self.drawn(id),
            Ev::ShowNow(id) => self.arrived(id, Page::arrive),
            Ev::LiveTexts(id, word) => self.live_texts(id, &word),
            Ev::LiveAs(page, lang) => self.live_as(page, lang),
            Ev::LiveAlways(lang) => self.live_always(lang),
            Ev::LiveOff(id) => self.live_off(id),
            Ev::LiveMenu => {
                let items = self.live_items();
                self.menu_under(Part::Translate, false, items);
            }
            Ev::Translated(_, answer) => self.translated(&answer),
            Ev::Wallpaper(url) => self.wallpaper(url),
            Ev::HideButton(name) => self.hide_button(name),
            Ev::EditFile(p) => if !system::edit_file(&p) {
                self.handle(Ev::ShowFile(p));
            },
            Ev::Tone(id, tone) => {
                if let Some(t) = self.tab(id) {
                    t.sound.tone = tone;
                }
                self.apply_sound(id);
            }
            Ev::ToJar(id, jar) => self.move_to_jar(id, jar),
            Ev::Beside(id, jar) => self.open_beside(id, jar),
            Ev::NewIn(jar) => self.new_in_jar(jar),
            Ev::AskJar(jar) => ask(Ask::Text { label: "Name of the separate login, such as Work".into(), text: String::new(), fits: |t| !t.trim().is_empty(), rule: "Type a name first.", then: Box::new(move |t| if jar == 0 { Ev::NameJar(0, t) } else { Ev::NameJar(jar, t) }) }),
            Ev::NameJar(0, name) => self.add_jar(name),
            Ev::NameJar(jar, name) => self.rename_jar(jar, name),
            Ev::AskJarGone(jar) => ask(Ask::Confirm { main: "Delete this separate login from Aqualite?".into(), more: "Its tabs close, and you are signed out everywhere with it.".into(), yes: "Delete", no: "Keep", then: Ev::DeleteJar(jar), other: None }),
            Ev::DeleteJar(jar) => self.delete_jar(jar),
            Ev::JarGone(jar) => self.close_jar(jar),
            Ev::AlwaysJar(site, jar) => {
                for (i, w) in boxes::WORDS.iter().enumerate().skip(1) {
                    sites::with(|s| s.set(&site, w, i == jar as usize));
                }
            }
            Ev::DockSite(url) => self.dock_site(url),
            Ev::Profile(name) => {
                let exe = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(if name.is_empty() { vec![] } else { vec!["--profile", &name] }).spawn());
                if exe.is_err() {
                    tell("The profile could not be opened. Try again.".into());
                }
            }
            Ev::ProfileLink => {
                let name = self.profile().to_string();
                let ok = system::profile_shortcut(&name).is_ok();
                self.say(if ok { "There is a shortcut on the desktop now." } else { "The shortcut could not be made." }.into());
            }
            Ev::AskKey(a) => {
                let Some(c) = commands::command(a) else { return };
                ask(Ask::Text { label: format!("Shortcut for \"{}\", such as Ctrl+Shift+K or F8", c.name), text: c.key().into(), fits: |t| commands::tidy_key(t).is_some(), rule: "Use Ctrl, Alt or an F key, and none that Windows needs.", then: Box::new(move |t| Ev::SetKey(a, Some(t))) });
            }
            Ev::SetKey(a, key) => {
                let Some(c) = commands::command(a) else { return };
                let key = key.map(|k| commands::tidy_key(&k).unwrap_or_default());
                let had = key.as_deref().filter(|k| !k.is_empty()).and_then(commands::owner).filter(|o| o.act != a);
                let changed = self.store.change("keys.txt", |list| {
                    list.retain(|e| e.url != c.id());
                    list.extend(key.map(|k| Entry::new(c.id(), k)));
                });
                let Some((_, list)) = changed else { return };
                commands::set_own(&list);
                self.refill();
                if let Some(o) = had {
                    self.say(format!("\"{}\" had this shortcut before and lost it.", o.name));
                }
            }
            Ev::DownsAgain(ids) => ids.into_iter().for_each(|id| self.download_do(id, DownDo::Again)),
            Ev::RowDrag(p) => {
                self.drop_ahead();
                if let Some(what) = self.row_at(p).and_then(|i| self.draggable(i)) {
                    self.between(Between::Drag(what));
                }
            }
            Ev::ExportHistory(p) => {
                let ok = store::write_file(&p, &pages::history_table(&self.store.history));
                self.saved(ok.then_some(p), "History saved.");
            }
            Ev::OpenPages(all, folder) => {
                let ids: Vec<u32> = all.into_iter().map(|b| {
                    let id = self.add_tab(self.tabs.len(), Kind::Web, b.url);
                    if let Some(t) = self.tab(id) {
                        (t.title, t.group) = (b.title, 0);
                    }
                    id
                }).collect();
                if let Some(first) = ids.first().copied() {
                    self.new_group(ids, folder);
                    self.select_id(first);
                }
            }
            Ev::Parked(on) => {
                self.parked = on;
                self.on_minimise_change();
                self.layout();
                if !on {
                    self.focus_page();
                }
            }
            Ev::Peek => self.peek(),
            Ev::RenameGroup(id, name) => {
                self.groups.iter_mut().filter(|g| g.id == id).for_each(|g| g.name.clone_from(&name));
                self.repaint();
            }
            Ev::OpenFile(p) => self.open_at(store::file_url(&p.to_string_lossy()), How::Tab),
            Ev::ImportFile(p) => self.import("the file", &p),
            Ev::ImportPasswords(p) => self.import_passwords(&p),
            Ev::Export(p) => {
                let ok = store::write_file(&p, &self.store.export());
                self.saved(ok.then_some(p), "Bookmarks saved.");
            }
            Ev::Backup(p) => self.backup(&p),
            Ev::Restore(p) => self.restore_backup(&p),
            Ev::ClearNow => self.clear_now(),
            Ev::Site(site, what) => self.site_do(site, what),
            Ev::Permits(list) => {
                self.permits = list;
                self.job_done();
                if let Some(url) = self.site_menu.take() {
                    self.show_site_menu(&url);
                }
                self.refill();
            }
            Ev::PermitSet => {
                self.in_jar(self.jar_here(), |p| p.permits());
                self.job_done();
            }
            Ev::JobDone => self.job_done(),
            Ev::Processes(list) => self.processes_known(list),
            Ev::Answer(id, tool, v) => self.tool_answer(id, tool, v),
            Ev::HidePart(id, from, part) => self.hide_part(id, &from, &part),
            Ev::Saved(file, picture) => {
                if let Some(bmp) = file.as_ref().filter(|_| picture).and_then(|f| web::load_picture(f)) {
                    system::copy_picture(self.hwnd, bmp);
                }
                match file {
                    Some(p) if picture => self.say_with("Screenshot saved and copied.".into(), "Draw on it", Ev::EditFile(p)),
                    file => self.saved(file, "Page saved."),
                }
            }
            Ev::ShowFile(p) => {
                if !system::show_file(&p) {
                    self.say("The file was moved or deleted.".into());
                }
            }
            Ev::Copied(id) => self.check_clipboard(id),
            Ev::Gesture(id, a, by) if self.is_active(id) && self.on(by) => self.act(a),
            Ev::Gesture(..) => {}
            Ev::Undo => self.undo(),
            Ev::Layout => {
                self.hide_drops();
                self.on_minimise_change();
                self.layout();
                self.tip_again();
                if self.front().is_some_and(|t| t.kind == Kind::Home) && !self.minimised() && self.room != self.home_room() {
                    self.refill();
                }
                self.unhush();
            }
            Ev::Moved => {
                for p in self.tabs.iter().filter(|t| self.in_view(t.id)).filter_map(Tab::page) {
                    let _ = unsafe { p.ctrl.NotifyParentWindowPositionChanged() };
                }
            }
            // by now the address bar may have been clicked, and it keeps the focus
            Ev::Focus if unsafe { GetFocus() } != self.hwnd || self.focus.is_some() => {}
            Ev::Focus if self.keep_sound_focus() => {}
            Ev::Focus => self.focus_page(),
            Ev::Theme => {
                self.load_theme();
                self.sync_pages(); // the accent of Windows may be another one
            }
            Ev::PaintEdit(h) => drop(unsafe { InvalidateRect(Some(h), None, false) }),
            Ev::Repaint => {
                self.repaint();
                let _ = unsafe { InvalidateRect(Some(self.list), None, false) };
            }
            Ev::Tick => self.tick(),
            Ev::SleepCheck => {
                let full_tick = self.sleep_ticks % 4 == 0;
                self.sleep_ticks = self.sleep_ticks.wrapping_add(1);
                self.set_times();
                self.sleep_idle_tabs();
                if !full_tick {
                    return;
                }
                if crate::dark::with(|p| p.flag_at("automation/enabled")) {
                    let before = self.applied.get();
                    self.sync_pages(); // the hour may have come
                    if self.applied.get() != before {
                        self.repaint();
                    }
                }
                self.take_back(now());
                self.look_at_followed();
                self.engine_rest();
                if self.on(Setting::Twitch) && !self.store.private {
                    self.look_for_streams();
                }
                if let Some(env) = web::engine().filter(|_| self.on(Setting::Limit)) {
                    let _ = web::processes(&env); // answers with what each of them uses
                }
                self.between(Between::Save);
            }
            Ev::NoticeOver => self.notice_over(),
            Ev::UpdateCheck => {
                // a test copy must stay the version that is being tested
                if self.on(Setting::Update) && !self.store.private && std::env::var_os("AQUALITE_QUIET").is_none() {
                    crate::check_update(false);
                }
            }
            Ev::ExtensionCheck => {
                if self.on(Setting::ExtUpdate) && self.on(Setting::RunExt) {
                    self.update_extensions(false);
                }
            }
            Ev::Updated(found, asked) => {
                let text = match found {
                    update::Found::Newest => "You have the newest version.".into(),
                    update::Found::Failed(why) => return if asked { tell(why.into()) },
                    update::Found::Ready(v) => {
                        let text = format!("Aqualite {v} is ready for the next start.");
                        if self.update.replace(v.clone()) != Some(v) {
                            self.refill();
                        }
                        text
                    }
                };
                if asked {
                    self.say(text);
                }
            }
            Ev::Close => self.ask_to_leave(false),
            Ev::Shutdown => self.shut_down(),
            Ev::Leave => {
                self.drop_ahead();
                self.tabs.iter_mut().for_each(|t| drop(t.drop_page()));
                self.show_mate();
                let _ = unsafe { DestroyWindow(self.hwnd) };
            }
        }
    }

    fn act(&mut self, a: Action) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        let id = tab.id;
        // pages that aren't there (yet) can be tried again
        if a == Action::Reload && tab.kind == Kind::Web && matches!(tab.view, View::None) {
            return self.select(self.active);
        }
        if let Some(why) = self.obstacle(a) {
            return self.say(why.into());
        }
        if self.bare && a.needs_tabs() {
            return self.send_to_normal(Ev::Do(a), New::Blank);
        }
        let page = self.live();
        let on_page = |f: &dyn Fn(&Page)| if let Some(p) = page { f(p) };
        match a {
            Action::NewTab => {
                let id = self.add_tab(self.new_place(), Kind::Home, String::new());
                self.select_id(id);
            }
            Action::CloseTab if tab.pinned => self.say_with("Pinned tabs stay open.".into(), "Unpin", Ev::Do(Action::On(id, TabDo::Pin))),
            Action::CloseTab => self.close_tab(self.active),
            Action::Reopen => self.reopen(),
            Action::NextTab | Action::PrevTab if self.on(Setting::LastUsed) => {
                let last = (0..self.tabs.len()).filter(|i| *i != self.active).max_by_key(|i| self.tabs[*i].last_used);
                if let Some(i) = last {
                    self.select(i);
                }
            }
            Action::NextTab => self.select((self.active + 1) % self.tabs.len()),
            Action::PrevTab => self.select((self.active + self.tabs.len() - 1) % self.tabs.len()),
            Action::Tab(i) if i < self.tabs.len() => self.select(i),
            Action::Tab(_) => {}
            Action::LastTab => self.select(self.tabs.len() - 1),
            Action::MoveTab(by) => {
                let to = (self.active as i32 + by).clamp(0, self.tabs.len() as i32 - 1) as usize;
                self.move_tab(self.active, to);
            }
            Action::Pin => self.act(Action::On(id, TabDo::Pin)),
            Action::Mute => self.change_front(Volume::toggle),
            Action::MuteAll => {
                let all: Vec<u32> = self.tabs.iter().filter(|t| t.sound.playing).map(|t| t.id).collect();
                self.say(if all.is_empty() { "No tab plays sound.".into() } else { format!("Muted {}.", many(all.len(), "tab")) });
                all.into_iter().for_each(|id| self.change_sound(id, |v| v.mute(true)));
            }
            Action::Unload => {
                let seen: Vec<u32> = self.beside().iter().copied().chain([id]).chain(self.docked()).collect();
                let busy: Vec<u32> = self.busy_tabs();
                let mut n = 0;
                for t in self.tabs.iter_mut().filter(|t| !seen.contains(&t.id) && t.page().is_some_and(|p| !p.playing()) && !busy.contains(&t.id) && t.typed == Typed::Nothing) {
                    t.drop_page();
                    n += 1;
                }
                self.say(if n == 0 { "Nothing to unload.".into() } else { format!("Unloaded {}.", many(n, "tab")) });
                self.repaint();
            }
            Action::NewJar => self.handle(Ev::AskJar(0)),
            Action::FleetingTab => {
                let jar = self.fleeting();
                self.new_in_jar(jar);
            }
            Action::Dock => self.toggle_dock(),
            Action::NewProfile => ask(Ask::Text { label: "Name of the profile. It has its own bookmarks, history, sign-ins and settings".into(), text: String::new(), fits: |t| boxes::profile_name(t).is_some(), rule: "Use letters and numbers.", then: Box::new(|t| Ev::Profile(boxes::profile_name(&t).unwrap_or_default())) }),
            Action::CopyDetails => {
                use std::os::windows::process::CommandExt;
                let windows = std::process::Command::new("cmd").args(["/c", "ver"]).creation_flags(0x0800_0000).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
                let names: Vec<&str> = self.store.extensions.iter().map(|e| e.name.as_str()).collect();
                let text = format!("Aqualite {}\r\nWebView2 {}\r\n{windows}\r\nChanged settings: {}\r\nExtensions: {}", env!("CARGO_PKG_VERSION"), web::engine_version(), self.store.settings.changed(), names.join(", "));
                self.handle(Ev::Copy(text, "Details copied. No addresses are in them."));
            }
            Action::WithWindows => {
                let on = !system::starts_with_windows("Software");
                let done = system::start_with_windows("Software", on, self.profile()).is_ok();
                self.refill();
                self.say(match (done, on) { (false, _) => "Windows did not allow it.", (_, true) => "Aqualite opens when you sign in to Windows.", _ => "Aqualite no longer opens by itself." }.into());
            }
            Action::SetProxy => ask(Ask::Text { label: "Proxy, such as 127.0.0.1:8080 or socks5://host:1080. Empty for the one of Windows. Block lists and updates go without it".into(), text: self.store.text("proxy").into(), fits: |t| t.trim().is_empty() || web::good_proxy(t.trim()), rule: "Type an address and a port, like 127.0.0.1:8080", then: Box::new(|t| Ev::SetText("proxy", t)) }),
            Action::SetLanguage => ask(Ask::Text { label: "Language that websites are asked for, such as en-GB or de. Empty for the one of Windows".into(), text: self.store.text("language").into(), fits: |t| t.trim().is_empty() || web::good_language(t.trim()), rule: "Use a short code, like en-GB", then: Box::new(|t| Ev::SetText("language", t)) }),
            Action::SetDeepl => self.ask_deepl(),
            Action::SideBySide => self.side_by_side(),
            Action::SwapSides => {
                match self.pair.as_mut().map(Split::turn) {
                    Some(()) => self.layout(),
                    None => self.say("Show two tabs side by side first.".into()),
                }
            }
            Action::SplitWider(by) => {
                if let Some(p) = &mut self.pair {
                    p.wide = (p.wide as i32 + by).clamp(200, 800) as u16;
                }
                self.layout();
            }
            Action::Stack => {
                match &mut self.pair {
                    Some(p) => p.rows = !p.rows,
                    None => return self.say("Show two tabs side by side first.".into()),
                }
                self.layout();
            }
            Action::NameTab => self.tab_do(id, TabDo::Name),
            Action::NewSpace => ask(Ask::Text { label: "Name of the workspace. The tabs of this one stay hidden while you are there".into(), text: String::new(), fits: |t| !t.trim().is_empty(), rule: "Type a name first.", then: Box::new(|n| Ev::Between(Between::NewSpace(n))) }),
            Action::NextSpace => self.between(Between::NextSpace),
            Action::Spaces => self.spaces_menu(),
            Action::ToggleSide => self.act(Action::Set(Setting::Side, !self.on(Setting::Side) as usize)),
            Action::ToggleBar => self.act(Action::Set(Setting::Bar, !self.on(Setting::Bar) as usize)),
            Action::SortTabs => {
                let site = |t: &Tab| (t.kind != Kind::Web, host(&t.url).trim_start_matches("www.").to_string());
                self.tabs.sort_by_key(site);
                self.tidy_tabs(id);
            }
            Action::CloseSame => {
                let mut seen = std::collections::HashSet::from([tab.url.clone()]);
                let gone: Vec<u32> = self.tabs.iter().filter(|t| t.id != id && !t.pinned && t.is_site() && !seen.insert(t.url.clone())).map(|t| t.id).collect();
                if gone.is_empty() { self.say("No duplicate tabs.".into()) } else { self.close_many(gone) }
            }
            Action::ReloadAll => self.tabs.iter().filter_map(Tab::page).for_each(|p| drop(unsafe { p.wv.Reload() })),
            Action::CopyAll => {
                let all: Vec<&str> = self.tabs.iter().filter(|t| t.is_site()).map(|t| t.url.as_str()).collect();
                self.handle(Ev::Copy(all.join("\r\n"), "Addresses copied"));
            }
            Action::On(id, what) if self.picked.len() > 1 && self.picked.contains(&id) => self.tabs_do(id, what),
            Action::On(id, what) => self.tab_do(id, what),
            Action::OnGroup(id, what) => self.group_do(id, what),
            Action::Back if tab.can_back => on_page(&|p| drop(unsafe { p.wv.GoBack() })),
            Action::Back => {
                let t = &mut self.tabs[self.active];
                // `leave` takes it off the list on arrival. Without it there, the page that is left would come on the list
                if let Some(url) = t.trail.last().cloned() {
                    match t.page() {
                        // takes the place of this page, so the engine doesn't think it could go "back" here
                        Some(p) => p.run(&format!("location.replace({})", serde_json::Value::from(url.as_str()))),
                        None => self.open(url),
                    }
                }
            }
            Action::Forward => on_page(&|p| drop(unsafe { p.wv.GoForward() })),
            Action::Stop => on_page(&|p| drop(unsafe { p.wv.Stop() })),
            Action::Reload => on_page(&|p| drop(unsafe { p.wv.Reload() })),
            Action::HardReload => on_page(&|p| p.command("Page.reload", r#"{"ignoreCache":true}"#)),
            Action::Home => {
                let home = self.store.text("home").to_string();
                if !home.is_empty() {
                    return self.open(home);
                }
                if tab.kind != Kind::Home {
                    let t = &mut self.tabs[self.active];
                    t.leave("");
                    drop(t.drop_page());
                    (t.kind, t.url, t.title) = (Kind::Home, String::new(), String::new());
                    let _ = unsafe { DestroyIcon(std::mem::take(&mut t.icon)) };
                }
                self.select(self.active);
            }
            Action::Print => on_page(&|p| p.print()),
            Action::SavePage => on_page(&|p| p.save_page()),
            Action::SavePdf => {
                if let (Some(p), Some(to)) = (page, self.free_name(&system::folder(&FOLDERID_Downloads), tab.label(), "pdf")) {
                    p.save_pdf(to);
                }
            }
            Action::Shot | Action::ShotFull => {
                if let (Some(p), Some(to)) = (page, self.picture_file()) {
                    p.shot(a == Action::ShotFull, to);
                }
            }
            Action::Find if tab.kind != Kind::Web => {
                if tab.kind.hint().is_some() {
                    let _ = unsafe { SetFocus(Some(self.find)) };
                }
            }
            Action::Find => {
                if let (Some(p), Some(env)) = (page, web::engine()) {
                    p.focus();
                    p.find(&env);
                }
            }
            Action::Reader | Action::ReadAloud | Action::Pip | Action::ShotPart | Action::ReadPart | Action::PickColour | Action::Seek(_) | Action::Speed(_) | Action::AllowCopy | Action::Unstick | Action::PageInfo | Action::HidePart => self.use_tool(a),
            Action::Translate => self.translate_page(),
            Action::DarkPage => {
                let url = tab.url.clone();
                self.site_do(url, SiteDo::Dark);
            }
            Action::DarkAll => self.darken_all(),
            Action::DarkMenu => self.dark_menu(),
            Action::PlayPause => self.play_pause(),
            Action::CopyTitled => self.handle(Ev::Copy(format!("{}\r\n{}", tab.label(), tools::clean_url(&tab.url)), "Name and address copied")),
            Action::Share => {
                let (title, url) = (tab.label().to_string(), tools::clean_url(&tab.url));
                self.between(Between::Share(title, url));
            }
            Action::Follow => {
                let (url, title) = (tab.url.clone(), tab.label().to_string());
                if self.store.private { self.say("A private window doesn't keep that.".into()) } else { self.follow_page(url, title) }
            }
            Action::Glass => {
                self.glass = !self.glass;
                self.shine();
            }
            Action::ShowButtons => self.handle(Ev::SetText("hidden", String::new())),
            Action::CopyClean => self.handle(Ev::Copy(tools::clean_url(&tab.url), "Address copied")),
            Action::Qr => {
                let (url, at) = (tools::clean_url(&tab.url), self.active + 1);
                let id = self.add_tab(at, Kind::Qr, url);
                self.select_id(id);
            }
            Action::Archive => self.open_at(format!("https://web.archive.org/web/{}", tab.url), How::Tab),
            Action::Source => self.open_at(format!("view-source:{}", tab.url), How::Tab),
            Action::SearchHere => {
                let text = format!("site:{} ", host(&tab.url).trim_start_matches("www."));
                self.type_address(&text);
            }
            Action::SiteMenu => {
                self.site_menu = Some(tab.url.clone());
                self.in_jar(tab.jar, |p| p.permits());
            }
            Action::ShieldMenu => self.shield_menu(),
            Action::ZoomIn | Action::ZoomOut | Action::ZoomReset => self.step_zoom(a),
            Action::DevTools => on_page(&|p| p.dev_tools()),
            Action::EngineTasks => on_page(&|p| p.engine_tasks()),

            Action::OpenAddress => {
                self.act(Action::FocusAddress);
                self.recents();
            }
            Action::FocusAddress if self.restore.is_some() => {
                self.full_screen(false); // the address bar isn't there in full screen
                self.act(a);
            }
            Action::FocusAddress => unsafe {
                self.leave_part();
                if GetFocus() != self.edit {
                    let _ = SetWindowTextW(self.edit, &HSTRING::from(self.address(true)));
                }
                let _ = SetFocus(Some(self.edit));
                SendMessageW(self.edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            },
            Action::Palette => self.type_address(">"),
            Action::PasteGo => match system::pasted(self.hwnd).and_then(|t| resolve(t.lines().next().unwrap_or(""), self.store.engine().1)) {
                Some(url) => self.open(url),
                None => self.say("Copy an address first.".into()),
            },
            Action::FocusPage => self.focus_page(),
            // the list isn't there after Ctrl+L, Ctrl+T or Escape: the arrow brings it, as in other browsers
            Action::NextDrop | Action::PrevDrop if self.drops.is_empty() => {
                if window_text(self.edit) == self.address(true) {
                    self.recents();
                } else {
                    self.suggest();
                }
                if !self.drops.is_empty() {
                    self.select_drop(if a == Action::NextDrop { 0 } else { self.drops.len() - 1 });
                } else if a == Action::NextDrop {
                    self.focus_page();
                }
            }
            Action::NextDrop | Action::PrevDrop => {
                // the one that Enter opens looks chosen already, so the first arrow goes on from there
                let (n, now) = (self.drops.len(), self.selected_drop().or(self.drops[0].enter.then_some(0)));
                self.select_drop(match (now, a == Action::NextDrop) {
                    (None, true) => 0,
                    (None, false) => n - 1,
                    (Some(i), true) => (i + 1) % n,
                    (Some(i), false) => (i + n - 1) % n,
                });
            }
            Action::DropDrop => self.forget_drop(),
            Action::Go if self.selected_drop().is_some() => drop(self.selected_drop().map(|i| self.open_drop(i))),
            // "@tabs mail" is no address: Enter takes the first one found
            Action::Go if window_text(self.edit).starts_with('@') && self.drops.first().is_some_and(|r| r.enter) => self.open_drop(0),
            Action::Go => {
                if let Some(url) = self.typed_address() {
                    self.open(self.store.known(&url).0);
                }
            }
            Action::GoNewTab => {
                if let Some(url) = self.typed_address() {
                    self.open_at(self.store.known(&url).0, How::Tab);
                    self.focus_page();
                }
            }
            Action::SearchMenu => self.search_menu(None),
            Action::AddSearch => self.add_search(),
            Action::GoCom(end) => {
                let text = window_text(self.edit);
                let name = text.trim();
                if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '-') {
                    self.open(format!("https://www.{name}{end}"));
                } else {
                    self.act(Action::Go);
                }
            }
            Action::CancelEdit if self.selected_drop().is_some() => self.hide_drops(),
            Action::CancelEdit => {
                self.drop_ahead();
                self.hide_drops();
                self.show_address();
                self.focus_page();
            }

            Action::Star => {
                let (url, title) = (tab.url.clone(), tab.label().to_string());
                self.hover = None; // the tooltip has to change too
                if self.store.is_bookmarked(&url) {
                    return if !self.close_unmark() { self.ask_unmark(url, title) };
                }
                self.store.bookmark(&url, &title, "");
                self.marks_changed();
                self.say_with("Bookmarked.".into(), "Change...", Ev::Site(url, SiteDo::Marked));
            }
            Action::Later => {
                let (url, title) = (tab.url.clone(), tab.label().to_string());
                self.handle(Ev::Later(url, title));
                if self.on(Setting::Offline) {
                    self.keep_copy();
                }
            }
            Action::KeepCopy => {
                self.act(Action::Later);
                self.keep_copy();
            }
            Action::SaveHistory => ask(Ask::Save { name: "History.csv".into(), folder: None, then: Box::new(Ev::ExportHistory), other: None }),
            Action::Dedupe => {
                let Some(old) = self.store.remove_doubles() else { return };
                let n = old.len() - self.store.bookmarks.len();
                if n == 0 {
                    return self.say("No duplicate bookmarks.".into());
                }
                self.undo = Some(Undo::Bookmarks(old));
                self.marks_changed();
                self.say_with(format!("Removed {}.", many(n, "duplicate")), "Undo", Ev::Undo);
            }
            Action::Backdrop if self.store.text("backdrop").is_empty() => ask(Ask::File { title: "Choose a picture for the home page".into(), kinds: "*.jpg;*.jpeg;*.png;*.bmp;*.gif;*.tif", then: Box::new(|p| Ev::SetText("backdrop", p.to_string_lossy().into())) }),
            Action::Backdrop => self.handle(Ev::SetText("backdrop", String::new())),
            Action::StarAll => {
                let day = pages::date(now());
                ask(Ask::Text { label: "Bookmark all tabs in the folder".into(), text: format!("Tabs {day}"), fits: |t| !t.trim().is_empty(), rule: "Type a name first.", then: Box::new(Ev::StarAll) });
            }
            Action::Bookmarks => {
                self.folder = None;
                self.open_list(Kind::Marks);
            }
            Action::History => self.open_list(Kind::History),
            Action::Downloads => self.open_list(Kind::Downloads),
            Action::Notes => self.open_list(Kind::Notes),
            Action::Settings => self.open_list(Kind::Settings),
            Action::ManageExtensions => self.open_list(Kind::Extensions),
            Action::Help => self.open_list(Kind::Help),
            Action::Memory => {
                self.open_list(Kind::Memory);
                self.tick();
            }
            Action::Permissions => {
                self.open_list(Kind::Permissions);
                self.with_page(|p| p.permits());
            }
            Action::CookiesPage => {
                self.open_list(Kind::Cookies);
                self.ask_cookies();
            }
            Action::Check => self.open_list(Kind::Check),
            Action::QuietNotes => {
                let quiet = !web::QUIET.get();
                web::QUIET.set(quiet);
                self.say(if quiet { "No notifications until the next start, or until you choose this again." } else { "Notifications show again." }.into());
            }
            Action::Panic => self.between(Between::Panic),
            Action::LockPrivate if self.store.private => self.between(Between::Lock),
            Action::LockPrivate => self.say("Do this in a private window.".into()),
            Action::NormalWindow => self.start_program(&["--normal"]),
            Action::Certificate => {
                let at = site::origin(&tab.url);
                on_page(&|p| p.certificate(&at));
            }
            Action::FreeTab => {
                let on = shield::with(|s| { let on = !s.is_free(id); s.set_free(id, on); on });
                self.act(Action::Reload);
                self.say(if on { "Ads are allowed in this tab until you close it." } else { "Ads are blocked in this tab again." }.into());
            }
            Action::OwnLists => {
                let file = self.dir.join(shield::OWN_LISTS);
                let Some(now) = store::read_file(&file) else { return store::not_saved(&file) }; // what is typed would take its place
                ask(Ask::Text { label: "Addresses of block lists, with a space between them".into(), text: now.split_whitespace().collect::<Vec<_>>().join(" "), fits: |t| t.split_whitespace().all(|u| u.starts_with("https://")), rule: "Each has to start with https://", then: Box::new(Ev::SetLists) });
            }
            Action::ClearData if self.store.private => tell("Close this private window to clear everything in it.".into()),
            Action::ClearData => self.open_list(Kind::Clear),
            Action::ClearFrom => self.clear_menu(),
            Action::ClearNow => self.ask_clear(),

            // the private ones are another program, so nothing of them can end up in the normal ones
            Action::NewWindow if self.store.private => self.start_program(&["--window"]),
            Action::PrivateWindow if !self.store.private => self.start_program(&["--private"]),
            Action::NewWindow | Action::PrivateWindow => self.between(Between::Open(New::Blank)),
            Action::Gather => self.between(Between::Gather),
            Action::CloseWindow => self.ask_to_leave(false),
            Action::NameWindow => ask(Ask::Text { label: "Name of this window. It is shown in the taskbar".into(), text: self.name.clone(), fits: |_| true, rule: "", then: Box::new(Ev::NameWindow) }),
            Action::DropDrag => {
                let _ = unsafe { ReleaseCapture() };
                self.drop_drag();
            }
            Action::FullScreen => {
                self.full_screen(self.restore.is_none());
                if self.restore.is_some() {
                    self.say("Press F11 to leave full screen.".into());
                }
            }
            Action::OnTop => {
                self.on_top = !self.on_top;
                let to = if self.on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
                let _ = unsafe { SetWindowPos(self.hwnd, Some(to), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
                self.say(if self.on_top { "This window stays on top." } else { "This window no longer stays on top." }.into());
            }
            Action::OpenFile => ask(Ask::File { title: "Open a file".into(), kinds: "*.*", then: Box::new(Ev::OpenFile) }),
            Action::Menu => self.main_menu(),
            Action::Quit => self.ask_to_leave(true),
            Action::NextPart => self.next_area(false),
            Action::PrevPart => self.next_area(true),
            Action::PartKey(k) => self.part_key(k),
            Action::NoticeButton => {
                if let Some((_, ev)) = self.news_button.take() {
                    self.say(String::new());
                    self.handle(ev);
                }
            }

            Action::Choose(s) => self.choices(s),
            Action::Set(s, v) => self.change_setting(s, v),
            Action::Update => crate::check_update(true),
            Action::NewEngine => self.ask_new_engine(),
            Action::ImportMenu => self.import_menu(),
            Action::Import(i) => {
                if let Some((name, file)) = store::import_sources().into_iter().nth(i) {
                    self.import(name, &file);
                }
            }
            Action::ImportFile => ask(Ask::File { title: "Choose a file with bookmarks".into(), kinds: "*.html;*.htm;*.json", then: Box::new(Ev::ImportFile) }),
            Action::ImportPasswords if self.store.private => tell("Do this in a normal window.".into()),
            Action::ImportPasswords => ask(Ask::File { title: "Choose the file with passwords from your other browser".into(), kinds: "*.csv", then: Box::new(Ev::ImportPasswords) }),
            Action::Export => ask(Ask::Save { name: "Bookmarks.html".into(), folder: None, then: Box::new(Ev::Export), other: None }),
            Action::SetHome => ask(Ask::Text { label: "Address of the home page. Leave it empty for the new tab page".into(), text: self.store.text("home").into(), fits: |t| t.trim().is_empty() || is_address(t), rule: "Type an address, such as example.com", then: Box::new(|t| Ev::SetText("home", t)) }),
            Action::SetSearch => ask(Ask::Text { label: "Address of your search engine, with %s in place of the words".into(), text: self.store.text("search").into(), fits: |t| is_address(t) && t.contains("%s"), rule: "Like https://example.com/search?q=%s", then: Box::new(|t| Ev::SetText("search", t)) }),
            Action::SetColour(c) => ask(Ask::Colour(c, self.store.text(c.key()).into())),
            Action::SaveLook => ask(Ask::Text { label: "Name of the theme. One you have already changes to this look".into(), text: String::new(), fits: |t| !t.trim().is_empty(), rule: "Type a name first.", then: Box::new(Ev::SaveLook) }),
            Action::OwnLook => {
                self.undo = Some(Undo::Settings(self.store.copy_settings(), None));
                self.forget_colours();
                self.load_theme();
                self.refill();
                self.say_with("The theme has its own colours again.".into(), "Undo", Ev::Undo);
            }
            Action::SetFolder => ask(Ask::Folder { title: "Choose where to save files".into(), then: Box::new(|p| Ev::SetText("downloads", p.to_string_lossy().into())) }),
            Action::OpenFolder => {
                let own = PathBuf::from(self.store.text("downloads"));
                if let Some(p) = Some(own).filter(|p| p.is_dir()).or_else(|| system::folder(&FOLDERID_Downloads)) {
                    system::open(&p.to_string_lossy());
                }
            }
            Action::MakeDefault => match system::register_browser("Software") {
                Ok(()) => {
                    system::open("ms-settings:defaultapps");
                    self.say("Choose Aqualite for web pages in the window that opens.".into());
                }
                Err(e) => tell(format!("Windows did not accept Aqualite as a browser. {}", e.message())),
            },
            Action::Backup => ask(Ask::Folder { title: "Choose a folder for the backup".into(), then: Box::new(Ev::Backup) }),
            Action::Restore => ask(Ask::Folder { title: "Choose the folder with the backup".into(), then: Box::new(Ev::Restore) }),
            Action::Reset => {
                self.undo = Some(Undo::Settings(self.store.swap_settings(None), Some(crate::dark::with(|p| p.swap(None)))));
                self.load_theme();
                self.apply_settings();
                self.refill();
                self.say_with("Settings are back to normal.".into(), "Undo", Ev::Undo);
            }
            Action::Licences => {
                let file = self.dir.join("licences.txt");
                if store::write_file(&file, include_str!("../third-party.txt")) {
                    self.open_at(store::file_url(&file.to_string_lossy()), How::Tab);
                }
            }
            Action::RefreshLists => {
                crate::update_filters(true);
                self.say("Getting new lists. This takes a moment.".into());
            }
            Action::OwnRules => {
                let file = self.dir.join("my-filters.txt");
                if !file.exists() {
                    store::write_file(&file, "! Your own blocking rules, one on each line, as in uBlock Origin. Save, then press Refresh in Settings.\n! Example: ||ads.example.com^\n");
                }
                system::open(&file.to_string_lossy());
            }
            Action::HideStart => {
                self.first_run = false;
                self.refill();
            }
            Action::LastTabs => {
                self.restore_tabs();
                self.select(self.active.min(self.tabs.len() - 1));
            }
            Action::AddNote => {
                let text = window_text(self.find);
                if !text.trim().is_empty() {
                    if self.add_note(&text, "") {
                        let _ = unsafe { SetWindowTextW(self.find, w!("")) };
                    }
                }
            }
            Action::CopyError => self.handle(Ev::Copy(self.engine_fault.clone(), "Error copied")),
            Action::GetEngine => drop(system::open("https://developer.microsoft.com/microsoft-edge/webview2/consumer/")),

            Action::Undo => self.undo(),
            Action::OpenRow => drop(self.selected_row().map(|i| self.open_row(i, How::Here))),
            Action::ToggleRow => drop(self.selected_row().map(|i| self.toggle_row(i))),
            Action::DeleteRow => drop(self.selected_row().map(|i| self.remove_row(i))),
            Action::RowMenu => drop(self.selected_row().map(|i| self.row_menu(i))),
            Action::MoveMark(by) => self.move_mark(by),
            Action::MoveRow(n) => self.move_row(n),
            Action::SideRow(n) => self.side_row(n),
            Action::HeadRows(n) => self.next_head(n),
            Action::PageRows(n) => self.move_row(n * self.page_rows()),
            Action::FocusList => {
                let _ = unsafe { SetFocus(Some(self.list)) };
                if self.selected_row().is_none() {
                    self.move_row(1);
                }
            }
            Action::ClearFind => drop(unsafe { SetWindowTextW(self.find, w!("")) }),

            Action::Extensions => self.toggle_exts(),
            Action::AddFromFolder => ask(Ask::Folder { title: "Choose the extension's folder (the one with manifest.json in it)".into(), then: Box::new(|p| Ev::Offer(ext::inspect(&p))) }),
            Action::AddFromStore if self.store.private => tell("Extensions are off in private windows. Add it in a normal window.".into()),
            Action::AddFromStore => {
                if let Some(id) = ext::store_id(&tab.url) {
                    let own = ext::home(&self.dir).join(id);
                    if let Some(e) = self.store.extensions.iter().find(|e| e.dir == own) {
                        let text = format!("You already have {}{}.", e.name, if e.on { "" } else { ", but it is switched off" });
                        return self.say_with(text, "Show", Ev::Do(Action::ManageExtensions));
                    }
                    fetch_extension(self.dir.clone(), id.into(), host(&tab.url) == "microsoftedge.microsoft.com");
                }
            }
            Action::UpdateExtensions => self.update_extensions(true),
        }
    }

    /// Whether the user chose colours of their own. An accent goes with any theme, so that doesn't count.
    fn has_colours(&self) -> bool {
        Colour::ALL[..3].iter().any(|c| !self.store.text(c.key()).is_empty())
    }

    fn forget_colours(&mut self) {
        Colour::ALL[..3].iter().for_each(|c| self.store.set_text(c.key(), ""));
    }

    fn change_setting(&mut self, s: Setting, v: usize) {
        if s == Setting::Engine && v == crate::settings::OWN_ENGINE {
            return self.act(Action::SetSearch);
        }
        if s == Setting::Accent && v == OWN_ACCENT {
            return self.act(Action::SetColour(Colour::Accent));
        }
        if s == Setting::Theme && self.has_colours() {
            // they would hide most of the theme that was just chosen
            self.undo = Some(Undo::Settings(self.store.copy_settings(), None));
            self.forget_colours();
            self.say_with("Your own colours made way for the theme.".into(), "Undo", Ev::Undo);
        }
        if matches!(s, Setting::CursorSize | Setting::CursorFade) && self.setting(Setting::Cursor) == 0 {
            self.store.set(Setting::Cursor, 1); // the one of Windows can't be changed; this is the one that Settings shows
        }
        self.store.set(s, v);
        if s == Setting::Darken {
            crate::dark::with(|p| p.by_hand(v == 1));
        }
        if matches!(s, Setting::Theme | Setting::Accent | Setting::Corners | Setting::Picture) {
            self.load_theme();
        }
        if s == Setting::Opacity {
            self.shine();
            return self.refill(); // a slider: nothing else follows it
        }
        self.apply_settings();
        self.show_address();
        self.refill();
        if shield::with(|s| s.stale()) {
            crate::update_filters(false);
        }
        if matches!(s, Setting::Autoplay | Setting::Underline | Setting::Gpc | Setting::Gestures | Setting::Letters | Setting::Outline | Setting::Json | Setting::Guard | Setting::Blend | Setting::PageFont | Setting::Ads | Setting::Trackers | Setting::SignIn | Setting::Social | Setting::Annoyances | Setting::Cookies) && self.tabs.iter().any(|t| t.page().is_some()) {
            self.say_with("Open pages change when they are loaded again.".into(), "Reload all", Ev::Do(Action::ReloadAll));
        }
    }

    fn start_program(&self, args: &[&str]) {
        let own = if self.profile().is_empty() { vec![] } else { vec!["--profile", self.profile()] };
        let started = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(own).args(args).spawn());
        if started.is_err() {
            tell("The window could not be opened. Try again.".into());
        }
    }

    /// Another window wrote a file that this one has a copy of.
    fn file_changed(&mut self, name: &str) {
        self.store.reload(name);
        match name {
            "bookmarks.txt" => self.marks_changed(),
            "settings.txt" => {
                self.load_theme();
                self.apply_settings();
            }
            "keys.txt" | "themes.txt" => {}
            "engines.txt" | "containers.txt" | "follow.txt" => {}
            "tags.txt" => {}
            "closed.txt" => self.closed = self.store.look(name).unwrap_or(std::mem::take(&mut self.closed)),
            "notes.txt" => self.notes = self.store.look(name).unwrap_or(std::mem::take(&mut self.notes)),
            "downloads.txt" => self.layout(),
            "extensions.txt" => return self.extensions_changed(),
            "pinned.txt" => self.pins_changed(),
            "dark.json" => self.dark_changed(),
            // nothing may be left of what was visited
            "history.txt" => self.tabs.iter_mut().for_each(|t| t.trail.retain(|u| self.store.history.iter().any(|e| e.url == *u))),
            _ => return,
        }
        self.refill();
    }

    /// Show a menu once everything else is done: it runs its own message loop.
    fn show_menu(&mut self, menu: Menu) {
        self.menu = Some(menu);
        self.post(WM_MENU, 0);
    }

    pub fn take_menu(&mut self) -> Option<Menu> {
        self.menu.take()
    }

    fn post(&self, msg: u32, id: u32) {
        let _ = unsafe { PostMessageW(Some(self.hwnd), msg, WPARAM(id as usize), LPARAM(0)) };
    }
}

fn many(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// Something `resolve` takes for an address and not for words to search.
fn is_address(t: &str) -> bool {
    if t.trim_start().starts_with("javascript:") {
        return true; // a bookmark can hold a small script
    }
    resolve(t, "?").is_some_and(|u| !u.starts_with('?'))
}

/// The language of this Windows, such as "en".
fn language() -> String {
    locale().split('-').next().filter(|l| !l.is_empty()).unwrap_or("en").into()
}

/// With the country, such as "en-GB".
fn locale() -> String {
    let mut buf = [0u16; 85];
    let n = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut buf) }.max(1) as usize - 1;
    String::from_utf16_lossy(&buf[..n])
}

fn window_text(h: HWND) -> String {
    unsafe {
        let mut buf = vec![0u16; GetWindowTextLengthW(h) as usize + 1];
        let n = GetWindowTextW(h, &mut buf) as usize;
        String::from_utf16_lossy(&buf[..n])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert!(is_address("example.com") && is_address("https://a.b/x?q=%s"));
        assert!(!is_address("two words") && !is_address(""));
    }
}
