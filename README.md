# Aqualite

**[Download Aqualite.exe](https://github.com/Dolev24/aqualite/releases/latest/download/Aqualite.exe)**

A single file with nothing to install. Put it in a folder you can change, such as Documents, and open it. Windows may warn
that it doesn't know the publisher, because the file has no Microsoft-recognised certificate. Needs 64-bit Windows 10 or 11 with
Microsoft's WebView2, which Windows 11 already has. On Windows 10, get it from
[Microsoft](https://developer.microsoft.com/microsoft-edge/webview2/) if Aqualite can't show pages.

A small Windows browser written in Rust. The window, tabs and toolbar are plain Win32, so they use
about 10 MB. Pages are drawn by WebView2, the Chromium engine that comes with Windows.

- **Tabs** that only start a page when you open one, on top or in a list at the side. Pin them, put them in coloured
  groups, name them, search them, or show up to four side by side. Drag one out for a new window, or into another window.
  Workspaces keep sets of tabs apart, and a side panel keeps one site beside the others.
- **More than one of you.** Right-click a tab for a separate login: the same site opens next to it, signed in as somebody
  else. Profiles have everything of their own.
- **Address bar** that shows the pages you visited last when you click it, opens addresses, suggests open tabs, bookmarks
  and visited pages, shows Google's suggestions while you type (or those of DuckDuckGo, Brave or Ecosia; never in private
  windows, and Settings can turn it off), does sums (`12*7`), searches one website (`:w whale` for Wikipedia) and finds every command
  (`> dark`). Six search engines, or your own. Drag text from a page to the tabs to search for it.
- **A head start.** A site you visit often starts loading while you type its address or point at it, so it is
  there sooner. Never in private windows.
- **Ad and tracker blocking** with Brave's filter engine, EasyList, EasyPrivacy and uBlock's lists. They refresh
  every four days. Click the shield to allow ads on a site (a middle click does it at once), or to hide a part of a page for good. Cookie notices, social
  buttons and other annoyances can be blocked too. Your own rules go in `my-filters.txt` (Settings, Blocking).
- **Sleeping tabs.** Background tabs are frozen after 15 seconds and shut down after 5 minutes, and load again
  when you open them. "Memory saver" in Settings has two milder choices, and lets you set each time yourself, a memory
  limit, and sites that stay loaded. More is saved on battery, during games and while the window is minimised. Tabs that
  play sound, are downloading, or hold something you typed are not shut down.
- **Settings in sections.** A menu at the left has thirteen of them, and one search box looks through all.
- **Lighting and dark mode, built in.** The moon in the toolbar has sliders for brightness, contrast, vibrance, sepia and grayscale
  that work on every page, and pages in their original colours, dark or light. Dark mode has the engine of the [Dark Reader](https://github.com/darkreader/darkreader) extension with its
  fixes for thousands of websites, so pages look the same as with that, and the same choices: fonts, a list of sites, settings for one site, and hours, sunset or Windows
  to switch it on. A middle click on the moon switches this site.
  The page follows a slider while it moves, and a double-click sets it back. Hold the eye to see a page's own colours.
  Alt+Shift+D is for all websites, Alt+Shift+A for the one in front. Pop-ups of extensions keep their own colours.
- **Copy without a right click.** A tiny button beside words you select with the mouse copies them. Can be switched off in Settings.
- **Page tools:** reader view, read aloud, translate a whole page in place, also what loads later (on this PC, right-click the button for languages, or to always translate one), or the words you select (in a small box, on this PC, or with DeepL and your own key), QR code, screenshots of the screen or
  the whole page, save as PDF, small video window, video speed, allow copying, remove floating bars, old copies of
  missing pages.
- **Waiting for a Twitch stream.** A background tab on an offline channel shuts down, checks once a minute
  whether the channel is live, and then plays just the sound until you open the tab.
- **Volume for each tab**, up to 800%. The speaker in the toolbar opens a slider for the open tab and shows how
  loud the browser is right now. "All tabs" below it lists the tabs of every window, each with its own slider, and those
  that play sound first. A tab that plays sound has a speaker too; click it to mute the tab.
- **Bookmarks** with folders, a Read later list, notes, downloads, and one page to search open tabs, closed tabs and
  history. Drag one from the bar between two tabs to open it there, or onto a tab to open it in that tab. Import from Chrome, Brave, Edge or a file, and export to a file.
- **Privacy:** secure addresses first, tracking codes cut from links, permissions for each site, clear data by kind and time
  or at every exit, a warning when a page puts a command on the clipboard, and private windows that keep no history or
  cookies and run no extensions.
- **Twelve themes**, dark unless you choose another or "Same as Windows", colours of your own for the background, the tabs, the text and the accent (always kept readable), window opacity, round or square corners, 44 mouse cursors in four sizes and four strengths, fonts for all websites, a compact toolbar, page size, high contrast and Windows' text size.
- **Your tabs come back** after a restart and load when you click them.
- **Updates itself** from the public download page: looks every hour, and starts the new version the next time
  you open it. Takes only files signed with our own key. Can be switched off in Settings.
- **Chrome extensions** from the Chrome Web Store or a folder. See below.

`F1` opens the help page: every command with its key, and what to do when something goes wrong. `FEATURES.md` says for
every feature of Chrome, Edge, Firefox, Brave and Opera whether it is here, and why not when it isn't.

## Extensions

Open an extension's page in the Chrome Web Store and click "Add to Aqualite", the button that says "Add to
Chrome" in Chrome. Aqualite shows what the extension may do and asks before adding it. Themes can't be added.
The puzzle piece in the toolbar lists them: those that can see or change the open page first. A click on one opens its
pop-up, which is as large as what is in it, up to 800 x 600, and the pin gives it an icon of its own in the toolbar. The three dots, or a right-click on such an icon, have its
options, switch it off and on, and remove it. The extensions page does the same, says what each may do, and adds one from a
folder. An extension without an icon that can be drawn (SVG can't) has a puzzle piece. In a narrow window the icons that
don't fit stay in the list.

A window can be as narrow as a chat, 300 pixels. The buttons that have no room then are in the main menu.

WebView2 runs the extensions but offers less than Chrome does:

- No numbers on the icons. Extensions that only react to a click on their icon can't be started.
- No access per site: an extension can see the sites it asked for when it was added.
- An extension's background part can't tell which tab is in front, so per-site switches may not work in
  some pop-ups (Dark Reader's, for example). Pop-ups that look it up themselves are fine.
- Only current extensions (Manifest V3).
- Extensions don't update themselves. "Look for newer versions" on the extensions page does it.

## Shortcuts

| Keys | What it does |
| --- | --- |
| Ctrl+Shift+P, or `>` in the address bar | Find a command |
| Ctrl+T, Ctrl+W, Ctrl+Shift+T | New tab, close tab, reopen closed tab |
| Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+1 to 9 | Switch tabs |
| Ctrl+Shift+PgUp, Ctrl+Shift+PgDn | Move the tab |
| Ctrl+N, Ctrl+Shift+N | New window, new private window |
| Ctrl+Shift+A or Ctrl+H, Ctrl+J | Tabs and history, downloads |
| Ctrl+L | Address bar and recent pages |
| Ctrl+D, Ctrl+Shift+O | Bookmark this page, show bookmarks |
| F9, Ctrl+Shift+U, Ctrl+Shift+S | Reader view, read aloud, screenshot |
| Ctrl+M | Mute or unmute this tab |
| F6, Shift+F6 | Next and previous part of the window |
| Ctrl+, and F1 | Settings, help |

The help page has them all.

## Build

Needs Rust and the Microsoft C++ Build Tools.

    cargo test
    cargo build --release

The program is `target\release\aqualite.exe`. It is a single file.

## Publish a version

For whoever has the signing key. Raise `version` in `Cargo.toml`, commit to `main`, then:

    pwsh release.ps1 "What changed"

It tests, builds and signs, puts the source here as one commit and publishes the program under Releases. Every open copy of
Aqualite gets it within an hour and runs it from its next start. `-DryRun` does all but publish.

The key is never in the repository. `release.local.ps1`, which git ignores, says where it is: `$pem = 'path to the key'`.
A copy you build yourself looks for updates here too, and would be replaced by the published one: switch updates off in its Settings.

## Where things are

| File | What it holds |
| --- | --- |
| `src/main.rs` | Start-up, the window procedure, the event queue |
| `src/app.rs` | The app: its events and actions |
| `src/app/tabs.rs`, `layout.rs`, `draw.rs`, `menus.rs` | Tabs and sessions, where everything is, painting, all menus |
| `src/app/pages.rs` | Our own pages (home, history, settings, help and so on) and suggestions |
| `src/frames.rs`, `src/app/several.rs` | All windows of the program, workspaces, dragging tabs between windows |
| `src/app/boxes.rs` | Containers, profiles and the side panel |
| `src/translate.rs`, `src/translate/`, `src/app/translate.rs`, `src/app/live.rs` | Selected words in another language, in a small box, and whole pages in place |
| `src/app/privacy.rs`, `extra.rs`, `bar.rs` | Cookies page, safety check and locking; smaller tools; the address bar |
| `src/app/ahead.rs` | Starting the engine, and loading a site, before it is asked for |
| `src/app/drop.rs`, `access.rs`, `webapps.rs` | What is dropped on the window, screen readers, the list of site apps |
| `src/app/slide.rs` | The tabs making room when one is opened, and moving into the gap when one is closed |
| `src/app/scroll.rs` | Scrolling and keyboard movement in those pages |
| `src/app/library.rs` | Downloads, notes, undo, import, backup, clearing |
| `src/app/site.rs` | Everything for one site: its menu, zoom, permissions, secure address, page tools |
| `src/commands.rs`, `src/settings.rs` | The tables of commands with their keys, and of settings |
| `src/ask.rs`, `src/system.rs`, `src/tools.rs`, `src/sites.rs` | Questions, small Windows things, scripts for pages, what is kept for each site |
| `src/app/icons.rs` | The icons, drawn as lines |
| `src/app/exts.rs` | Pinned extensions, and the list under the puzzle piece |
| `src/app/card.rs` | The card for questions and messages |
| `src/app/unmark.rs` | The card that asks before the star removes a bookmark |
| `src/app/volume.rs` | The speaker button, its slider and the list of all tabs |
| `src/web.rs` | Everything that talks to WebView2 |
| `src/dark.rs`, `src/dark/`, `src/app/dark.rs` | Lighting: the filter over pages, what Dark Reader does in the background, its own code for the pages and lists, the menu under the moon |
| `darkreader/` | Makes `src/dark/` out of a newer version of Dark Reader. Not needed for building |
| `src/cursor.rs`, `src/cursor.js` | The mouse cursors to choose from, for the window and for pages |
| `src/copy.js` | The small copy button beside selected words |
| `src/volume.js` | Runs in every page and scales what it plays |
| `src/sound.rs` | How loud the browser is, as Windows measures it, and its name in the volume mixer |
| `src/shield.rs`, `src/shield/` | Ad blocking |
| `src/twitch.rs` | Checking whether Twitch channels are live |
| `src/update.rs` | Getting new versions |
| `src/ext.rs` | Fetching and reading extensions |
| `src/popfit.js` | Works out in an extension's pop-up how large it wants to be |
| `src/store.rs` | Bookmarks, history, address parsing |

User data is in `%LOCALAPPDATA%\Aqualite`. A folder called `data` next to the program is used instead when there is one, for a
USB stick. Set `AQUALITE_DATA` to use another folder,
and `AQUALITE_THEME` to `light` or `dark` to test the theme "Same as Windows".
The browser used to be called Ferrite; the first start moves that data over.
`assets/aqualite.res` is `assets/aqualite.rc` compiled with `rc.exe`; rebuild it if the icon or the name changes.

## Known limits

- Some sound can't go above 100%: calls, protected video, and media a site takes from another site that doesn't
  allow it. The volume box says so. If a player that was made louder switches to such media, it goes silent until
  you reload the page.
- Every normal window after the first is a second program that starts without your tabs and does not save its own. Saved passwords (kept by WebView2) can't be listed or exported. They can be imported: Settings, Privacy, Import passwords.
- Screen readers hear a tab or button when F6 or the arrows reach it, but can't list them all.
- The interface is in English only.

## Licence

MIT, see `LICENSE`. The parts made by others keep their own: Dark Reader in `src/dark` (MIT), Firefox's translator in
`src/translate/engine.js` (MPL 2.0), and the crates. `third-party.txt` lists them all with their texts.
