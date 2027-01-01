//! Aqualite: a small Windows browser. The window is plain Win32, pages are drawn by WebView2.
#![windows_subsystem = "windows"]

mod app;
mod ask;
mod clean;
mod commands;
mod cursor;
mod dark;
mod deepl;
mod ext;
mod frames;
mod passwords;
mod settings;
mod shield;
mod sites;
mod sound;
mod store;
mod system;
mod tools;
mod translate;
mod twitch;
mod update;
mod web;

use app::{Action, App, Between, Ev, How, Input, New, PartKey, Windows, landed, towed};
use frames::{BUS, drain, push_to, read_at, top};
use std::{cell::RefCell, path::PathBuf};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::DwmFlush, Gdi::*, GdiPlus::{GdiplusStartup, GdiplusStartupInput}},
        System::{DataExchange::COPYDATASTRUCT, LibraryLoader::*},
        UI::{Accessibility::UiaRootObjectId, Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

pub const WM_EVENT: u32 = WM_APP + 1;
const WM_FILTERS: u32 = WM_APP + 2;
// Posted by `App` for things that run their own message loop and so can't happen while it is busy.
pub const WM_MENU: u32 = WM_APP + 3;
pub const WM_ASK: u32 = WM_APP + 4;
const WM_OFFER: u32 = WM_APP + 5;
const WM_CHANNELS: u32 = WM_APP + 6;
const WM_NEWS: u32 = WM_APP + 30;
const WM_UPDATE: u32 = WM_APP + 7;
pub const WM_ARROWS: u32 = WM_APP + 8;
// timers of a window, and the filters and the update of the program; 6 is in volume.rs
const TIMER_SLEEP: usize = 1;
const TIMER_FILTERS: usize = 2;
const TIMER_UPDATE: usize = 3;
const TIMER_EXTENSIONS: usize = 12;
pub const TIMER_SCROLL: usize = 4;
pub const TIMER_NOTICE: usize = 5;
pub const TIMER_KEY: usize = 7;
pub const TIMER_CLOCK: usize = 8;
pub const TIMER_LEAVE: usize = 9;
pub const TIMER_PEEK: usize = 10;
pub const TIMER_AHEAD: usize = 13;
pub const TIMER_SLIDE: usize = 14;
pub const TIMER_PANEL: usize = 15;

/// What every window of this program has in common.
struct Setup {
    class: HSTRING,
    dir: PathBuf,
    private: bool,
}

thread_local!(static SETUP: RefCell<Option<Setup>> = const { RefCell::new(None) });

/// Move a scroll of our own pages along, and show it straight away.
fn step_scroll(hwnd: HWND) {
    let list = frames::change(hwnd, |a| {
        a.scroll_step();
        a.list
    });
    if let Some(list) = list {
        let _ = unsafe { UpdateWindow(list) };
    }
}

/// The same for the tabs, after one was opened or closed.
fn step_slide(hwnd: HWND) {
    if frames::change(hwnd, App::slide_step).is_some() {
        let _ = unsafe { UpdateWindow(hwnd) };
    }
}

fn point(lp: LPARAM) -> POINT {
    POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 }
}

/// Fetch from the Chrome Web Store in the background, then ask.
pub fn fetch_extension(dir: PathBuf, id: String, edge: bool) {
    let main = BUS.get().0 as isize;
    std::thread::spawn(move || {
        let offer = ext::fetch(&dir, &id, &web::engine_version(), edge);
        ext::OFFERS.lock().unwrap().push(offer);
        let _ = unsafe { PostMessageW(Some(HWND(main as _)), WM_OFFER, WPARAM(0), LPARAM(0)) };
    });
}

/// Look for a new version in the background. `asked`: the user wants to hear the answer.
pub fn check_update(asked: bool) {
    let main = BUS.get().0 as isize;
    std::thread::spawn(move || {
        let found = update::run();
        *update::RESULT.lock().unwrap() = Some(found);
        let _ = unsafe { PostMessageW(Some(HWND(main as _)), WM_UPDATE, WPARAM(asked as usize), LPARAM(0)) };
    });
}

/// What `in_background` found out, each with the window that asked.
static NEWS: std::sync::Mutex<Vec<(isize, app::News)>> = std::sync::Mutex::new(Vec::new());

/// Do something slow on a thread of its own, and tell the window about it.
pub fn in_background(hwnd: HWND, job: impl FnOnce() -> Option<app::News> + Send + 'static) {
    let (main, to) = (BUS.get().0 as isize, hwnd.0 as isize);
    std::thread::spawn(move || {
        if let Some(news) = job() {
            NEWS.lock().unwrap().push((to, news));
            let _ = unsafe { PostMessageW(Some(HWND(main as _)), WM_NEWS, WPARAM(0), LPARAM(0)) };
        }
    });
}

/// Look up in the background which Twitch channels are live.
pub fn check_channels(names: Vec<String>) {
    let main = BUS.get().0 as isize;
    std::thread::spawn(move || {
        let found: Vec<_> = names.into_iter().filter_map(|n| twitch::is_live(&n).map(|live| (n, live))).collect();
        twitch::RESULTS.lock().unwrap().extend(found);
        let _ = unsafe { PostMessageW(Some(HWND(main as _)), WM_CHANNELS, WPARAM(0), LPARAM(0)) };
    });
}

/// The window that nobody sees: for news from other threads and for what happens once for the whole program.
extern "system" fn bus_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let push = |ev| push_to(frames::here(), ev);
    unsafe {
        match msg {
            WM_EVENT => {
                drain();
                app::menu_news();
            }
            WM_FILTERS => shield::with(|s| s.load()),
            WM_ASK => ask::run(),
            WM_OFFER => {
                let offers = std::mem::take(&mut *ext::OFFERS.lock().unwrap());
                offers.into_iter().for_each(|o| push(Ev::Offer(o)));
            }
            WM_NEWS => std::mem::take(&mut *NEWS.lock().unwrap()).into_iter().for_each(|(to, n)| push_to(HWND(to as _), Ev::News(n))),
            WM_CHANNELS => push(Ev::Channels(std::mem::take(&mut *twitch::RESULTS.lock().unwrap()))),
            WM_UPDATE => {
                if let Some(found) = update::RESULT.lock().unwrap().take() {
                    push(Ev::Updated(found, wp.0 != 0));
                }
            }
            WM_TIMER if wp.0 == TIMER_FILTERS => {
                SetTimer(Some(hwnd), TIMER_FILTERS, shield::with(|s| s.next_check()), None);
                update_filters(false);
            }
            WM_TIMER if wp.0 == TIMER_UPDATE => {
                SetTimer(Some(hwnd), TIMER_UPDATE, 3600 * 1000, None);
                push(Ev::UpdateCheck);
            }
            WM_TIMER if wp.0 == TIMER_EXTENSIONS => {
                SetTimer(Some(hwnd), TIMER_EXTENSIONS, 24 * 3600 * 1000, None);
                push(Ev::ExtensionCheck);
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let push = |ev| push_to(hwnd, ev);
    unsafe {
        match msg {
            WM_MENU => app::show_menu(hwnd),
            WM_ARROWS => {
                read_at(hwnd, |a| a.draw_arrows(HWND(wp.0 as _)));
            }
            WM_MEASUREITEM if (*(lp.0 as *const MEASUREITEMSTRUCT)).CtlType == ODT_MENU => {
                read_at(hwnd, |a| a.measure_menu(&mut *(lp.0 as *mut MEASUREITEMSTRUCT)));
                return LRESULT(1);
            }
            WM_MENUCHAR => return app::menu_letter((wp.0 & 0xffff) as u32, HMENU(lp.0 as _)),
            // only the search box and the address bar send this; the address bar has its own handling
            WM_COMMAND if (wp.0 >> 16) as u32 == BN_CLICKED && read_at(hwnd, |a| a.notice.0 as isize) == Some(lp.0) => push(Ev::Do(Action::NoticeButton)),
            WM_COMMAND if (wp.0 >> 16) as u32 == EN_SETFOCUS => push(Ev::Repaint),
            WM_COMMAND if (wp.0 >> 16) as u32 == EN_KILLFOCUS => {
                push(Ev::HideDrops);
                push(Ev::Left(HWND(lp.0 as _)));
                push(Ev::Repaint);
            }
            WM_COMMAND if (wp.0 >> 16) as u32 == EN_CHANGE => {
                // only when the hint comes or goes: the box draws each letter itself, and wiped first it flashes
                let text = (GetWindowTextLengthW(HWND(lp.0 as _)) > 0) as isize;
                if SetWindowLongPtrW(HWND(lp.0 as _), GWLP_USERDATA, text) != text {
                    let _ = InvalidateRect(Some(HWND(lp.0 as _)), None, true);
                }
                push(Ev::Filter(HWND(lp.0 as _)));
            }
            WM_RBUTTONUP => push(Ev::RightClick(point(lp))),
            WM_PAINT => {
                frames::change(hwnd, App::aim_slide);
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                let drawn = read_at(hwnd, |a| a.paint(dc, ps.rcPaint)).is_some();
                let _ = EndPaint(hwnd, &ps);
                if !drawn {
                    push(Ev::Repaint);
                }
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_NCCALCSIZE if wp.0 != 0 => {
                // no system title bar: the tab strip goes all the way up
                let r = &mut (*(lp.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                let top = r.top;
                DefWindowProcW(hwnd, msg, wp, lp);
                r.top = top + if IsZoomed(hwnd).as_bool() && GetWindowLongPtrW(hwnd, GWL_STYLE) & WS_THICKFRAME.0 as isize != 0 { frame(hwnd) } else { 0 };
                return LRESULT(0);
            }
            WM_NCHITTEST => {
                let hit = DefWindowProcW(hwnd, msg, wp, lp);
                if hit.0 != HTCLIENT as isize {
                    return hit;
                }
                let mut p = point(lp);
                let _ = ScreenToClient(hwnd, &mut p);
                let over = read_at(hwnd, |a| a.frame_hit(p)).unwrap_or(HTCLIENT);
                if over == HTCAPTION && p.y < frame(hwnd) / 2 && !IsZoomed(hwnd).as_bool() {
                    return LRESULT(HTTOP as isize);
                }
                return LRESULT(over as isize);
            }
            WM_MOUSEMOVE | WM_NCMOUSEMOVE => {
                let mut p = point(lp);
                let nc = msg == WM_NCMOUSEMOVE;
                if nc {
                    let _ = ScreenToClient(hwnd, &mut p);
                }
                let flags = if nc { TME_LEAVE | TME_NONCLIENT } else { TME_LEAVE };
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: flags, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
                push(Ev::Hover(Some(p), !nc && wp.0 & 1 != 0));
                if nc {
                    return DefWindowProcW(hwnd, msg, wp, lp);
                }
            }
            // a test's mouse is never really there, so Windows says right away that it left
            #[cfg(debug_assertions)]
            WM_MOUSELEAVE | WM_NCMOUSELEAVE if std::env::var_os("AQUALITE_MOUSE").is_some() => {}
            WM_MOUSELEAVE | WM_NCMOUSELEAVE => push(Ev::Hover(None, false)),
            WM_NCLBUTTONDOWN if matches!(wp.0 as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE) => {}
            WM_NCLBUTTONDOWN => {
                push(Ev::HideDrops);
                push(Ev::Sound(Input::Close)); // the empty tab strip is a click elsewhere too
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            WM_NCLBUTTONUP if matches!(wp.0 as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE) => {
                let cmd = match wp.0 as u32 {
                    HTMINBUTTON => SC_MINIMIZE,
                    HTCLOSE => SC_CLOSE,
                    _ if IsZoomed(hwnd).as_bool() => SC_RESTORE,
                    _ => SC_MAXIMIZE,
                };
                let _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(cmd as usize), LPARAM(0));
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                SetCapture(hwnd); // a drag goes on outside the window
                push(Ev::Click(point(lp), wp.0 as u32, msg == WM_LBUTTONDBLCLK));
            }
            WM_MBUTTONUP => push(Ev::MiddleClick(point(lp))),
            WM_LBUTTONUP => {
                push(Ev::Released(true));
                let _ = ReleaseCapture();
            }
            WM_CAPTURECHANGED if HWND(lp.0 as _) != hwnd => push(Ev::Released(false)),
            WM_MOVING => {
                towed(hwnd, &mut *(lp.0 as *mut RECT));
                return LRESULT(1);
            }
            WM_EXITSIZEMOVE => landed(hwnd),
            WM_ACTIVATE => {
                if wp.0 & 0xffff != 0 {
                    frames::used(hwnd);
                } else if read_at(hwnd, App::pulling).flatten().is_some() {
                    push(Ev::Released(false));
                }
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            WM_SETCURSOR if lp.0 as u32 & 0xffff == HTCLIENT && read_at(hwnd, App::on_divider) == Some(true) => {
                SetCursor(LoadCursorW(None, if read_at(hwnd, App::on_divider2) == Some(true) { IDC_SIZENS } else { IDC_SIZEWE }).ok());
                return LRESULT(1);
            }
            WM_SETCURSOR if cursor::show(hwnd, wp, lp) => return LRESULT(1),
            // a menu begins with the arrow of Windows and asks nobody
            WM_ENTERIDLE if wp.0 == MSGF_MENU as usize => {
                cursor::show(hwnd, WPARAM(hwnd.0 as usize), LPARAM(HTCLIENT as isize));
                app::menu_idle(hwnd);
            }
            WM_MOUSEWHEEL => push(Ev::WindowWheel((wp.0 >> 16) as i16 as i32, point(lp))),
            // someone wants a locked window back
            WM_QUERYOPEN if app::locked() => {
                push(Ev::Between(Between::Unlock));
                return LRESULT(0);
            }
            WM_SIZE => push(Ev::Layout),
            WM_MOVE => push(Ev::Moved),
            WM_SETFOCUS => push(Ev::Focus),
            WM_DPICHANGED => {
                let r = &*(lp.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                push(Ev::Theme);
            }
            WM_SETTINGCHANGE => push(Ev::Theme),
            WM_GETMINMAXINFO => {
                let dpi = GetDpiForWindow(hwnd) as i32;
                // with room for the frame; tabs at the side put the window buttons beside the toolbar, which takes more
                let least = if read_at(hwnd, App::needs_width) == Some(true) { 436 } else { 316 };
                (*(lp.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: least * dpi / 96, y: 320 * dpi / 96 };
            }
            // a button is filled with this before it is drawn, else in light grey; ours cover all of it
            WM_CTLCOLORBTN => return LRESULT(GetStockObject(NULL_BRUSH).0 as isize),
            // the last one is what an extension's pop-up stands on
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORSTATIC => {
                if let Some(brush) = read_at(hwnd, |a| a.control_colors(HDC(wp.0 as _), msg == WM_CTLCOLOREDIT)) {
                    return LRESULT(brush.0 as isize);
                }
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            WM_DRAWITEM => {
                let d = &*(lp.0 as *const DRAWITEMSTRUCT);
                read_at(hwnd, |a| if d.CtlType == ODT_MENU { a.draw_menu(d); true } else { a.draw_notice(d) || a.draw_sound(d) || a.draw_unmark(d) || { a.draw_row(d); true } });
                return LRESULT(1);
            }
            WM_VSCROLL => {
                push(Ev::ScrollBar(SCROLLBAR_COMMAND((wp.0 & 0xffff) as i32)));
                drain();
                read_at(hwnd, |a| a.list).map(|l| UpdateWindow(l));
            }
            WM_TIMER if wp.0 == TIMER_NOTICE => push(Ev::NoticeOver),
            WM_TIMER if wp.0 == TIMER_SCROLL => step_scroll(hwnd),
            WM_TIMER if wp.0 == TIMER_SLIDE => step_slide(hwnd),
            WM_TIMER if wp.0 == TIMER_SLEEP => push(Ev::SleepCheck),
            WM_TIMER if wp.0 == TIMER_CLOCK => push(Ev::Tick),
            WM_TIMER if wp.0 == TIMER_KEY => push(Ev::KeyTimeout),
            WM_TIMER if wp.0 == TIMER_PEEK => push(Ev::Peek),
            WM_TIMER if wp.0 == TIMER_AHEAD => push(Ev::Ahead),
            WM_TIMER if wp.0 == TIMER_PANEL => push(Ev::PanelLate),
            WM_TIMER if wp.0 == TIMER_LEAVE => push(Ev::Leave),
            WM_COPYDATA => {
                // a second copy was started with a link: open it here
                let d = &*(lp.0 as *const COPYDATASTRUCT);
                #[cfg(debug_assertions)]
                if d.dwData == 99 {
                    return LRESULT(app::pretend(hwnd, &PCWSTR(d.lpData as _).to_string().unwrap_or_default()).map_or(-1, |e| e as isize));
                }
                if d.cbData as usize % 2 == 0 && d.cbData < 65536 && !d.lpData.is_null() {
                    let bytes = std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize);
                    let wide: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                    let what = String::from_utf16_lossy(&wide);
                    push(match d.dwData {
                        0 => Ev::OpenArg(what),
                        how => Ev::OpenWindow(what, how == AS_APP),
                    });
                }
                return LRESULT(1);
            }
            WM_CLOSE => push(Ev::Close),
            WM_ENDSESSION if wp.0 != 0 => {
                push(Ev::Between(Between::Quit)); // Windows is shutting down and doesn't wait
                drain();
            }
            WM_GETOBJECT if lp.0 as i32 == UiaRootObjectId => return app::answer(hwnd, wp, lp),
            WM_DESTROY => {
                app::refuse(hwnd);
                app::over(hwnd);
                frames::gone(hwnd);
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}

thread_local! {
    /// Where the mouse went down on the list, until it moves away from there.
    static PRESSED: std::cell::Cell<Option<POINT>> = const { std::cell::Cell::new(None) };
    /// The button went down on the list. Without that, letting it go is the rest of a click that only closed a menu.
    static HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// It went down on a slider in the list, which follows until it comes up.
    static SLIDES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The list of our own pages: `App` paints it and knows where its rows are.
extern "system" fn list_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                let drawn = read_at(top(hwnd), |a| a.paint_list(dc, ps.rcPaint)).is_some();
                let _ = EndPaint(hwnd, &ps);
                if !drawn {
                    push_to(top(hwnd), Ev::Repaint);
                }
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            // screen readers ask for these
            LB_GETITEMRECT => {
                if let Some(r) = read_at(top(hwnd), |a| a.row_rect(wp.0)) {
                    *(lp.0 as *mut RECT) = r;
                    return LRESULT(1);
                }
            }
            LB_ITEMFROMPOINT => {
                if let Some(i) = read_at(top(hwnd), |a| a.row_at(point(lp))) {
                    return LRESULT(i.map_or(1 << 16, |i| i as isize));
                }
            }
            WM_SETFOCUS | WM_KILLFOCUS => drop(InvalidateRect(Some(hwnd), None, false)),
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

/// The list under the address bar. Its rows cover it all, and Windows would make it white before each letter.
extern "system" fn drop_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    if msg == WM_ERASEBKGND { LRESULT(1) } else { unsafe { DefSubclassProc(hwnd, msg, wp, lp) } }
}

/// The box draws itself on a picture, which then goes to the screen in one go.
unsafe fn paint_edit(hwnd: HWND) -> LRESULT {
    unsafe {
        if read_at(top(hwnd), |_| ()).is_none() {
            // `App` is busy, and Windows would pick white: what stands there stays until it is free
            let _ = ValidateRect(Some(hwnd), None);
            push_to(top(hwnd), Ev::PaintEdit(hwnd));
            return LRESULT(0);
        }
        let (mut ps, mut r) = (PAINTSTRUCT::default(), RECT::default());
        let screen = BeginPaint(hwnd, &mut ps);
        let _ = GetClientRect(hwnd, &mut r);
        let dc = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, r.right, r.bottom);
        let old = SelectObject(dc, bmp.into());
        let brush = SendMessageW(top(hwnd), WM_CTLCOLOREDIT, Some(WPARAM(dc.0 as usize)), Some(LPARAM(hwnd.0 as isize)));
        FillRect(dc, &r, HBRUSH(brush.0 as _));
        DefSubclassProc(hwnd, WM_PRINTCLIENT, WPARAM(dc.0 as usize), LPARAM(PRF_CLIENT as isize));
        if GetWindowTextLengthW(hwnd) == 0 || GetFocus() != hwnd {
            read_at(top(hwnd), |a| a.draw_hint(hwnd, dc));
        }
        let _ = BitBlt(screen, 0, 0, r.right, r.bottom, Some(dc), 0, 0, SRCCOPY);
        SelectObject(dc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        let _ = EndPaint(hwnd, &ps);
    }
    LRESULT(0)
}

/// The address bar and the search box: an empty one says what it is for.
extern "system" fn edit_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        // The box wipes its line before it writes the new text, and draws at once when the keyboard comes or goes: in white, while
        // `App` is busy with a change of tabs. So it keeps still for these, and paints off screen after them.
        if matches!(msg, WM_CHAR | WM_KEYDOWN | WM_SETTEXT | EM_SETSEL | WM_SETFOCUS | WM_KILLFOCUS) && IsWindowVisible(hwnd).as_bool() {
            DefWindowProcW(hwnd, WM_SETREDRAW, WPARAM(0), LPARAM(0));
            let done = DefSubclassProc(hwnd, msg, wp, lp);
            DefWindowProcW(hwnd, WM_SETREDRAW, WPARAM(1), LPARAM(0));
            let _ = InvalidateRect(Some(hwnd), None, false);
            return done;
        }
        if msg == WM_ERASEBKGND {
            return LRESULT(1);
        }
        if msg == WM_PAINT { paint_edit(hwnd) } else { DefSubclassProc(hwnd, msg, wp, lp) }
    }
}

fn frame(hwnd: HWND) -> i32 {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}

/// Refresh the ad-blocking lists in a child process, then load the result here. `force` also when they are new enough.
pub fn update_filters(force: bool) {
    if !force && !shield::with(|s| s.stale()) {
        return;
    }
    let (main, args) = (BUS.get().0 as isize, shield::with(|s| s.update_args(force)));
    // into the data folder of this profile
    let profile: Vec<_> = std::env::args_os().skip(1).take(2).collect();
    let profile = if profile.first().is_some_and(|a| a == "--profile") { profile } else { vec![] };
    std::thread::spawn(move || {
        let ok = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(profile).arg("--update-filters").args(args).status());
        if ok.is_ok_and(|s| s.success()) {
            let _ = unsafe { PostMessageW(Some(HWND(main as _)), WM_FILTERS, WPARAM(0), LPARAM(0)) };
        }
    });
}

/// A folder "data" next to the program makes it portable, for a USB stick.
fn data_dir() -> PathBuf {
    let beside = std::env::current_exe().ok().map(|p| p.with_file_name("data")).filter(|p| p.is_dir());
    std::env::var_os("AQUALITE_DATA").map(PathBuf::from).or(beside).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into())).join("Aqualite")
    })
}

/// The browser used to be called Ferrite: take over everything it saved. False when that isn't
/// possible right now, because the old one is still running.
fn adopt_old_data(dir: &std::path::Path) -> bool {
    let old = dir.with_file_name("Ferrite");
    dir.exists() || !old.exists() || std::fs::rename(old, dir).is_ok()
}

/// Keys pressed in our own controls. Returns true when the key has been dealt with.
fn own_key(msg: &MSG) -> bool {
    let main = top(msg.hwnd);
    let push = |ev| push_to(main, ev);
    let Some((edit, list, find, drops, notice)) = read_at(main, |a| (a.edit, a.list, a.find, a.drop, a.notice)) else { return false };
    let vk = VIRTUAL_KEY(msg.wParam.0 as u16);
    let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    // a page that is pulled along has the mouse for itself, and anything that is pressed stops it
    if let Some(held) = read_at(main, App::pulling).flatten() {
        match msg.message {
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_MBUTTONDOWN | WM_MBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_XBUTTONDOWN | WM_XBUTTONDBLCLK => return true,
            WM_MBUTTONUP if held => return frames::change(main, App::free_pull).is_some(),
            WM_LBUTTONUP | WM_MBUTTONUP | WM_RBUTTONUP | WM_XBUTTONUP => return frames::change(main, App::end_pull).is_some(),
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_MOUSEWHEEL => {
                frames::change(main, App::end_pull);
                if msg.message == WM_KEYDOWN && vk == VK_ESCAPE {
                    return true;
                }
            }
            _ => {}
        }
    }
    match msg.message {
        WM_MBUTTONDOWN | WM_MBUTTONDBLCLK if msg.hwnd == main || msg.hwnd == list => {
            let mut at = point(msg.lParam);
            let _ = unsafe { ClientToScreen(msg.hwnd, &mut at) };
            frames::change(main, |a| a.start_pull(at)) == Some(true)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let (ctrl, shift, alt) = (down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU));
            let (on_edit, on_list, on_find) = (msg.hwnd == edit, msg.hwnd == list, msg.hwnd == find);
            let part = msg.hwnd == main && read_at(main, App::has_focus) == Some(true);
            let menu_key = vk == VK_APPS || vk == VK_F10 && shift;
            let action = match vk {
                VK_ESCAPE if read_at(main, App::dragging) == Some(true) => Action::DropDrag,
                VK_RETURN if on_edit && alt => Action::GoNewTab,
                VK_RETURN if on_edit && ctrl => Action::GoCom(if shift { ".org" } else { ".com" }),
                VK_DELETE if on_edit && shift && read_at(main, App::has_drop) == Some(true) => Action::DropDrop,
                VK_UP | VK_DOWN if on_list && alt => Action::MoveMark(if vk == VK_UP { -1 } else { 1 }),
                VK_UP | VK_DOWN if on_list && ctrl => Action::HeadRows(if vk == VK_UP { -1 } else { 1 }),
                VK_Z if on_list && ctrl => Action::Undo,
                _ if on_list && menu_key => Action::RowMenu,
                _ if part && menu_key => Action::PartKey(PartKey::Menu),
                _ => match commands::shortcut(vk, ctrl, shift, alt) {
                    Some(a) => a,
                    None if part => Action::PartKey(match vk {
                        VK_LEFT | VK_UP => PartKey::Left,
                        VK_RIGHT => PartKey::Right,
                        VK_DOWN => PartKey::Menu,
                        VK_HOME => PartKey::First,
                        VK_END => PartKey::Last,
                        VK_RETURN | VK_SPACE => PartKey::Press,
                        VK_DELETE => PartKey::Delete,
                        VK_ESCAPE => PartKey::Leave,
                        VK_TAB => return next(main, shift),
                        _ => return false,
                    }),
                    None => match vk {
                        VK_RETURN if on_edit => Action::Go,
                        VK_ESCAPE if on_edit => Action::CancelEdit,
                        VK_DOWN if on_edit => Action::NextDrop,
                        VK_UP if on_edit => Action::PrevDrop,
                        VK_TAB if on_edit => Action::FocusPage,
                        // a key that is held down does it once
                        VK_RETURN | VK_SPACE if on_list && msg.lParam.0 >> 30 & 1 != 0 => return true,
                        VK_RETURN if on_list => Action::OpenRow,
                        VK_DELETE if on_list => Action::DeleteRow,
                        VK_UP if on_list => Action::MoveRow(-1),
                        VK_DOWN if on_list => Action::MoveRow(1),
                        VK_LEFT if on_list => Action::SideRow(-1),
                        VK_RIGHT if on_list => Action::SideRow(1),
                        VK_HOME if on_list => Action::MoveRow(-i32::MAX),
                        VK_END if on_list => Action::MoveRow(i32::MAX),
                        VK_PRIOR if on_list => Action::PageRows(-1),
                        VK_NEXT if on_list => Action::PageRows(1),
                        VK_SPACE if on_list => Action::ToggleRow,
                        VK_RETURN if on_find && read_at(main, App::writes_note) == Some(true) => Action::AddNote,
                        VK_RETURN if on_find && read_at(main, App::found_setting) == Some(true) => Action::FocusList,
                        VK_RETURN if on_find => Action::OpenRow,
                        VK_TAB if on_find && shift && read_at(main, App::has_sections) == Some(true) => return next(main, true),
                        VK_DOWN | VK_TAB if on_find => Action::FocusList,
                        VK_ESCAPE if on_find => Action::ClearFind,
                        VK_TAB if on_list => return next(main, shift),
                        VK_RETURN if msg.hwnd == notice => Action::NoticeButton,
                        VK_ESCAPE if msg.hwnd == notice => Action::FocusPage,
                        VK_TAB if msg.hwnd == notice => return next(main, shift),
                        _ => return false,
                    },
                },
            };
            push(Ev::Do(action));
            true
        }
        // these would only make the single-line edit beep
        WM_CHAR => (msg.hwnd == edit || msg.hwnd == find) && matches!(msg.wParam.0, 9 | 10 | 13 | 27),
        WM_SYSCHAR => msg.hwnd == edit && msg.wParam.0 == 13,
        WM_LBUTTONDOWN if msg.hwnd == edit && unsafe { GetFocus() } != edit => {
            push(Ev::Do(Action::OpenAddress));
            true
        }
        // the edit still gets this one, for placing the caret and selecting by dragging
        WM_LBUTTONDOWN if msg.hwnd == edit => {
            push(Ev::Recents);
            false
        }
        WM_MOUSEMOVE if msg.hwnd == drops => {
            push(Ev::DropHover(point(msg.lParam)));
            false
        }
        // kept from the list box, so the address bar doesn't lose the focus and close it
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if msg.hwnd == drops => {
            push(Ev::DropClick(point(msg.lParam)));
            true
        }
        WM_RBUTTONUP if msg.hwnd == drops => {
            push(Ev::DropRight(point(msg.lParam)));
            true
        }
        WM_MOUSEMOVE if msg.hwnd == list => {
            let p = point(msg.lParam);
            if SLIDES.get() {
                if msg.wParam.0 & 1 != 0 {
                    push(Ev::RowSlide(p.x));
                    return true;
                }
                SLIDES.set(false);
                push(Ev::RowSlid); // let go where this window didn't hear it
            }
            if let Some(from) = PRESSED.get().filter(|f| msg.wParam.0 & 1 != 0 && (p.x - f.x).abs().max((p.y - f.y).abs()) > 8) {
                PRESSED.set(None);
                push(Ev::RowDrag(from));
            }
            push(Ev::RowHover(p));
            false
        }
        // the list box would look for the row in the wrong place, so it never sees the buttons
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if msg.hwnd == list => {
            let _ = unsafe { SetFocus(Some(list)) };
            if read_at(main, |a| a.slides_at(point(msg.lParam))) == Some(true) {
                SLIDES.set(true);
                unsafe { SetCapture(list) };
                push(Ev::RowSlide(point(msg.lParam).x));
                return true;
            }
            let at = point(msg.lParam);
            PRESSED.set(Some(at));
            HELD.set(true);
            push(Ev::RowPress(at));
            true
        }
        WM_LBUTTONUP if msg.hwnd == list && SLIDES.take() => {
            let _ = unsafe { ReleaseCapture() };
            push(Ev::RowSlid);
            true
        }
        WM_LBUTTONUP | WM_MBUTTONUP if msg.hwnd == list => {
            if msg.message == WM_MBUTTONUP || HELD.take() {
                push(Ev::RowClick(point(msg.lParam), if msg.message == WM_MBUTTONUP { How::End } else if down(VK_CONTROL) { How::Back } else { How::Here }));
            }
            true
        }
        WM_RBUTTONUP if msg.hwnd == list => {
            push(Ev::RowRight(point(msg.lParam)));
            true
        }
        // anywhere on one of our own pages, margins too; with Ctrl or Shift it means something else
        WM_MOUSEWHEEL if msg.wParam.0 & 0xffff == 0 => {
            let at = point(msg.lParam);
            let ours = read_at(main, |a| a.on_own_page(at)) == Some(true);
            if ours {
                push(Ev::Wheel((msg.wParam.0 >> 16) as i16 as i32, at));
            }
            ours
        }
        _ => false,
    }
}

fn next(main: HWND, back: bool) -> bool {
    push_to(main, Ev::Do(if back { Action::PrevPart } else { Action::NextPart }));
    true
}

/// An extra window, instead of a tab in the one that is there.
const AS_WINDOW: usize = 1;
/// Only the page, in a window of its own.
const AS_APP: usize = 2;

/// How Aqualite was started.
#[derive(Default, Debug, PartialEq)]
struct Start {
    private: bool,
    /// 0, or one of the two below.
    how: usize,
    /// An address, a file or words to search for.
    what: String,
}

/// The address comes from other programs, so only the first word can be one of ours.
fn start(args: &[String]) -> Start {
    let rest = |i: usize| args.get(i).cloned().unwrap_or_default();
    match args.first().map(String::as_str) {
        Some("--private") => Start { private: true, what: rest(1), ..Default::default() },
        Some("--window") => Start { how: AS_WINDOW, what: rest(1), ..Default::default() },
        Some("--app") => Start { how: AS_APP, what: rest(1), ..Default::default() },
        Some("--new-tab" | "--normal") | None => Start::default(),
        Some(_) => Start { what: rest(0), ..Default::default() },
    }
}

/// A window that isn't shown yet, with an `App` that has no tabs yet.
pub fn make_window(bare: bool) -> Result<HWND> {
    let Some((class, dir, private)) = SETUP.with_borrow(|s| s.as_ref().map(|s| (s.class.clone(), s.dir.clone(), s.private))) else { return Err(E_FAIL.into()) };
    unsafe {
        let inst = HINSTANCE(GetModuleHandleW(None)?.0);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0), &class, w!("Aqualite"), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT, CW_USEDEFAULT, 1280, 860, None, None, Some(inst), None,
        )?;
        let child = |class, style| {
            CreateWindowExW(WINDOW_EX_STYLE(0), class, None, WS_CHILD | WS_CLIPSIBLINGS | WINDOW_STYLE(style as u32), 0, 0, 0, 0, Some(hwnd), None, Some(inst), None)
        };
        let parts = || -> Result<Windows> {
            let edit = child(w!("EDIT"), ES_AUTOHSCROLL)?;
            let _ = SHAutoComplete(edit, SHACF_AUTOSUGGEST_FORCE_OFF | SHACF_AUTOAPPEND_FORCE_OFF); // enables Ctrl+Backspace
            let _ = SetWindowSubclass(edit, Some(edit_proc), 0, 0);
            let find = child(w!("EDIT"), ES_AUTOHSCROLL)?;
            let _ = SHAutoComplete(find, SHACF_AUTOSUGGEST_FORCE_OFF | SHACF_AUTOAPPEND_FORCE_OFF);
            let _ = SetWindowSubclass(find, Some(edit_proc), 0, 0);
            let list = child(w!("LISTBOX"), LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT)?;
            let _ = SetWindowSubclass(list, Some(list_proc), 0, 0);
            let scroll_bar = child(w!("SCROLLBAR"), SBS_VERT)?;
            let drop = child(w!("LISTBOX"), LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT)?;
            let _ = SetWindowTextW(drop, w!("Suggestions"));
            let _ = SetWindowSubclass(drop, Some(drop_proc), 0, 0);
            let notice = child(w!("BUTTON"), BS_OWNERDRAW)?;
            let panel_box = child(w!("STATIC"), WS_CLIPCHILDREN.0 as i32)?;
            let tip = CreateWindowExW(
                WS_EX_TOPMOST, TOOLTIPS_CLASSW, None, WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX),
                0, 0, 0, 0, Some(hwnd), None, Some(inst), None,
            )?;
            Ok(Windows { hwnd, edit, find, list, scroll_bar, drop, notice, panel_box, tip })
        };
        match parts() {
            Ok(w) => {
                frames::add(hwnd, App::new(w, dir, private, bare));
                app::accept(hwnd);
            }
            Err(e) => {
                let _ = DestroyWindow(hwnd);
                return Err(e);
            }
        }
        SetTimer(Some(hwnd), TIMER_SLEEP, 5_000, None);
        Ok(hwnd)
    }
}

fn class_name(dir: &std::path::Path, private: bool) -> HSTRING {
    HSTRING::from(format!("Aqualite {}{}", if private { "private " } else { "" }, dir.display()).chars().take(200).collect::<String>())
}

fn main() -> Result<()> {
    let mut dir = data_dir();
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if !adopt_old_data(&dir) {
        let text = w!("Ferrite is now called Aqualite. Please close Ferrite first, so Aqualite can take over your bookmarks and history, then start it again.");
        unsafe { MessageBoxW(None, text, w!("Aqualite"), MB_OK | MB_ICONINFORMATION) };
        return Ok(());
    }
    // a profile is a data folder of its own inside the first one
    if args.first().is_some_and(|a| a == "--profile") {
        args.remove(0);
        if let Some(name) = args.first().and_then(|n| app::profile_name(n)) {
            dir = dir.join("profiles").join(name);
        }
        args.drain(..args.len().min(1));
    }
    let _ = std::fs::create_dir_all(&dir);
    if args.first().is_some_and(|a| a == "--update-filters") {
        let again = args.iter().any(|a| a == "again");
        std::process::exit(shield::update(&dir, &shield::Options::from_args(args.into_iter()), again).is_none() as i32);
    }
    let Start { mut private, how, what } = start(&args);
    // "Always start private", unless a normal window is asked for by name or runs already
    if how == 0 && args.first().is_none_or(|a| a != "--normal") && store::always_private(&dir) && unsafe { FindWindowW(&class_name(&dir, false), None) }.is_err() {
        private = true;
    }
    unsafe {
        // one program per data folder: hand the link to the copy that is already running
        let class = class_name(&dir, private);
        if let Some(other) = FindWindowW(&class, None).ok() {
            let text: Vec<u16> = what.encode_utf16().collect();
            let d = COPYDATASTRUCT { dwData: how, cbData: (text.len() * 2) as u32, lpData: text.as_ptr() as _ };
            let _ = SetForegroundWindow(other);
            SendMessageW(other, WM_COPYDATA, None, Some(LPARAM(&d as *const _ as isize)));
            return Ok(());
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        windows::Win32::System::Ole::OleInitialize(None)?; // dragging files needs more than plain COM
        let mut token = 0;
        GdiplusStartup(&mut token, &GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() }, std::ptr::null_mut());
        // undocumented but stable since Windows 10 1903: lets menus follow dark mode
        if let Ok(ux) = LoadLibraryW(w!("uxtheme.dll")) {
            if let Some(f) = GetProcAddress(ux, PCSTR(135 as _)) {
                std::mem::transmute::<_, extern "system" fn(i32) -> i32>(f)(1);
            }
        }
        let inst = HINSTANCE(GetModuleHandleW(None)?.0);
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            hIcon: LoadIconW(Some(inst), PCWSTR(1 as _)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let bus = w!("Aqualite bus");
        RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(bus_proc), hInstance: inst, lpszClassName: bus, ..Default::default() });
        BUS.set(CreateWindowExW(WINDOW_EX_STYLE(0), bus, None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(inst), None)?);
        shield::with(|s| s.init(&dir, shield::Options { private, ..Default::default() }));
        dark::with(|p| p.init(&dir, private));
        sites::with(|s| s.init(&dir, private));
        let app = Some(&what).filter(|u| how == AS_APP && (u.starts_with("https://") || u.starts_with("http://"))).cloned();
        SETUP.set(Some(Setup { class: class.clone(), dir, private }));
        SetTimer(Some(BUS.get()), TIMER_FILTERS, 1_500, None);
        SetTimer(Some(BUS.get()), TIMER_UPDATE, 30_000, None);
        SetTimer(Some(BUS.get()), TIMER_EXTENSIONS, 30_000, None);
        update::tidy();
        let Some(hwnd) = app::open(HWND::default(), app.map_or_else(|| New::Start(what), New::App)) else { return Err(E_FAIL.into()) };
        drain();
        // now, not when Windows finds the time: the jump list takes 50 ms, and the window would stand there empty
        let _ = RedrawWindow(Some(hwnd), None, None, RDW_UPDATENOW | RDW_ALLCHILDREN);
        if !private {
            let _ = system::jump_list();
            system::restart_with_windows();
            push_to(hwnd, Ev::Started);
        }
        app::animate(hwnd, true); // only now, when the window has been on the screen for a moment

        let mut msg = MSG::default();
        loop {
            // one step of what moves for each picture on the screen, but keys and mouse always go first
            if let Some((h, slides)) = frames::find(|h, a| (a.sliding() || a.scrolling()).then(|| (h, a.sliding()))) && !PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE).as_bool() {
                if slides { step_slide(h) } else { step_scroll(h) }
                if DwmFlush().is_err() {
                    std::thread::sleep(std::time::Duration::from_millis(8));
                }
                continue;
            }
            if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                break;
            }
            if own_key(&msg) {
                continue;
            }
            let main = top(msg.hwnd);
            let push = |ev| push_to(main, ev);
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            match msg.message {
                // typing jumps to a row that starts with that letter, and a heading can be one
                WM_CHAR if read_at(main, |a| msg.hwnd == a.list && a.has_row()) == Some(true) => push(Ev::Do(Action::MoveRow(0))),
                WM_CHAR if msg.wParam.0 >= 32 && msg.wParam.0 != 127 => {
                    if read_at(main, |a| (msg.hwnd == a.edit).then(|| a.autocomplete())).flatten().is_some() {
                        push(Ev::Suggest);
                    }
                }
                // Backspace, Ctrl+V, Ctrl+X and Delete change the text too
                WM_CHAR | WM_KEYDOWN if (msg.message == WM_CHAR || msg.wParam.0 == VK_DELETE.0 as usize) && read_at(main, |a| msg.hwnd == a.edit) == Some(true) => push(Ev::Suggest),
                _ => {}
            }
        }
        web::engine_is(None); // it waits forever when Windows lets go of it, after the other threads have ended
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starting() {
        let go = |a: &[&str]| start(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(go(&["https://a.com", "--private"]), Start { what: "https://a.com".into(), ..Default::default() });
        assert_eq!(go(&["--private", "https://a.com"]), Start { private: true, what: "https://a.com".into(), ..Default::default() });
        assert_eq!(go(&["--app", "https://a.com"]), Start { how: AS_APP, what: "https://a.com".into(), ..Default::default() });
        assert_eq!((go(&[]), go(&["--new-tab"])), (Start::default(), Start::default()));
    }
}
