//! Every setting in one table: the file, the Settings page, its search and the command search all read it.
use crate::app::{AS_WINDOWS, HUES, THEMES};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Setting {
    Engine, PrivateEngine, Restore, HomeButton, Suggest, Ahead, Ask, SugTabs, SugMarks, SugPages, Copied, KeepWords,
    Theme, Accent, Opacity, Corners, Cursor, CursorSize, CursorFade, Bar, BarLook, BarHome, Side, SideRight, SideWidth, SideSmall, Tree, HideSearch, Compact, Zoom, PageLook, Darken, FullAddress, Offers, FullBar, Underline, PageFont, Outline, Grey,
    Clock, Count, Top, TopRows, Recent, Water, Picture, Offline, MarkTiles,
    Next, OutNext, Jump, Twitch, Autoplay, AutoPip, LastUsed, KeepWindow, Popups, WheelTabs, ClickMute, TabSize, HideCross, DoubleClose, DropGroup, AutoGroup, Traces, AskClose,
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
    pub group: &'static str,
    /// Tucked away behind the group's "More" row.
    pub more: bool,
    pub name: &'static str,
    pub note: &'static str,
    /// Other words people may look for.
    pub also: &'static str,
    pub control: Control,
}

/// Groups in the order of the page, and what their "More" row says.
pub const GROUPS: [(&str, &str); 11] = [("Search and start", "home page, suggestions, private windows"), ("Theme and colours", ""), ("Look", "side tabs, dark websites, address, links"), ("Home page", "tiles, reading offline"), ("Tabs", "sizes, groups, closing, mouse"),
    ("Memory", "times, limits, battery"), ("Blocking", "strictness, lists, your own rules"), ("Privacy", "forms, cookies, notifications"), ("Downloads", "private downloads"), ("Extensions and tools", "keys and mouse"), ("About", "backup, reset, licences")];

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
const fn row(set: Setting, key: &'static str, start: usize, group: usize, more: bool, name: &'static str, note: &'static str, also: &'static str, control: Control) -> Info {
    Info { set, key, start, group: GROUPS[group].0, more, name, note, also, control }
}

/// In the order of `Setting`, which is also the order on the page.
pub const TABLE: [Info; 109] = [
    row(Engine, "engine", 0, 0, false, "Search engine", "For words typed in the address bar", "google duckduckgo bing startpage", Pick(ENGINE_NAMES)),
    row(PrivateEngine, "privateengine", 0, 0, true, "Search engine in private windows", "The first choice uses the same one", "incognito", Pick(&["Same as normal", "DuckDuckGo", "Brave Search", "Startpage"])),
    row(Restore, "restore", 1, 0, false, "Reopen tabs at start", "They load when you click them", "session last time continue", Switch),
    row(HomeButton, "homebutton", 0, 0, true, "Home button", "Next to the reload button", "homepage", Switch),
    row(Suggest, "suggest", 1, 0, true, "Suggest pages while typing", "From your tabs, bookmarks and history", "address autocomplete", Switch),
    row(Ahead, "ahead", 1, 0, true, "Load sites before you open them", "While you type the address or point at a link", "speed fast preload prerender", Switch),
    // called "ask" up to 0.5.1, when it started off and every settings file kept that
    row(Ask, "livesearch", 1, 0, false, "Suggestions from the search engine", "Sends what you type to it. Never in private", "google autocomplete", Switch),
    row(SugTabs, "sugtabs", 1, 0, true, "Suggest open tabs", "While typing in the address bar", "", Switch),
    row(SugMarks, "sugmarks", 1, 0, true, "Suggest bookmarks", "While typing in the address bar", "", Switch),
    row(SugPages, "sugpages", 1, 0, true, "Suggest visited pages", "While typing in the address bar", "history", Switch),
    row(Copied, "copied", 1, 0, true, "Suggest the address you copied", "When you click the address bar", "clipboard", Switch),
    row(KeepWords, "keepwords", 0, 0, true, "Show the search in the address bar", "Instead of the address of the results", "words query", Switch),
    row(Theme, "theme", 0, 1, false, "Theme", "Colours of the window and Aqualite's own pages", "colours dark light black high contrast", Control::Theme),
    row(Accent, "accent", 0, 1, false, "Accent colour", "For switches, icons and lines", "theme colours", Control::Accent),
    row(Opacity, "opacity", 0, 1, false, "Window opacity", "The whole window, websites too", "transparent see through glass theme", Pick(&["100%", "95%", "90%", "85%", "80%", "75%", "70%", "60%", "50%"])),
    row(Corners, "corners", 0, 1, false, "Corners", "Of tabs, buttons and boxes", "round square shape theme", Pick(&["Round", "Slightly round", "Square"])),
    row(Cursor, "cursor", 0, 1, false, "Mouse cursor", "In Aqualite and on websites, not in Windows", "pointer arrow hand mac apple gold fun theme", Pick(crate::cursor::NAMES)),
    row(CursorSize, "cursorsize", 0, 1, false, "Mouse cursor size", "Of the ones that come with Aqualite", "pointer large big theme", Pick(&["Normal", "Large", "Very large", "Huge"])),
    row(CursorFade, "cursorfade", 0, 1, false, "Mouse cursor opacity", "Of the ones that come with Aqualite", "pointer transparent see through theme", Pick(&["100%", "80%", "60%", "40%"])),
    row(Bar, "bar", 1, 2, false, "Bookmarks bar", "Under the address bar", "favourites toolbar", Switch),
    row(BarLook, "barlook", 0, 2, true, "Bookmarks bar shows", "", "icons favicons names", Pick(&["Icons and names", "Names", "Only icons"])),
    row(BarHome, "barhome", 0, 2, true, "Bookmarks bar only on new tabs", "More room for websites", "favourites", Switch),
    row(Side, "side", 0, 2, false, "Tabs on the side", "A list at the left instead of on top", "vertical", Switch),
    row(SideRight, "sideright", 0, 2, true, "Side tabs on the right", "Off puts them at the left", "vertical", Switch),
    row(SideWidth, "sidewidth", 0, 2, true, "Width of the side tabs", "", "vertical column", Pick(&["Normal", "Narrow", "Wide"])),
    row(SideSmall, "sidesmall", 0, 2, true, "Side tabs as icons", "More room for the page", "vertical collapse hover", Pick(&["Never", "Always", "Until the mouse is there"])),
    row(Tree, "tree", 0, 2, true, "Side tabs as a tree", "Indented under the page they came from", "vertical", Switch),
    row(HideSearch, "hidesearch", 0, 2, true, "Hide the tab search button", "Ctrl+Shift+A still opens it", "", Switch),
    row(Compact, "compact", 0, 2, false, "Compact toolbar", "More room for the page", "small density", Switch),
    row(Zoom, "zoom", 0, 2, false, "Page size", "For all sites. Ctrl and + changes one site", "zoom bigger text", Pick(&["100%", "80%", "90%", "110%", "125%", "150%", "175%", "200%"])),
    row(PageLook, "pagelook", 0, 2, true, "Websites that offer both looks", "Light or dark, when a site has both", "dark light mode", Pick(&["Like the theme", "Light", "Dark"])),
    row(Darken, "darken", 0, 2, false, "Dark mode", "The moon button also has brightness and vibrance", "dark reader mode night black", Switch),
    row(FullAddress, "fulladdress", 0, 2, true, "Show the full address", "With https:// in front", "url", Switch),
    row(Offers, "offers", 1, 2, true, "Reader and translate buttons", "In the address bar, where they are of use", "article language", Switch),
    row(FullBar, "fullbar", 1, 2, true, "Toolbar in full screen", "Shows when the mouse is at the top", "f11", Switch),
    row(Underline, "underline", 0, 2, true, "Underline all links", "Makes links easier to see", "accessibility", Switch),
    row(PageFont, "pagefont", 0, 2, true, "Font on all websites", "", "typeface reading dyslexia", Pick(&["The site's own", "Segoe UI", "Verdana", "Georgia", "Comic Sans"])),
    row(Outline, "outline", 0, 2, true, "Bold line around the focus", "For moving through pages with the keyboard", "accessibility tab key outline", Switch),
    row(Grey, "grey", 0, 2, true, "All websites in grey", "Without any colour", "filter grayscale black white", Switch),
    row(Clock, "clock", 1, 3, false, "Clock and date", "At the top of the home page", "time new tab", Switch),
    row(Count, "count", 1, 3, false, "Blocked ads", "How many ads and trackers were stopped", "counter statistics new tab", Switch),
    row(Top, "top", 1, 3, false, "Most visited sites", "Tiles from your history", "speed dial new tab", Switch),
    row(TopRows, "toprows", 0, 3, true, "Lines of most visited sites", "", "rows tiles", Pick(&["1", "2", "3"])),
    // its key was "recent" up to 0.5.1, for a list that was off unless chosen
    row(Recent, "goon", 1, 3, false, "Pages to continue", "The last ones you read and closed", "recent new tab", Switch),
    row(Water, "water", 1, 3, false, "Water at the bottom", "In the colours of the theme", "waves picture new tab", Switch),
    row(Picture, "picture", 0, 3, false, "Strength of the background picture", "Fainter makes the text on it easier to read", "opacity wallpaper image photo", Pick(&["Normal", "Faint", "Strong", "Full"])),
    row(Offline, "offline", 0, 3, true, "Keep pages to read offline", "Saves a copy with Read later", "reading list copy", Switch),
    row(MarkTiles, "marktiles", 0, 3, true, "Show bookmarks as tiles", "On the Bookmarks page", "grid", Switch),
    row(Next, "next", 0, 4, false, "Open new tabs next to this one", "Off opens them at the end", "position", Switch),
    row(OutNext, "outnext", 0, 4, true, "Links from programs open here", "Next to this tab instead of at the end", "position", Switch),
    row(Jump, "jump", 0, 4, true, "Go to new tabs at once", "Also when a link opens in the background", "switch stay foreground", Switch),
    row(Twitch, "twitch", 1, 4, false, "Wait for Twitch streams", "Plays the sound when a channel goes live", "", Switch),
    row(Autoplay, "autoplay", 0, 4, false, "Stop videos from starting alone", "They play when you click them", "autoplay sound", Switch),
    row(AutoPip, "autopip", 0, 4, true, "Small video when I leave its tab", "It goes back when you return", "picture in picture automatic", Switch),
    row(LastUsed, "lastused", 0, 4, true, "Ctrl+Tab goes to the last used tab", "Off goes to the next one in the row", "order recent", Switch),
    row(KeepWindow, "keepwindow", 0, 4, true, "Keep window open without tabs", "Shows a new tab after closing the last", "close", Switch),
    row(Popups, "popups", 1, 4, true, "Small windows for pop-ups", "Off opens them as tabs", "sign in window", Switch),
    row(WheelTabs, "wheeltabs", 0, 4, true, "Mouse wheel changes tabs", "Over the tabs. Off scrolls them", "scroll", Switch),
    row(ClickMute, "clickmute", 1, 4, true, "Click the speaker to mute a tab", "Off only shows which tab plays", "sound", Switch),
    row(TabSize, "tabsize", 0, 4, true, "Narrowest tab", "Wider ones show more, but fewer fit", "minimum width", Pick(&["Small", "Medium", "Large", "Never shrink"])),
    row(HideCross, "hidecross", 0, 4, true, "Hide the cross on tabs", "Middle-click still closes them", "close button", Switch),
    row(DoubleClose, "doubleclose", 0, 4, true, "Double-click closes a tab", "", "", Switch),
    row(DropGroup, "dropgroup", 0, 4, true, "Drop a tab on another to group", "Off only moves it", "drag", Switch),
    row(AutoGroup, "autogroup", 0, 4, true, "Group tabs opened from a page", "Links in new tabs make a group", "automatic", Switch),
    row(Traces, "traces", 0, 4, true, "Mark the tabs used last", "A line under the last three", "recent", Switch),
    row(AskClose, "askclose", 0, 4, true, "Ask before closing the window", "Only with more than one tab", "warn quit exit", Switch),
    row(Saver, "", 0, 5, false, "Memory saver", "How soon background tabs are unloaded", "ram sleep", Pick(&["Save the most", "Balanced", "Keep tabs loaded"])),
    row(Freeze, "freeze", SAVERS[0].1, 5, true, "Pause background tabs after", "Not while playing sound or downloading", "freeze sleep suspend", Time),
    row(Close, "close", SAVERS[0].2, 5, true, "Unload background tabs after", "They load again when you open them", "shut down sleep discard", Time),
    row(Minimised, "minimised", 1, 5, true, "Pause everything while minimised", "Also the tab in front", "freeze", Switch),
    row(Trim, "trim", 1, 5, true, "Use less memory in open pages", "Slower when memory is nearly full", "ram", Switch),
    row(Battery, "battery", 1, 5, true, "Save more on battery", "Pauses and unloads tabs as soon as possible", "power laptop energy", Switch),
    row(Limit, "limit", 0, 5, true, "Memory limit", "Unloads the oldest tabs above it", "ram maximum", Pick(&["No limit", "500 MB", "1 GB", "2 GB", "3 GB", "4 GB"])),
    row(Game, "game", 1, 5, true, "Pause everything during games", "While a game fills the screen. Sound stays", "full screen performance", Switch),
    row(Ads, "block", 1, 6, false, "Block ads and trackers", "Click the shield to allow a site", "adblock shield", Switch),
    row(Cookies, "cookienotices", 0, 6, false, "Block cookie notices", "Some sites may not scroll or load well", "banner consent gdpr", Switch),
    row(CleanLinks, "cleanlinks", 1, 6, false, "Remove tracking from links", "Cuts codes that follow you between sites", "utm fbclid privacy", Switch),
    row(Hops, "hops", 1, 6, true, "Skip redirect pages", "Also copies of articles on Google's servers", "amp debounce google facebook", Switch),
    row(Tracking, "tracking", 1, 6, true, "Tracking protection", "Strict can break sign-in on some sites", "third party cookies", Pick(&["Basic", "Balanced", "Strict"])),
    row(Trackers, "trackers", 1, 6, true, "Block trackers, not only ads", "Hidden scripts that watch what you do", "analytics privacy", Switch),
    row(Social, "social", 0, 6, true, "Block social media buttons", "Like and share buttons on other sites", "facebook twitter", Switch),
    row(SignIn, "signin", 0, 6, true, "Block sign-in boxes of other sites", "The one from Google that covers the page", "one tap continue with", Switch),
    row(Annoyances, "annoyances", 0, 6, true, "Block other annoyances", "Newsletter boxes, app offers and the like", "popup newsletter", Switch),
    row(Passwords, "passwords", 1, 7, false, "Offer to save passwords", "Kept on this PC, locked to your account", "login sign in", Switch),
    row(Https, "https", 1, 7, false, "Use secure addresses first", "Tells you when a site has none", "https http encryption", Switch),
    row(Keep, "keep", 0, 7, false, "Keep history for", "Older pages are forgotten at the next start", "delete days", Pick(&["As long as it fits", "90 days", "30 days", "7 days", "Keep none"])),
    row(HistSort, "histsort", 0, 7, true, "History page is sorted", "", "sites visits date", Pick(&["By date", "By website", "By visits"])),
    row(Notify, "notify", 1, 7, true, "Let sites ask for notifications", "Off blocks all new requests", "permission", Switch),
    row(Forms, "forms", 1, 7, true, "Fill in forms", "Names, addresses and the like", "autofill", Switch),
    row(Gpc, "gpc", 1, 7, true, "Ask sites not to sell my data", "A signal some sites must follow", "gpc do not track", Switch),
    row(ExitClear, "exitclear", 0, 7, true, "Delete cookies when I exit", "You sign in again each time", "clear close", Switch),
    row(Guard, "guard", 1, 7, true, "Warn about copied commands", "Fake checks make you paste harmful text", "clipboard scam powershell", Switch),
    row(Blend, "blend", 0, 7, true, "Make me harder to recognise", "Hides details of this PC. Can break some sites", "fingerprint canvas", Switch),
    row(Lookalike, "lookalike", 1, 7, true, "Warn about look-alike addresses", "That are nearly those of sites you go to", "phishing typo security", Switch),
    row(Hide, "hide", 0, 7, true, "Hide private windows in screenshots", "Also from screen sharing and Recall", "capture", Switch),
    row(StartPrivate, "startprivate", 0, 7, true, "Always start private", "Nothing is kept, unless you ask for it", "incognito", Switch),
    row(AskSave, "asksave", 0, 8, false, "Ask where to save each file", "Off saves them right away", "download location", Switch),
    row(PrivateBin, "privatebin", 0, 8, true, "Clean up private downloads", "To the recycle bin when the window closes", "delete files incognito", Switch),
    row(DevTools, "devtools", 0, 9, false, "Developer tools", "Adds them to the menu and right-click", "inspect console f12", Switch),
    row(Slash, "slash", 0, 9, true, "Type / to find on a page", "Without pressing Ctrl+F", "search as you type", Switch),
    row(SiteKeys, "sitekeys", 1, 9, true, "Sites may use browser keys", "Off keeps Ctrl+F and others for Aqualite", "shortcuts keyboard", Switch),
    row(Mail, "mail", 0, 9, true, "Open mail links in", "", "mailto gmail outlook", Pick(&["The mail program of Windows", "Gmail", "Outlook", "Yahoo Mail"])),
    row(Gestures, "gestures", 0, 9, false, "Mouse gestures", "Hold the right button and draw left or right", "swipe", Switch),
    row(Letters, "letters", 0, 9, true, "One-letter shortcuts", "z back, x forward, 1 2 tabs, r reload, t new", "keyboard single key", Switch),
    row(Json, "json", 1, 9, true, "Make JSON files easy to read", "On lines of its own and in colours", "developer data", Switch),
    row(ExtUpdate, "extupdate", 1, 9, true, "Keep extensions up to date", "Looks once a day", "automatic", Switch),
    row(RunExt, "runext", 1, 9, true, "Run extensions", "Off saves memory. From the next start", "add-ons", Switch),
    row(Gpu, "gpu", 1, 9, true, "Use the graphics card", "Off can cure flicker. From the next start", "hardware acceleration", Switch),
    row(Update, "update", 1, 10, false, "Automatic updates", "Checks every hour, installs for the next start", "version", Switch),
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
            assert!(GROUPS.iter().any(|g| g.0 == i.group && (!i.more || !g.1.is_empty())), "{}", i.name);
            assert_eq!(TABLE.iter().filter(|o| o.name == i.name || !i.key.is_empty() && o.key == i.key).count(), 1, "{}", i.name);
            let mut s = Settings::default();
            s.set(i.set, i.start);
            assert!(s == Settings::default() && !s.name(i.set).is_empty(), "{}", i.name);
        }
        assert_eq!([Opacity, Corners, Picture].map(|s| s.choices().len()), [OPACITIES.len(), CORNERS.len(), PICTURES.len()]);
        assert_eq!(Accent.choices()[crate::app::OWN_ACCENT].1, "Your own...");
        assert!(ENGINE_NAMES.iter().zip(ENGINES).all(|(n, e)| n.starts_with(e.0)));
    }
}
