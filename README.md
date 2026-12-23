# Aqualite

A small, low-memory web browser for Windows.

**[Download Aqualite.exe](https://github.com/Dolev24/aqualite/releases/latest/download/Aqualite.exe)**

It is a single file with nothing to install. Put it in a folder you can change, such as Documents, and
open it. Windows may warn that it doesn't know the publisher, because the file has no Microsoft-recognised certificate.

- Background tabs go to sleep to save memory, and load again when you open them.
- Blocks ads and trackers.
- Runs many Chrome extensions.
- Bookmarks bar, history search, private windows, and tabs that come back after a restart.
- A Twitch tab can wait for a channel to go live and then play its sound.

Needs 64-bit Windows 10 or 11 with Microsoft's WebView2, which Windows 11 already has. On Windows 10, get
it from [Microsoft](https://developer.microsoft.com/microsoft-edge/webview2/) if Aqualite can't show pages.

Aqualite looks here for a new version every hour and uses it the next time you open it. It installs only files signed with
our own key. You can switch updates off in Settings.

The open source parts it is built with are listed in `third-party.txt` with each version.
