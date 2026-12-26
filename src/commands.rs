//! Everything the user can do, in one table. Menus, keys, tooltips, the command search and the Help page all read it.
use crate::{app::Action::{self, *}, store::Entry};
use std::{collections::HashMap, sync::RwLock};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Needs {
    Nothing,
    /// A website in front.
    Page,
    /// A tab that was closed.
    Closed,
    NotPrivate,
}

pub struct Command {
    pub act: Action,
    pub name: &'static str,
    /// Separated by commas. The first one is shown, the others work too.
    pub keys: &'static str,
    /// Other words people may type for it.
    pub also: &'static str,
    pub needs: Needs,
    pub group: &'static str,
}

const fn c(group: &'static str, act: Action, name: &'static str, keys: &'static str, also: &'static str, needs: Needs) -> Command {
    Command { act, name, keys, also, needs, group }
}

const TABS: &str = "Tabs";
const PAGE: &str = "This page";
const FIND: &str = "Address bar and search";
const KEEP: &str = "Bookmarks and lists";
const WINDOW: &str = "Window";
const DEV: &str = "For developers";
use Needs::{Closed, NotPrivate, Nothing, Page};

pub const COMMANDS: &[Command] = &[
    c(TABS, NewTab, "New tab", "Ctrl+T", "open", Nothing),
    c(TABS, CloseTab, "Close tab", "Ctrl+W, Ctrl+F4", "", Nothing),
    c(TABS, Reopen, "Reopen closed tab", "Ctrl+Shift+T", "restore undo", Closed),
    c(TABS, NextTab, "Next tab", "Ctrl+Tab, Ctrl+PgDn", "switch", Nothing),
    c(TABS, PrevTab, "Previous tab", "Ctrl+Shift+Tab, Ctrl+PgUp", "switch", Nothing),
    c(TABS, LastTab, "Go to the last tab", "Ctrl+9", "end", Nothing),
    c(TABS, MoveTab(-1), "Move tab left", "Ctrl+Shift+PgUp", "reorder", Nothing),
    c(TABS, MoveTab(1), "Move tab right", "Ctrl+Shift+PgDn", "reorder", Nothing),
    c(TABS, History, "Search tabs and history", "Ctrl+Shift+A, Ctrl+H", "find visited", Nothing),
    c(TABS, Pin, "Pin or unpin tab", "", "keep fixed", Nothing),
    c(TABS, NameTab, "Name this tab...", "", "note emoji rename title", Nothing),
    c(TABS, Mute, "Mute or unmute tab", "Ctrl+M", "sound silence quiet", Page),
    c(TABS, MuteAll, "Mute all tabs", "", "sound silence quiet", Nothing),
    c(TABS, Unload, "Unload other tabs now", "", "sleep free memory discard", Nothing),
    c(TABS, NewJar, "New separate login...", "", "second account accounts container cookies alt profile", NotPrivate),
    c(TABS, FleetingTab, "New tab with a temporary login", "", "separate account accounts cookies forget burn container", NotPrivate),
    c(TABS, SideBySide, "Show two tabs side by side", "", "split view screen", Page),
    c(TABS, Stack, "Side by side or above each other", "", "split view rows", Nothing),
    c(TABS, SplitWider(50), "Make the left page wider", "", "split side by side", Nothing),
    c(TABS, SplitWider(-50), "Make the right page wider", "", "split side by side", Nothing),
    c(TABS, SwapSides, "Swap the two sides", "", "split view", Nothing),
    c(TABS, Dock, "Page into the side panel", "Ctrl+Shift+E", "sidebar dock messenger chat", Nothing),
    c(TABS, ToggleSide, "Tabs on the side", "Ctrl+Shift+,", "vertical", Nothing),
    c(TABS, SortTabs, "Sort tabs by site", "", "tidy order group", Nothing),
    c(TABS, CloseSame, "Close duplicate tabs", "", "tidy same double", Nothing),
    c(TABS, ReloadAll, "Reload all tabs", "", "refresh", Nothing),
    c(TABS, CopyAll, "Copy addresses of all tabs", "", "links list", Nothing),
    c(PAGE, Find, "Find on page", "Ctrl+F, F3", "search text", Page),
    c(FIND, SearchMenu, "Search with another engine", "Ctrl+Shift+K", "google bing", Nothing),
    c(FIND, AddSearch, "Add this site's own search...", "", "engine keyword", Page),
    c(PAGE, Reload, "Reload", "Ctrl+R, F5", "refresh", Page),
    c(PAGE, HardReload, "Reload everything", "Ctrl+F5, Ctrl+Shift+R", "refresh cache", Page),
    c(PAGE, Back, "Back", "Alt+Left", "", Nothing),
    c(PAGE, Forward, "Forward", "Alt+Right", "", Nothing),
    c(PAGE, Home, "Home", "Alt+Home", "homepage start", Nothing),
    c(PAGE, Print, "Print", "Ctrl+P", "paper pdf", Page),
    c(PAGE, SavePdf, "Save page as PDF", "", "print file", Page),
    c(PAGE, SavePage, "Save page as...", "Ctrl+S", "download file", Page),
    c(PAGE, Shot, "Take a screenshot", "Ctrl+Shift+S", "picture capture image", Page),
    c(PAGE, ShotFull, "Screenshot of the whole page", "", "full picture capture image", Page),
    c(PAGE, ShotPart, "Screenshot of a part", "", "picture capture area region image", Page),
    c(PAGE, ReadPart, "Copy text from a picture", "", "ocr recognise read image", Page),
    c(PAGE, PickColour, "Pick a colour from the page", "", "eyedropper hex color", Page),
    c(PAGE, Reader, "Reader view", "F9", "read clean article", Page),
    c(PAGE, ReadAloud, "Read aloud", "Ctrl+Shift+U", "speak voice listen speech", Page),
    c(PAGE, Translate, "Translate page", "", "language english", Page),
    c(PAGE, Pip, "Small video window", "", "picture in picture floating pip", Page),
    c(PAGE, PlayPause, "Play or pause", "", "music media stop", Nothing),
    c(PAGE, Seek(0), "Skip to the end of the video", "", "ad jump", Page),
    c(PAGE, Speed(5), "Play video faster", "", "speed playback", Page),
    c(PAGE, Speed(-5), "Play video slower", "", "speed playback", Page),
    c(PAGE, DarkPage, "Dark mode on this site, or not", "Alt+Shift+A", "dark reader mode night black", Page),
    c(PAGE, DarkAll, "Turn dark mode on or off", "Alt+Shift+D", "dark reader mode night black", Nothing),
    c(PAGE, DarkMenu, "Lighting menu", "", "dark mode reader brightness contrast vibrance saturation sepia warm automation night", Nothing),
    c(PAGE, AllowCopy, "Allow copying and right-click", "", "force select paste blocked", Page),
    c(PAGE, Unstick, "Remove floating bars", "", "sticky header overlay banner kill", Page),
    c(PAGE, HidePart, "Hide a part of this page", "", "block element zap picker", Page),
    c(PAGE, CopyClean, "Copy address without tracking", "Ctrl+Shift+C", "clean link utm url", Page),
    c(PAGE, CopyTitled, "Copy name and address", "", "link title", Page),
    c(PAGE, Share, "Share through Windows", "", "send mail nearby", Page),
    c(PAGE, Follow, "Follow this page for changes", "", "watch monitor notify", Page),
    c(PAGE, Qr, "QR code for this page", "", "phone send share", Page),
    c(PAGE, PageInfo, "About this page", "", "words size info details", Page),
    c(PAGE, Certificate, "Show the certificate", "", "https encryption secure", Page),
    c(PAGE, FreeTab, "Allow ads in this tab for now", "", "shield protection off", Page),
    c(PAGE, Archive, "Look for an old copy", "", "archive wayback missing", Page),
    c(PAGE, SearchHere, "Search this site", "", "find", Page),
    c(PAGE, SiteMenu, "Settings for this site", "", "permissions camera cookies", Page),
    c(PAGE, ShieldMenu, "Ad blocking on this site", "", "shield ads trackers", Page),
    c(PAGE, ZoomIn, "Zoom in", "Ctrl++", "bigger larger text", Page),
    c(PAGE, ZoomOut, "Zoom out", "Ctrl+-", "smaller text", Page),
    c(PAGE, ZoomReset, "Zoom back to normal", "Ctrl+0", "100% reset", Page),
    c(FIND, OpenAddress, "Go to the address bar", "Ctrl+L, Alt+D, Ctrl+K", "url", Nothing),
    c(FIND, Palette, "Find a command...", "Ctrl+Shift+P", "palette actions", Nothing),
    c(FIND, PasteGo, "Open the copied address", "Ctrl+Shift+V", "paste and go clipboard", Nothing),
    c(KEEP, Star, "Bookmark this page", "Ctrl+D", "star favourite favorite save", Page),
    c(KEEP, Later, "Save to Read later", "", "reading list", Page),
    c(KEEP, KeepCopy, "Read later, with a copy", "", "offline reading list save", Page),
    c(KEEP, StarAll, "Bookmark all tabs...", "Ctrl+Shift+D", "star save session", Nothing),
    c(KEEP, Bookmarks, "Bookmarks", "Ctrl+Shift+O", "favourites favorites", Nothing),
    c(KEEP, Dedupe, "Remove duplicate bookmarks", "", "favourites clean", Nothing),
    c(KEEP, ToggleBar, "Show bookmarks bar", "Ctrl+Shift+B", "favourites toolbar", Nothing),
    c(KEEP, Downloads, "Downloads", "Ctrl+J", "files saved", Nothing),
    c(KEEP, SaveHistory, "Save history as a file...", "", "export csv table", NotPrivate),
    c(KEEP, ImportPasswords, "Import passwords...", "", "csv file logins chrome edge brave firefox", NotPrivate),
    c(KEEP, Notes, "Notes", "", "text memo", NotPrivate),
    c(WINDOW, NewWindow, "New window", "Ctrl+N", "", Nothing),
    c(WINDOW, PrivateWindow, "New private window", "Ctrl+Shift+N", "incognito", Nothing),
    c(WINDOW, NewProfile, "New profile...", "", "person user account separate", Nothing),
    c(WINDOW, FullScreen, "Full screen", "F11", "", Nothing),
    c(WINDOW, OnTop, "Keep window on top", "", "always pin above", Nothing),
    c(WINDOW, Glass, "See-through window", "", "transparent opacity", Nothing),
    c(WINDOW, ShowButtons, "Show all toolbar buttons", "", "hidden customise", Nothing),
    c(WINDOW, NameWindow, "Name this window...", "", "title taskbar", Nothing),
    c(WINDOW, Gather, "Bring all tabs into this window", "", "merge windows", Nothing),
    c(WINDOW, CloseWindow, "Close window", "Ctrl+Shift+W", "", Nothing),
    c(WINDOW, NewSpace, "New workspace...", "", "tabs set hidden window", Nothing),
    c(WINDOW, NextSpace, "Next workspace", "Ctrl+F6", "switch", Nothing),
    c(WINDOW, Spaces, "Workspaces", "", "switch tabs set", Nothing),
    c(WINDOW, OpenFile, "Open a file...", "Ctrl+O", "pdf picture", Nothing),
    c(WINDOW, CopyDetails, "Copy details for a problem report", "", "bug version support", Nothing),
    c(WINDOW, Settings, "Settings", "Ctrl+,", "options preferences", Nothing),
    c(WINDOW, ManageExtensions, "Extensions", "", "add-ons plugins", Nothing),
    c(WINDOW, Permissions, "Site permissions", "", "camera microphone location notifications", NotPrivate),
    c(WINDOW, CookiesPage, "Cookies of websites", "", "storage delete", Nothing),
    c(WINDOW, Check, "Safety check", "", "privacy guide security", Nothing),
    c(WINDOW, QuietNotes, "Pause or resume notifications", "", "mute do not disturb", Nothing),
    c(WINDOW, Panic, "Hide and silence all windows", "Ctrl+Shift+F12", "panic boss minimise", Nothing),
    c(WINDOW, LockPrivate, "Lock the private windows", "", "windows hello pin", Nothing),
    c(WINDOW, ClearData, "Clear browsing data...", "Ctrl+Shift+Del", "delete history cookies cache", Nothing),
    c(WINDOW, Memory, "Memory used by tabs", "Shift+Esc", "task manager ram", Nothing),
    c(WINDOW, NextPart, "Next part of the window", "F6", "keyboard focus", Nothing),
    c(WINDOW, PrevPart, "Previous part of the window", "Shift+F6", "keyboard focus", Nothing),
    c(WINDOW, Menu, "Menu", "Alt+F, F10", "", Nothing),
    c(WINDOW, Help, "Help", "F1", "shortcuts keys how", Nothing),
    c(WINDOW, Quit, "Exit", "Ctrl+Shift+Q", "quit close", Nothing),
    c(DEV, DevTools, "Developer tools", "F12, Ctrl+Shift+I", "inspect console", Page),
    c(DEV, Source, "View page source", "Ctrl+U", "html code", Page),
    c(DEV, EngineTasks, "Browser task manager", "", "process memory cpu", Page),
];

pub fn command(act: Action) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.act == act)
}

impl Command {
    /// The key to show next to it.
    pub fn key(&self) -> &'static str {
        self.keys().split(", ").next().unwrap_or("")
    }

    /// The user's own key, or ours.
    pub fn keys(&self) -> &'static str {
        OWN.read().unwrap().iter().find(|o| o.0 == self.act).map_or(self.keys, |o| o.1)
    }

    /// Its name in keys.txt.
    pub fn id(&self) -> String {
        format!("{:?}", self.act)
    }
}

/// A name with its key, for tooltips: "New tab (Ctrl+T)".
pub fn hint(act: Action) -> String {
    match command(act) {
        Some(c) if c.key().is_empty() => c.name.into(),
        Some(c) => format!("{} ({})", c.name, c.key()),
        None => String::new(),
    }
}

type Keys = HashMap<(u16, [bool; 3]), Action>;
static OWN: RwLock<Vec<(Action, &'static str)>> = RwLock::new(Vec::new());
static KEYS: RwLock<Option<Keys>> = RwLock::new(None);

/// The keys the user chose, by `Command::id`. An empty one takes the key away.
pub fn set_own(list: &[Entry]) {
    let own = |id: &str| COMMANDS.iter().find(|c| c.id() == id).map(|c| c.act);
    // shortcut: a text is kept until the end; few are ever chosen
    let new = list.iter().filter_map(|e| Some((own(&e.url)?, if e.title.is_empty() { "" } else { &*tidy_key(&e.title)?.leak() }))).collect();
    *OWN.write().unwrap() = new;
    *KEYS.write().unwrap() = None;
}

/// "ctrl + shift + k" the way we write it, if it can be a shortcut.
pub fn tidy_key(text: &str) -> Option<String> {
    let mut parts: Vec<String> = text.split('+').map(|p| p.trim().to_ascii_lowercase()).collect();
    if text.trim_end().ends_with('+') {
        parts.truncate(parts.len().saturating_sub(2)); // the plus sign itself
        parts.push("+".into());
    }
    let last = parts.pop()?;
    let known = ["Tab", "PgUp", "PgDn", "Left", "Right", "Home", "Del", "Esc"].into_iter().find(|k| k.eq_ignore_ascii_case(&last));
    let mut out = String::new();
    for m in ["Ctrl", "Shift", "Alt"] {
        if let Some(i) = parts.iter().position(|p| p.eq_ignore_ascii_case(m)) {
            parts.remove(i);
            out += &format!("{m}+");
        }
    }
    out += &known.map_or(last.to_ascii_uppercase(), Into::into);
    let (key, [ctrl, _, alt]) = parse(&out).filter(|_| parts.is_empty())?;
    let f = (VK_F1.0..=VK_F12.0).contains(&key);
    // a letter alone is for typing, AltGr arrives as Ctrl+Alt, and these belong to every text field and to Windows
    let taken = ["Ctrl+A", "Ctrl+C", "Ctrl+V", "Ctrl+X", "Ctrl+Y", "Ctrl+Z", "Alt+F4", "Alt+Tab", "Alt+Esc", "Ctrl+Esc", "Ctrl+Shift+Esc"].contains(&out.as_str());
    ((ctrl != alt || f && !(ctrl && alt)) && !taken).then_some(out)
}

/// The command that has this key now.
pub fn owner(key: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.keys().split(", ").any(|k| k == key))
}

fn all_keys() -> Keys {
    let own: Vec<Action> = OWN.read().unwrap().iter().map(|o| o.0).collect();
    // the user's own ones last, so that they win
    let (first, last): (Vec<_>, Vec<_>) = COMMANDS.iter().partition(|c| !own.contains(&c.act));
    first.into_iter().chain(last).flat_map(|c| c.keys().split(", ").filter_map(|k| Some((parse(k)?, c.act)))).collect()
}

/// "Ctrl+Shift+T" as a key and which of Ctrl, Shift and Alt are down.
fn parse(text: &str) -> Option<(u16, [bool; 3])> {
    let (mut held, mut rest) = ([false; 3], text);
    for (i, name) in [(0, "Ctrl+"), (2, "Alt+"), (1, "Shift+")] {
        if let Some(r) = rest.strip_prefix(name) {
            (held[i], rest) = (true, r);
        }
    }
    let vk = match rest {
        "Tab" => VK_TAB,
        "PgUp" => VK_PRIOR,
        "PgDn" => VK_NEXT,
        "Left" => VK_LEFT,
        "Right" => VK_RIGHT,
        "Home" => VK_HOME,
        "Del" => VK_DELETE,
        "Esc" => VK_ESCAPE,
        "," => VK_OEM_COMMA,
        "+" => VK_OEM_PLUS,
        "-" => VK_OEM_MINUS,
        _ => match rest.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()) {
            Some(n @ 1..=12) => VIRTUAL_KEY(VK_F1.0 + n - 1),
            _ => VIRTUAL_KEY(rest.bytes().next().filter(|b| rest.len() == 1 && b.is_ascii_alphanumeric())? as u16),
        },
    };
    Some((vk.0, held))
}

pub fn shortcut(k: VIRTUAL_KEY, ctrl: bool, shift: bool, alt: bool) -> Option<Action> {
    let known = KEYS.read().unwrap().as_ref().map(|keys| keys.get(&(k.0, [ctrl, shift, alt])).copied());
    let found = known.unwrap_or_else(|| KEYS.write().unwrap().get_or_insert_with(all_keys).get(&(k.0, [ctrl, shift, alt])).copied());
    if found.is_some() {
        return found;
    }
    match (k, ctrl, shift, alt) {
        (VIRTUAL_KEY(n @ 0x31..=0x38), true, false, false) => Some(Tab((n - 0x31) as usize)),
        // the number pad, and the plus sign that needs Shift on most keyboards
        (VK_ADD, true, _, false) | (VK_OEM_PLUS, true, true, false) => Some(ZoomIn),
        (VK_SUBTRACT, true, _, false) => Some(ZoomOut),
        (VK_NUMPAD0, true, false, false) => Some(ZoomReset),
        _ => None,
    }
}

/// Web apps use these keys themselves, so the page gets them first.
pub fn page_first(a: Action) -> bool {
    matches!(a, Star | StarAll | Bookmarks | History | Downloads | Settings | ClearData | Find | SavePage | Print | Mute | Help | OpenFile | Shot | CopyClean | PasteGo | ReadAloud | ToggleSide | ToggleBar | Reader | Palette)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_sound() {
        let mut keys = vec![];
        for c in COMMANDS {
            assert!(c.name.chars().count() <= 34, "{}", c.name);
            assert_eq!(COMMANDS.iter().filter(|o| o.name == c.name || o.act == c.act).count(), 1, "{}", c.name);
            for k in c.keys.split(", ").filter(|k| !k.is_empty()) {
                let k = parse(k).unwrap_or_else(|| panic!("{k}"));
                assert!(!keys.contains(&k), "{} twice", c.name);
                // AltGr arrives as Ctrl+Alt and must stay usable for typing
                assert!(!(k.1[0] && k.1[2]) && (k.1 != [false; 3] && k.1 != [false, true, false] || k.0 >= VK_F1.0 || k.0 == VK_ESCAPE.0), "{}", c.name);
                keys.push(k);
            }
        }
    }

    #[test]
    fn keys_people_type() {
        for (typed, key) in [("ctrl + shift+k", Some("Ctrl+Shift+K")), ("Shift+Ctrl+K", Some("Ctrl+Shift+K")), ("f8", Some("F8")), ("alt+pgup", Some("Alt+PgUp")), ("ctrl++", Some("Ctrl++")),
            ("k", None), ("shift+k", None), ("ctrl+alt+k", None), ("ctrl+c", None), ("alt+f4", None), ("ctrl+boo", None), ("", None), ("+", None), ("ctrl+ctrl+k", None)] {
            assert_eq!(tidy_key(typed).as_deref(), key, "{typed}");
        }
    }

    #[test]
    fn shortcuts() {
        assert_eq!(shortcut(VK_T, true, false, false), Some(NewTab));
        assert_eq!(shortcut(VK_T, true, true, false), Some(Reopen));
        assert_eq!(shortcut(VK_3, true, false, false), Some(Tab(2)));
        assert_eq!(shortcut(VK_OEM_PLUS, true, true, false), Some(ZoomIn));
        assert_eq!(shortcut(VK_L, true, false, true), None);
        assert_eq!(shortcut(VK_T, false, false, false), None);
        assert_eq!(shortcut(VK_A, false, true, true), Some(DarkPage));
        assert_eq!(hint(NewTab), "New tab (Ctrl+T)");
    }
}
