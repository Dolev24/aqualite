//! Every setting in one table: the file, the Settings page, its search and the command search all read it.
use crate::app::{Action, AS_WINDOWS, HUES, THEMES};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Setting {
    Engine, PrivateEngine, Restore, HomeButton, Suggest, Ahead, Ask, SugTabs, SugMarks, SugPages, Copied, KeepWords,
    Theme, Accent, Opacity, Corners, Cursor, CursorSize, CursorFade, Bar, BarLook, BarHome, Side, SideRight, SideWidth, SideSmall, Tree, HideSearch, Compact, Zoom, PageLook, Darken, FullAddress, Offers, FullBar, Underline, PageFont, Outline, Grey, CopyIcon,
    Clock, Count, Top, TopRows, Recent, Water, Picture, Offline, MarkTiles,
    Next, OutNext, Jump, Behind, Twitch, Autoplay, AutoPip, LastUsed, KeepWindow, Popups, WheelTabs, ClickMute, TabSize, HideCross, DoubleClose, DropGroup, AutoGroup, Traces, AskClose,
    /// Not kept itself: fills in `Freeze` and `Close`.
    Saver,
    Freeze, Close, Minimised, Trim, Battery, Limit, Game,
    Ads, Cookies, CleanLinks, Hops, Tracking, Trackers, Social, SignIn, Annoyances,
    Passwords, Https, Keep, HistSort, Notify, Forms, Gpc, ExitClear, Guard, Blend, Lookalike, Hide, StartPrivate,
    AskSave, PrivateBin,
    DevTools, Slash, SiteKeys, Mail, Gestures, Letters, Json, ExtUpdate, RunExt, Gpu,
    Update,
}
use Setting::*;

pub enum Control {
    Switch,
    /// The place in this list is what is kept.
    Pick(&'static [&'static str]),
    /// Seconds, from `TIMES`.
    Time,
    Theme,
    Accent,
}
use Control::{Pick, Switch, Time};

pub struct Info {
    pub set: Setting,
    /// Its name in settings.txt; never change one.
    pub key: &'static str,
    start: usize,
    pub group: Group,
    pub name: &'static str,
    pub note: &'static str,
    /// Other words people may look for.
    pub also: &'static str,
    pub control: Control,
}

/// The menu at the left of the Settings page.
pub const SECTIONS: [&str; 13] = ["Get started", "Appearance", "New tab page", "Tabs", "Blocking", "Privacy and security", "Search engine", "Autofill and passwords", "Extensions", "Downloads", "Memory", "System", "About Aqualite"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Group {
    SetUp, Start,
    Theme, Toolbar, Marks, Sites, Cursor,
    Home, Backdrop,
    NewTabs, Strip, Side, Closing, Sound,
    Ads, Annoying, Lists,
    Clear, History, May, Safe, Private,
    Engine, Typing,
    Passwords, Forms,
    Extensions,
    Files, Offline,
    Saver, Times, Power,
    Computer, Languages, Keys, Developers,
    Version, Data, Help,
}
use Group as G;

/// What belongs together in a section, in the order of the page: the section's place in `SECTIONS`, and the heading.
pub const GROUPS: [(Group, usize, &str); 39] = [
    (G::SetUp, 0, "Set up"), (G::Start, 0, "Start and home page"),
    (G::Theme, 1, "Theme and colours"), (G::Toolbar, 1, "Toolbar"), (G::Marks, 1, "Bookmarks"), (G::Sites, 1, "Websites"), (G::Cursor, 1, "Mouse cursor"),
    (G::Home, 2, "What it shows"), (G::Backdrop, 2, "Background"),
    (G::NewTabs, 3, "New tabs"), (G::Strip, 3, "Look of the tabs"), (G::Side, 3, "Tabs at the side"), (G::Closing, 3, "Switching and closing"), (G::Sound, 3, "Sound and video"),
    (G::Ads, 4, "Ads and trackers"), (G::Annoying, 4, "Annoyances"), (G::Lists, 4, "Lists and rules"),
    (G::Clear, 5, "Clear and check"), (G::History, 5, "History and cookies"), (G::May, 5, "What websites may do"), (G::Safe, 5, "Warnings"), (G::Private, 5, "Private windows"),
    (G::Engine, 6, "Engines"), (G::Typing, 6, "While you type"),
    (G::Passwords, 7, "Passwords"), (G::Forms, 7, "Forms"),
    (G::Extensions, 8, "Your extensions"),
    (G::Files, 9, "Files"), (G::Offline, 9, "Reading offline"),
    (G::Saver, 10, "Background tabs"), (G::Times, 10, "Fine tuning"), (G::Power, 10, "Battery and games"),
    (G::Computer, 11, "This PC"), (G::Languages, 11, "Languages"), (G::Keys, 11, "Keyboard and mouse"), (G::Developers, 11, "For developers"),
    (G::Version, 12, "Version"), (G::Data, 12, "Your settings and data"), (G::Help, 12, "Help"),
];

impl Group {
    pub fn section(self) -> usize {
        GROUPS[self as usize].1
    }

    pub fn heading(self) -> &'static str {
        GROUPS[self as usize].2
    }

    /// Where it is, in words that the search also looks at.
    pub fn place(self) -> String {
        format!("{} {}", SECTIONS[self.section()], self.heading())
    }
}

/// A row of the Settings page that is no setting. Some say what is chosen now, which `App::extra_row` fills in.
pub struct Extra {
    pub group: Group,
    /// Above the settings of its group, not under them.
    pub first: bool,
    pub act: Action,
    pub name: &'static str,
    pub note: &'static str,
    /// Without one it leads to another page, and has an arrow.
    pub button: &'static str,
    pub also: &'static str,
}

const fn extra(group: Group, first: bool, act: Action, name: &'static str, note: &'static str, button: &'static str, also: &'static str) -> Extra {
    Extra { group, first, act, name, note, button, also }
}

pub const EXTRAS: [Extra; 26] = [
    extra(G::SetUp, true, Action::MakeDefault, "Default browser", "Opens the Windows settings page", "Open", "windows http links"),
    extra(G::SetUp, true, Action::ImportMenu, "Import bookmarks", "Adds new ones only, with their folders", "Choose", "favourites chrome edge brave file html"),
    extra(G::SetUp, true, Action::WithWindows, "Start with Windows", "", "Change", "autostart boot login"),
    extra(G::Start, false, Action::SetHome, "Home page", "The new tab page", "Change...", "homepage start"),
    extra(G::Backdrop, true, Action::Backdrop, "Background picture", "None", "Choose...", "wallpaper image photo"),
    extra(G::Lists, true, Action::RefreshLists, "Refresh lists", "They also do this by themselves", "Refresh", "filters easylist update"),
    extra(G::Lists, true, Action::OwnLists, "More block lists", "By their address, as for uBlock Origin", "Edit...", "custom filters address subscribe"),
    extra(G::Lists, true, Action::OwnRules, "My own rules", "A text file, written as for uBlock Origin", "Edit", "custom filters"),
    extra(G::Clear, true, Action::ClearData, "Clear browsing data", "History, cookies and stored files", "", "delete history cookies cache passwords"),
    extra(G::Clear, true, Action::Check, "Safety check", "What is on, what is off and what is worth a look", "", "privacy guide security"),
    extra(G::History, false, Action::CookiesPage, "Cookies", "Which websites keep something here", "", "storage"),
    extra(G::May, true, Action::Permissions, "Site permissions", "Camera, location, notifications and more", "", "camera microphone location notifications"),
    extra(G::Passwords, false, Action::ImportPasswords, "Import passwords", "From a CSV file that another browser made", "Choose...", "passwords csv file logins chrome edge brave firefox"),
    extra(G::Extensions, true, Action::ManageExtensions, "Extensions", "Add, switch off or remove", "", "add-ons plugins"),
    extra(G::Files, true, Action::SetFolder, "Save files to", "Windows' Downloads folder", "Change...", "folder location path"),
    extra(G::Saver, false, Action::Memory, "Memory used by tabs", "See and unload them", "", "ram task manager"),
    extra(G::Computer, false, Action::SetProxy, "Proxy", "As in Windows", "Change...", "server network vpn"),
    extra(G::Languages, true, Action::SetLanguage, "Language for websites", "As in Windows", "Change...", "accept language translate"),
    extra(G::Languages, true, Action::SetDeepl, "DeepL key", "None: selected words are translated on this PC", "Change...", "deepl translate key language"),
    extra(G::Version, true, Action::NewEngine, "A newer page engine is ready", "With security fixes. All pages load again", "Restart pages", "engine update restart"),
    extra(G::Version, true, Action::Update, "Aqualite", "", "Check now", "version update engine webview2"),
    extra(G::Data, true, Action::Backup, "Back up", "Bookmarks, notes and settings in one folder", "Save...", "export save copy"),
    extra(G::Data, true, Action::Restore, "Restore a backup", "Adds to what you have", "Choose...", "import load"),
    extra(G::Data, true, Action::Reset, "Reset settings", "Keeps bookmarks, history and passwords", "Reset", "defaults"),
    extra(G::Help, true, Action::CopyDetails, "Copy details", "Versions and changed settings, for a problem report", "Copy", "bug problem report support"),
    extra(G::Help, true, Action::Licences, "Licences", "Of the parts Aqualite is made of", "Open", "open source legal"),
];

/// Name and address of each search engine; the search words go at the end. "Your own" has its address in `Store::texts`.
pub const ENGINES: [(&str, &str); 7] = [
    ("Google", "https://www.google.com/search?q="),
    ("DuckDuckGo", "https://duckduckgo.com/?q="),
    ("Brave Search", "https://search.brave.com/search?q="),
    ("Bing", "https://www.bing.com/search?q="),
    ("Your own", ""),
    ("Startpage", "https://www.startpage.com/do/search?q="),
    ("Ecosia", "https://www.ecosia.org/search?q="),
];
pub const OWN_ENGINE: usize = 4;
const ENGINE_NAMES: &[&str] = &["Google", "DuckDuckGo", "Brave Search", "Bing", "Your own...", "Startpage", "Ecosia"];

/// Times to choose from for pausing and unloading tabs, in seconds. 0 is never.
pub const TIMES: [(usize, &str); 10] = [(15, "15 seconds"), (30, "30 seconds"), (60, "1 minute"), (300, "5 minutes"), (900, "15 minutes"), (1800, "30 minutes"),
    (3600, "1 hour"), (7200, "2 hours"), (14400, "4 hours"), (0, "Never")];

pub fn time_name(secs: usize) -> &'static str {
    TIMES.iter().find(|t| t.0 == secs).map_or("", |t| t.1)
}

/// Ready-made choices: how soon background tabs are paused and unloaded, from `TIMES`.
pub const SAVERS: [(&str, usize, usize); 3] = [("Save the most", 15, 300), ("Balanced", 300, 1800), ("Keep tabs loaded", 1800, 0)];
pub const ZOOMS: [f64; 8] = [1., 0.8, 0.9, 1.1, 1.25, 1.5, 1.75, 2.];
/// How solid the window is, in percent, for `Opacity`.
pub const OPACITIES: [u8; 9] = [100, 95, 90, 85, 80, 75, 70, 60, 50];
/// How much of the rounding is left, in percent, for `Corners`.
pub const CORNERS: [i32; 3] = [100, 45, 0];
/// How much of the picture is left, of 255, for `Picture`.
pub const PICTURES: [u32; 4] = [115, 65, 180, 255];
/// Megabytes for `Limit`.
pub const LIMITS: [u64; 6] = [0, 500, 1000, 2000, 3000, 4000];
/// Days for `Keep`; 0 is for ever.
pub const KEEP_DAYS: [u64; 4] = [0, 90, 30, 7];
pub const KEEP_NONE: usize = 4;

#[allow(clippy::too_many_arguments)]
const fn row(set: Setting, key: &'static str, start: usize, group: Group, name: &'static str, note: &'static str, also: &'static str, control: Control) -> Info {
    Info { set, key, start, group, name, note, also, control }
}

/// In the order of `Setting`, which is also the order inside a group.
pub const TABLE: [Info; 111] = [
    row(Engine, "engine", 0, G::Engine, "Search engine", "For words typed in the address bar", "google duckduckgo bing startpage", Pick(ENGINE_NAMES)),
    row(PrivateEngine, "privateengine", 0, G::Engine, "Search engine in private windows", "The first choice uses the same one", "incognito", Pick(&["Same as normal", "DuckDuckGo", "Brave Search", "Startpage"])),
    row(Restore, "restore", 1, G::Start, "Reopen tabs at start", "They load when you click them", "session last time continue", Switch),
    row(HomeButton, "homebutton", 0, G::Start, "Home button", "Next to the reload button", "homepage", Switch),
    row(Suggest, "suggest", 1, G::Typing, "Suggest pages while typing", "From your tabs, bookmarks and history", "address autocomplete", Switch),
    row(Ahead, "ahead", 1, G::Typing, "Load sites before you open them", "While you type the address or point at a link", "speed fast preload prerender", Switch),
    // called "ask" up to 0.5.1, when it started off and every settings file kept that
    row(Ask, "livesearch", 1, G::Typing, "Suggestions from the search engine", "Sends what you type to it. Never in private", "google autocomplete", Switch),
    row(SugTabs, "sugtabs", 1, G::Typing, "Suggest open tabs", "While typing in the address bar", "", Switch),
    row(SugMarks, "sugmarks", 1, G::Typing, "Suggest bookmarks", "While typing in the address bar", "", Switch),
    row(SugPages, "sugpages", 1, G::Typing, "Suggest visited pages", "While typing in the address bar", "history", Switch),
    row(Copied, "copied", 1, G::Typing, "Suggest the address you copied", "When you click the address bar", "clipboard", Switch),
    row(KeepWords, "keepwords", 0, G::Engine, "Show the search in the address bar", "Instead of the address of the results", "words query", Switch),
    row(Theme, "theme", 0, G::Theme, "Theme", "Colours of the window and Aqualite's own pages", "colours dark light black high contrast", Control::Theme),
    row(Accent, "accent", 0, G::Theme, "Accent colour", "For switches, icons and lines", "theme colours", Control::Accent),
    row(Opacity, "opacity", 0, G::Theme, "Window opacity", "The whole window, websites too", "transparent see through glass theme", Pick(&["100%", "95%", "90%", "85%", "80%", "75%", "70%", "60%", "50%"])),
    row(Corners, "corners", 0, G::Theme, "Corners", "Of tabs, buttons and boxes", "round square shape theme", Pick(&["Round", "Slightly round", "Square"])),
    row(Cursor, "cursor", 0, G::Cursor, "Mouse cursor", "In Aqualite and on websites, not in Windows", "pointer arrow hand mac apple gold fun theme", Pick(crate::cursor::NAMES)),
    row(CursorSize, "cursorsize", 0, G::Cursor, "Mouse cursor size", "Of the ones that come with Aqualite", "pointer large big theme", Pick(&["Normal", "Large", "Very large", "Huge"])),
    row(CursorFade, "cursorfade", 0, G::Cursor, "Mouse cursor opacity", "Of the ones that come with Aqualite", "pointer transparent see through theme", Pick(&["100%", "80%", "60%", "40%"])),
    row(Bar, "bar", 1, G::Marks, "Bookmarks bar", "Under the address bar", "favourites toolbar", Switch),
    row(BarLook, "barlook", 0, G::Marks, "Bookmarks bar shows", "", "icons favicons names", Pick(&["Icons and names", "Names", "Only icons"])),
    row(BarHome, "barhome", 0, G::Marks, "Bookmarks bar only on new tabs", "More room for websites", "favourites", Switch),
    row(Side, "side", 0, G::Side, "Tabs on the side", "A list at the left instead of on top", "vertical", Switch),
    row(SideRight, "sideright", 0, G::Side, "Side tabs on the right", "Off puts them at the left", "vertical", Switch),
    row(SideWidth, "sidewidth", 0, G::Side, "Width of the side tabs", "", "vertical column", Pick(&["Normal", "Narrow", "Wide"])),
    row(SideSmall, "sidesmall", 0, G::Side, "Side tabs as icons", "More room for the page", "vertical collapse hover", Pick(&["Never", "Always", "Until the mouse is there"])),
    row(Tree, "tree", 0, G::Side, "Side tabs as a tree", "Indented under the page they came from", "vertical", Switch),
    row(HideSearch, "hidesearch", 0, G::Strip, "Hide the tab search button", "Ctrl+Shift+A still opens it", "", Switch),
    row(Compact, "compact", 0, G::Toolbar, "Compact toolbar", "More room for the page", "small density", Switch),
    row(Zoom, "zoom", 0, G::Sites, "Page size", "For all sites. Ctrl and + changes one site", "zoom bigger text", Pick(&["100%", "80%", "90%", "110%", "125%", "150%", "175%", "200%"])),
    row(PageLook, "pagelook", 0, G::Sites, "Websites that offer both looks", "Light or dark, when a site has both", "dark light mode", Pick(&["Like the theme", "Light", "Dark"])),
    row(Darken, "darken", 0, G::Sites, "Dark mode", "The moon button also has brightness and vibrance", "dark reader mode night black", Switch),
    row(FullAddress, "fulladdress", 0, G::Toolbar, "Show the full address", "With https:// in front", "url", Switch),
    row(Offers, "offers", 1, G::Toolbar, "Reader and translate buttons", "In the address bar, where they are of use", "article language", Switch),
    row(FullBar, "fullbar", 1, G::Toolbar, "Toolbar in full screen", "Shows when the mouse is at the top", "f11", Switch),
    row(Underline, "underline", 0, G::Sites, "Underline all links", "Makes links easier to see", "accessibility", Switch),
    row(PageFont, "pagefont", 0, G::Sites, "Font on all websites", "", "typeface reading dyslexia", Pick(&["The site's own", "Segoe UI", "Verdana", "Georgia", "Comic Sans"])),
    row(Outline, "outline", 0, G::Sites, "Bold line around the focus", "For moving through pages with the keyboard", "accessibility tab key outline", Switch),
    row(Grey, "grey", 0, G::Sites, "All websites in grey", "Without any colour", "filter grayscale black white", Switch),
    row(CopyIcon, "copyicon", 1, G::Sites, "Copy button at selected text", "A small icon beside words you select", "clipboard select", Switch),
    row(Clock, "clock", 1, G::Home, "Clock and date", "At the top of the home page", "time new tab", Switch),
    row(Count, "count", 1, G::Home, "Blocked ads", "How many ads and trackers were stopped", "counter statistics new tab", Switch),
    row(Top, "top", 1, G::Home, "Most visited sites", "Tiles from your history", "speed dial new tab", Switch),
    row(TopRows, "toprows", 0, G::Home, "Lines of most visited sites", "", "rows tiles", Pick(&["1", "2", "3"])),
    // its key was "recent" up to 0.5.1, for a list that was off unless chosen
    row(Recent, "goon", 1, G::Home, "Pages to continue", "The last ones you read and closed", "recent new tab", Switch),
    row(Water, "water", 1, G::Home, "Water at the bottom", "In the colours of the theme", "waves picture new tab", Switch),
    row(Picture, "picture", 0, G::Backdrop, "Strength of the background picture", "Fainter makes the text on it easier to read", "opacity wallpaper image photo", Pick(&["Normal", "Faint", "Strong", "Full"])),
    row(Offline, "offline", 0, G::Offline, "Keep pages to read offline", "Saves a copy with Read later", "reading list copy", Switch),
    row(MarkTiles, "marktiles", 0, G::Marks, "Show bookmarks as tiles", "On the Bookmarks page", "grid", Switch),
    row(Next, "next", 0, G::NewTabs, "Open new tabs next to this one", "Off opens them at the end", "position", Switch),
    row(OutNext, "outnext", 0, G::NewTabs, "Links from programs open here", "Next to this tab instead of at the end", "position", Switch),
    row(Jump, "jump", 0, G::NewTabs, "Go to new tabs at once", "Also when a link opens in the background", "switch stay foreground", Switch),
    row(Behind, "behind", 0, G::NewTabs, "Always open links in background tabs", "Ctrl+Shift+click still goes to the tab", "stay page switch new middle click", Switch),
    row(Twitch, "twitch", 1, G::Sound, "Wait for Twitch streams", "Plays the sound when a channel goes live", "", Switch),
    row(Autoplay, "autoplay", 0, G::Sound, "Stop videos from starting alone", "They play when you click them", "autoplay sound", Switch),
    row(AutoPip, "autopip", 0, G::Sound, "Small video when I leave its tab", "It goes back when you return", "picture in picture automatic", Switch),
    row(LastUsed, "lastused", 0, G::Closing, "Ctrl+Tab goes to the last used tab", "Off goes to the next one in the row", "order recent", Switch),
    row(KeepWindow, "keepwindow", 0, G::Closing, "Keep window open without tabs", "Shows a new tab after closing the last", "close", Switch),
    row(Popups, "popups", 1, G::NewTabs, "Small windows for pop-ups", "Off opens them as tabs", "sign in window", Switch),
    row(WheelTabs, "wheeltabs", 0, G::Closing, "Mouse wheel changes tabs", "Over the tabs. Off scrolls them", "scroll", Switch),
    row(ClickMute, "clickmute", 1, G::Sound, "Click the speaker to mute a tab", "Off only shows which tab plays", "sound", Switch),
    row(TabSize, "tabsize", 0, G::Strip, "Narrowest tab", "Wider ones show more, but fewer fit", "minimum width", Pick(&["Small", "Medium", "Large", "Never shrink"])),
    row(HideCross, "hidecross", 0, G::Strip, "Hide the cross on tabs", "Middle-click still closes them", "close button", Switch),
    row(DoubleClose, "doubleclose", 0, G::Closing, "Double-click closes a tab", "", "", Switch),
    row(DropGroup, "dropgroup", 0, G::NewTabs, "Drop a tab on another to group", "Off only moves it", "drag", Switch),
    row(AutoGroup, "autogroup", 0, G::NewTabs, "Group tabs opened from a page", "Links in new tabs make a group", "automatic", Switch),
    row(Traces, "traces", 0, G::Strip, "Mark the tabs used last", "A line under the last three", "recent", Switch),
    row(AskClose, "askclose", 0, G::Closing, "Ask before closing the window", "Only with more than one tab", "warn quit exit", Switch),
    row(Saver, "", 0, G::Saver, "Memory saver", "How soon background tabs are unloaded", "ram sleep", Pick(&["Save the most", "Balanced", "Keep tabs loaded"])),
    row(Freeze, "freeze", SAVERS[0].1, G::Times, "Pause background tabs after", "Not while playing sound or downloading", "freeze sleep suspend", Time),
    row(Close, "close", SAVERS[0].2, G::Times, "Unload background tabs after", "They load again when you open them", "shut down sleep discard", Time),
    row(Minimised, "minimised", 1, G::Times, "Pause everything while minimised", "Also the tab in front", "freeze", Switch),
    row(Trim, "trim", 1, G::Times, "Use less memory in open pages", "Slower when memory is nearly full", "ram", Switch),
    row(Battery, "battery", 1, G::Power, "Save more on battery", "Pauses and unloads tabs as soon as possible", "power laptop energy", Switch),
    row(Limit, "limit", 0, G::Times, "Memory limit", "Unloads the oldest tabs above it", "ram maximum", Pick(&["No limit", "500 MB", "1 GB", "2 GB", "3 GB", "4 GB"])),
    row(Game, "game", 1, G::Power, "Pause everything during games", "While a game fills the screen. Sound stays", "full screen performance", Switch),
    row(Ads, "block", 1, G::Ads, "Block ads and trackers", "Click the shield to allow a site", "adblock shields", Switch),
    row(Cookies, "cookienotices", 0, G::Annoying, "Block cookie notices", "Some sites may not scroll or load well", "banner consent gdpr", Switch),
    row(CleanLinks, "cleanlinks", 1, G::Ads, "Remove tracking from links", "Cuts codes that follow you between sites", "utm fbclid privacy", Switch),
    row(Hops, "hops", 1, G::Ads, "Skip redirect pages", "Also copies of articles on Google's servers", "amp debounce google facebook", Switch),
    row(Tracking, "tracking", 1, G::Ads, "Tracking protection", "Strict can break sign-in on some sites", "third party cookies", Pick(&["Basic", "Balanced", "Strict"])),
    row(Trackers, "trackers", 1, G::Ads, "Block trackers, not only ads", "Hidden scripts that watch what you do", "analytics privacy", Switch),
    row(Social, "social", 0, G::Annoying, "Block social media buttons", "Like and share buttons on other sites", "facebook twitter", Switch),
    row(SignIn, "signin", 0, G::Annoying, "Block sign-in boxes of other sites", "The one from Google that covers the page", "one tap continue with", Switch),
    row(Annoyances, "annoyances", 0, G::Annoying, "Block other annoyances", "Newsletter boxes, app offers and the like", "popup newsletter", Switch),
    row(Passwords, "passwords", 1, G::Passwords, "Offer to save passwords", "Kept on this PC, locked to your account", "login sign in", Switch),
    row(Https, "https", 1, G::Safe, "Use secure addresses first", "Tells you when a site has none", "https http encryption", Switch),
    row(Keep, "keep", 0, G::History, "Keep history for", "Older pages are forgotten at the next start", "delete days", Pick(&["As long as it fits", "90 days", "30 days", "7 days", "Keep none"])),
    row(HistSort, "histsort", 0, G::History, "History page is sorted", "", "sites visits date", Pick(&["By date", "By website", "By visits"])),
    row(Notify, "notify", 1, G::May, "Let sites ask for notifications", "Off blocks all new requests", "permission", Switch),
    row(Forms, "forms", 1, G::Forms, "Fill in forms", "Names, addresses and the like", "autofill", Switch),
    row(Gpc, "gpc", 1, G::May, "Ask sites not to sell my data", "A signal some sites must follow", "gpc do not track", Switch),
    row(ExitClear, "exitclear", 0, G::History, "Delete cookies when I exit", "You sign in again each time", "clear close", Switch),
    row(Guard, "guard", 1, G::Safe, "Warn about copied commands", "Fake checks make you paste harmful text", "clipboard scam powershell", Switch),
    row(Blend, "blend", 0, G::May, "Make me harder to recognise", "Hides details of this PC. Can break some sites", "fingerprint canvas", Switch),
    row(Lookalike, "lookalike", 1, G::Safe, "Warn about look-alike addresses", "That are nearly those of sites you go to", "phishing typo security", Switch),
    row(Hide, "hide", 0, G::Private, "Hide private windows in screenshots", "Also from screen sharing and Recall", "capture", Switch),
    row(StartPrivate, "startprivate", 0, G::Private, "Always start private", "Nothing is kept, unless you ask for it", "incognito", Switch),
    row(AskSave, "asksave", 0, G::Files, "Ask where to save each file", "Off saves them right away", "download location", Switch),
    row(PrivateBin, "privatebin", 0, G::Files, "Clean up private downloads", "To the recycle bin when the window closes", "delete files incognito", Switch),
    row(DevTools, "devtools", 0, G::Developers, "Developer tools", "Adds them to the menu and right-click", "inspect console f12", Switch),
    row(Slash, "slash", 0, G::Keys, "Type / to find on a page", "Without pressing Ctrl+F", "search as you type", Switch),
    row(SiteKeys, "sitekeys", 1, G::Keys, "Sites may use browser keys", "Off keeps Ctrl+F and others for Aqualite", "shortcuts keyboard", Switch),
    row(Mail, "mail", 0, G::Computer, "Open mail links in", "", "mailto gmail outlook", Pick(&["The mail program of Windows", "Gmail", "Outlook", "Yahoo Mail"])),
    row(Gestures, "gestures", 0, G::Keys, "Mouse gestures", "Hold the right button and draw left or right", "swipe", Switch),
    row(Letters, "letters", 0, G::Keys, "One-letter shortcuts", "z back, x forward, 1 2 tabs, r reload, t new", "keyboard single key", Switch),
    row(Json, "json", 1, G::Developers, "Make JSON files easy to read", "On lines of its own and in colours", "developer data", Switch),
    row(ExtUpdate, "extupdate", 1, G::Extensions, "Keep extensions up to date", "Looks once a day", "automatic", Switch),
    row(RunExt, "runext", 1, G::Extensions, "Run extensions", "Off saves memory. From the next start", "add-ons", Switch),
    row(Gpu, "gpu", 1, G::Computer, "Use the graphics card", "Off can cure flicker. From the next start", "hardware acceleration", Switch),
    row(Update, "update", 1, G::Version, "Automatic updates", "Checks every hour, installs for the next start", "version", Switch),
];

impl Setting {
    pub fn info(self) -> &'static Info {
        &TABLE[self as usize]
    }

    /// The names to choose from, each with the value it stands for.
    pub fn choices(self) -> Vec<(usize, String)> {
        let list = |first: &str, rest: &mut dyn Iterator<Item = &'static str>| std::iter::once(first.to_string()).chain(rest.map(Into::into)).enumerate().collect();
        match self.info().control {
            Switch => vec![],
            Pick(names) if self == Saver => names.iter().zip(SAVERS).enumerate().map(|(i, (n, s))| (i, format!("{n} ({}, {})", time_name(s.1), time_name(s.2).to_lowercase()))).collect(),
            Pick(names) => names.iter().enumerate().map(|(i, n)| (i, n.to_string())).collect(),
            Time => TIMES.iter().map(|t| (t.0, t.1.into())).collect(),
            Control::Theme => THEMES.iter().enumerate().map(|(i, t)| (if i == 0 { 0 } else { i + 1 }, t.name.into())).chain([(AS_WINDOWS, "Same as Windows".into())]).collect(),
            Control::Accent => list("The theme's own", &mut HUES.iter().map(|h| h.0).chain(["Like Windows", "Your own..."])),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Settings([usize; TABLE.len()]);

impl Default for Settings {
    fn default() -> Self {
        Self(std::array::from_fn(|i| TABLE[i].start))
    }
}

impl Settings {
    /// What is not as it came, for a problem report.
    pub fn changed(&self) -> String {
        TABLE.iter().filter(|i| i.set != Saver && self.get(i.set) != i.start).map(|i| format!("{} {}", i.key, self.get(i.set))).collect::<Vec<_>>().join(", ")
    }

    pub fn set(&mut self, s: Setting, v: usize) {
        match s.info().control {
            _ if s == Saver => {
                if let Some(t) = SAVERS.get(v) {
                    (self.0[Freeze as usize], self.0[Close as usize]) = (t.1, t.2);
                }
            }
            Switch => self.0[s as usize] = (v != 0) as usize,
            _ if s.choices().iter().any(|c| c.0 == v) => self.0[s as usize] = v,
            _ => {}
        }
    }

    pub fn get(&self, s: Setting) -> usize {
        if s == Saver {
            return SAVERS.iter().position(|t| (t.1, t.2) == (self.get(Freeze), self.get(Close))).unwrap_or(SAVERS.len());
        }
        self.0[s as usize]
    }

    pub fn on(&self, s: Setting) -> bool {
        self.get(s) != 0
    }

    /// What is chosen, in words.
    pub fn name(&self, s: Setting) -> String {
        let v = self.get(s);
        match s.info().control {
            Switch => if v != 0 { "On" } else { "Off" }.into(),
            Pick(names) => names.get(v).unwrap_or(&"Custom").trim_end_matches('.').into(),
            _ => s.choices().into_iter().find(|c| c.0 == v).map_or(String::new(), |c| c.1.trim_end_matches('.').into()),
        }
    }

    /// Take over a line of settings.txt.
    pub fn read(&mut self, key: &str, value: &str) {
        let Ok(v) = value.parse() else { return };
        if key == "saver" {
            self.set(Saver, v); // version 0.2.1 and older
        } else if let Some(i) = TABLE.iter().find(|i| i.key == key && !key.is_empty()) {
            self.set(i.set, v);
        }
    }

    pub fn lines(&self) -> Vec<(&'static str, usize)> {
        TABLE.iter().filter(|i| !i.key.is_empty()).map(|i| (i.key, self.get(i.set))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_default_themes_become_the_dark_one() {
        for (kept, name) in [("0", "Dark"), ("1", "Dark"), ("2", "Navy"), ("12", "High contrast"), ("13", "Same as Windows")] {
            let mut s = Settings::default();
            s.read("theme", kept);
            assert_eq!(s.name(Theme), name);
        }
    }

    #[test]
    fn search_suggestions_start_on() {
        let mut s = Settings::default();
        s.read("ask", "0"); // what 0.5.1 kept for everybody
        assert!(s.on(Ask));
        s.read("livesearch", "0");
        assert!(!s.on(Ask));
    }

    #[test]
    fn old_freeze_value_still_loads() {
        let mut s = Settings::default();
        assert_eq!(s.get(Freeze), 15);
        assert_eq!(s.name(Freeze), "15 seconds");
        s.read("freeze", "30");
        assert_eq!(s.get(Freeze), 30);
        assert_eq!(s.name(Freeze), "30 seconds");
    }

    #[test]
    fn the_table_is_in_order() {
        for (n, i) in TABLE.iter().enumerate() {
            assert_eq!(i.set as usize, n, "{:?}", i.set);
            assert!(i.name.chars().count() <= 36 && i.note.chars().count() <= 48, "{} / {}", i.name, i.note);
            assert_eq!(TABLE.iter().filter(|o| o.name == i.name || !i.key.is_empty() && o.key == i.key).count(), 1, "{}", i.name);
            let mut s = Settings::default();
            s.set(i.set, i.start);
            assert!(s == Settings::default() && !s.name(i.set).is_empty(), "{}", i.name);
        }
        assert_eq!([Opacity, Corners, Picture].map(|s| s.choices().len()), [OPACITIES.len(), CORNERS.len(), PICTURES.len()]);
        assert_eq!(Accent.choices()[crate::app::OWN_ACCENT].1, "Your own...");
        assert!(ENGINE_NAMES.iter().zip(ENGINES).all(|(n, e)| n.starts_with(e.0)));
    }

    #[test]
    fn every_setting_has_its_place() {
        for (n, (g, section, heading)) in GROUPS.into_iter().enumerate() {
            assert_eq!(g as usize, n, "{heading}");
            assert!(n == 0 || (0..=1).contains(&(section - GROUPS[n - 1].1)), "{heading}"); // no section is in two pieces
            assert!(TABLE.iter().any(|i| i.group == g) || EXTRAS.iter().any(|e| e.group == g), "{heading} is empty");
            assert_eq!(GROUPS.iter().filter(|o| o.2 == heading).count(), 1, "{heading}");
        }
        assert_eq!((GROUPS[0].1, GROUPS[GROUPS.len() - 1].1), (0, SECTIONS.len() - 1));
        // together with `the_table_is_in_order`: each setting and button is on the page once
        for e in &EXTRAS {
            assert_eq!(EXTRAS.iter().filter(|o| o.act == e.act || o.name == e.name).count() + TABLE.iter().filter(|i| i.name == e.name).count(), 1, "{}", e.name);
            assert!(e.note.chars().count() <= 51, "{}", e.note);
        }
    }
}
