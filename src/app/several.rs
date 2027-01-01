//! What happens between windows: new ones, tabs that go from one to another, and remembering them all for the next start.
use super::*;
use crate::frames;

/// What to put in a new window.
pub enum New {
    /// The program starts: with the tabs of last time, and what it was asked to open.
    Start(String),
    Blank,
    Open(String),
    /// Tabs that were in the window that asks.
    Tabs(Vec<u32>),
    Saved(Vec<Entry>),
    /// Only the page, without tabs and the rest.
    App(String),
    Popup(Popup),
}

/// What takes more than one window.
pub enum Between {
    /// Hide and silence all windows, for the moment somebody walks in.
    Panic,
    /// Lock the private windows, ask Windows who is there, and bring them back.
    Lock,
    Unlock,
    Unlocked,
    /// Windows' own list to send a page to somebody: name and address.
    Share(String, String),
    /// Windows' own window about this certificate.
    Certificate(Vec<u8>),
    /// A file or an address, to another program.
    Drag(String),
    /// The page in front: address and title.
    DragPage(String, String),
    /// The keyboard is on another part of the window.
    PartFocus,
    Open(New),
    /// These tabs to that window, and to which place there.
    Move(Vec<u32>, HWND, usize),
    /// The user pulled them out. Where the mouse is, and where that is on the first tab.
    Pull(Vec<u32>, POINT, POINT),
    /// The window that is being moved by its tabs is over the tabs of this one.
    Dock(HWND, POINT),
    /// It was let go over the page there: the left side of it, or the right.
    Beside(HWND, bool),
    /// The mouse still holds these, now in this window.
    Hold(Vec<u32>, POINT),
    /// A tab to the front, wherever it is.
    Show(u32),
    /// All tabs into this window.
    Gather,
    /// A workspace with this name, in the place of this window.
    NewSpace(String),
    /// To the workspace in that window, or the next one.
    Space(HWND),
    NextSpace,
    CloseSpace,
    /// The window with all its workspaces.
    CloseDesk,
    Save,
    Quit,
    /// End the page engine and start the newer one. The windows and their tabs stay.
    NewEngine,
}

/// Tabs on their way.
struct Carried {
    tabs: Vec<Tab>,
    groups: Vec<Group>,
    pair: Option<Split>,
}

/// The mouse holds tabs, or a group by its name.
pub(super) struct Drag {
    pub ids: Vec<u32>,
    /// The name was pressed, not a tab.
    group: Option<u32>,
    start: POINT,
    /// Where the mouse is now.
    at: POINT,
    /// Where the mouse is on the one that was pressed.
    grip: POINT,
    pub moved: bool,
    /// Let go now, it makes a group with this one.
    over: Option<u32>,
    /// The tabs and their groups as they were, for Esc.
    home: Vec<(u32, u32)>,
}

/// Marks the start of a window in `tabs.txt`. The name of the window is in the title, and where it was in the place.
const WINDOW: &str = "about:window";

thread_local! {
    /// What `tabs.txt` holds now.
    static SAVED: std::cell::RefCell<Vec<Entry>> = const { std::cell::RefCell::new(vec![]) };
    static QUITTING: Cell<bool> = const { Cell::new(false) };
    /// The window that is moved by its tabs, and once it went into another one, that and the tabs.
    static TOWED: Cell<Option<HWND>> = const { Cell::new(None) };
    static DOCKED: std::cell::RefCell<Option<(HWND, Vec<u32>)>> = const { std::cell::RefCell::new(None) };
    /// The window whose tabs or page edge the mouse was over already when the move began. Nothing goes in there until
    /// the mouse has been elsewhere, or a small move would put one window into the other.
    static BENEATH: Cell<Option<HWND>> = const { Cell::new(None) };
    /// Where the mouse holds that window, and the tab in it, at which scaling.
    static SPOT: Cell<(POINT, POINT, u32)> = const { Cell::new((POINT { x: 0, y: 0 }, POINT { x: 0, y: 0 }, 96)) };
}

/// Only for testing: windows stay off the screen and in the background.
pub(super) fn quiet() -> bool {
    std::env::var_os("AQUALITE_QUIET").is_some()
}

pub fn to_front(hwnd: HWND) {
    if frames::read_at(hwnd, |a| a.parked) == Some(true) {
        show_space(hwnd);
    }
    if !quiet() {
        let _ = unsafe { SetForegroundWindow(hwnd) };
    }
}

/// Only in a test build: a mouse that isn't the user's. "x y down", from the file AQUALITE_MOUSE.
#[cfg(debug_assertions)]
fn pretend() -> Option<[i32; 3]> {
    let text = std::fs::read_to_string(std::env::var_os("AQUALITE_MOUSE")?).ok()?;
    text.split_whitespace().filter_map(|v| v.parse().ok()).collect::<Vec<i32>>().try_into().ok()
}

fn mouse_down() -> bool {
    #[cfg(debug_assertions)]
    if let Some(m) = pretend() {
        return m[2] != 0;
    }
    unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 }
}

pub(super) fn mouse() -> Option<POINT> {
    #[cfg(debug_assertions)]
    if let Some([x, y, _]) = pretend() {
        return Some(POINT { x, y });
    }
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at) }.is_ok().then_some(at)
}

/// The rows of `tabs.txt`, window by window. The first is the one that was used last.
fn split_windows(rows: Vec<Entry>) -> Vec<Vec<Entry>> {
    let mut out: Vec<Vec<Entry>> = vec![];
    for e in rows {
        if e.url == WINDOW || out.is_empty() {
            out.push(vec![]);
        }
        if let Some(w) = out.last_mut() {
            w.push(e);
        }
    }
    out.reverse();
    out
}

/// "left top right bottom maximised", and for a workspace its desk and whether it is out of sight.
fn read_place(text: &str) -> Option<[i32; 5]> {
    let n: Vec<i32> = text.split_whitespace().take(5).filter_map(|v| v.parse().ok()).collect();
    n.try_into().ok()
}

fn read_desk(text: &str) -> (u64, bool) {
    let mut n = text.split_whitespace().skip(5).map(|v| v.parse().unwrap_or(0));
    (n.next().unwrap_or(0), n.next() == Some(1))
}

/// Put `new` in the place of `old`.
fn take_place(old: HWND, new: HWND) {
    let mut at = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe {
        if !quiet() && GetWindowPlacement(old, &mut at).is_ok() {
            let _ = SetWindowPlacement(new, &at); // shows it as well
        }
        let _ = ShowWindow(new, if quiet() { SW_SHOWNOACTIVATE } else { SW_SHOW });
        let _ = ShowWindow(old, SW_HIDE);
    }
    frames::push_to(new, Ev::Parked(false));
}

/// Switch to the workspace in this window.
fn show_space(to: HWND) {
    let Some((desk, true)) = frames::read_at(to, |a| (a.desk, a.parked)) else { return };
    if let Some(old) = frames::find(|h, a| (a.desk == desk && !a.parked && !a.gone).then_some(h)) {
        take_place(old, to);
        frames::push_to(old, Ev::Parked(true));
        frames::used(to);
    }
}

fn place_words(r: RECT, max: bool) -> String {
    format!("{} {} {} {} {}", r.left, r.top, r.right, r.bottom, max as i32)
}

/// The next window under the mouse, if that is one of ours.
fn beneath(hwnd: HWND, at: POINT) -> Option<HWND> {
    let mut next = unsafe { GetWindow(hwnd, GW_HWNDNEXT) };
    while let Ok(h) = next {
        let (mut r, mut cloaked) = (RECT::default(), 0u32);
        unsafe {
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
            let through = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0;
            if IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && cloaked == 0 && !through && GetWindowRect(h, &mut r).is_ok() && PtInRect(&r, at).as_bool() {
                return frames::all().contains(&h).then_some(h);
            }
            next = GetWindow(h, GW_HWNDNEXT);
        }
    }
    None
}

/// Where the tabs would go if they were let go here: the window, and which side of its page, or None for its tab strip.
fn goal(hwnd: HWND, at: POINT) -> Option<(HWND, Option<bool>)> {
    let h = beneath(hwnd, at)?;
    let side = frames::read_at(h, |a| if a.over_strip(at) { Some(None) } else { a.over_edge(at).map(Some) })??;
    Some((h, side))
}

/// The same for the window that is being moved.
fn aim(hwnd: HWND, at: POINT) -> Option<(HWND, Option<bool>)> {
    let to = goal(hwnd, at);
    if to.map(|t| t.0) != BENEATH.get() {
        BENEATH.set(None);
    }
    to.filter(|_| BENEATH.get().is_none())
}

/// The window that is held by its tabs is about to move to `to`.
pub fn towed(hwnd: HWND, to: &mut RECT) {
    let Some(at) = mouse().filter(|_| TOWED.get() == Some(hwnd) && DOCKED.with_borrow(Option::is_none)) else { return };
    // Windows holds a window that was maximised or snapped by another spot, and counts from where the mouse was a moment ago
    let (spot, _, dpi) = SPOT.get();
    let (mut r, mut c) = (RECT::default(), POINT::default());
    unsafe {
        if !IsZoomed(hwnd).as_bool() && GetWindowRect(hwnd, &mut r).is_ok() && ClientToScreen(hwnd, &mut c).as_bool() {
            let px = |v: i32| v * GetDpiForWindow(hwnd) as i32 / dpi as i32;
            let (x, y) = (at.x - (c.x - r.left) - px(spot.x) - to.left, at.y - (c.y - r.top) - px(spot.y) - to.top);
            *to = RECT { left: to.left + x, top: to.top + y, right: to.right + x, bottom: to.bottom + y };
        }
    }
    frames::push_to(hwnd, Ev::Hint(match aim(hwnd, at) {
        Some((h, None)) => return frames::push_to(h, Ev::Between(Between::Dock(hwnd, at))),
        Some((_, Some(true))) => "Let go to show it on the left side.",
        Some((_, Some(false))) => "Let go to show it on the right side.",
        None => "",
    }));
}

/// The window was let go.
pub fn landed(hwnd: HWND) {
    if TOWED.get() != Some(hwnd) {
        return;
    }
    TOWED.set(None);
    let at = mouse();
    if let Some((to, ids)) = DOCKED.take() {
        frames::push_to(hwnd, Ev::Leave);
        return frames::push_to(to, Ev::Between(Between::Hold(ids, at.unwrap_or_default())));
    }
    frames::push_to(hwnd, Ev::Hint(""));
    // Esc puts the window back while the button is still down, and then this place wasn't chosen
    if let Some((h, Some(left))) = at.filter(|_| !mouse_down()).and_then(|at| aim(hwnd, at)) {
        frames::push_to(hwnd, Ev::Between(Between::Beside(h, left)));
    }
}

/// Have Windows move the window along with the mouse, which gives it snapping and all that.
fn tow(hwnd: HWND, at: POINT) {
    unsafe {
        let _ = ReleaseCapture();
        if !mouse_down() {
            return;
        }
        TOWED.set(Some(hwnd));
        #[cfg(debug_assertions)]
        if pretend().is_some() {
            return; // the test sends what Windows would
        }
        to_front(hwnd);
        // 2: by the title bar
        let _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(SC_MOVE as usize | 2), LPARAM((at.y as isize) << 16 | at.x as isize & 0xffff));
    }
}

/// Where a window is when it is neither maximised nor minimised.
fn normal_place(hwnd: HWND) -> Option<RECT> {
    let mut at = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(hwnd, &mut at) }.ok()?;
    Some(at.rcNormalPosition)
}

/// Put a window there before it is shown, if that is on a screen.
fn put(hwnd: HWND, r: RECT) -> bool {
    if quiet() {
        return unsafe { SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE) }.is_ok();
    }
    let at = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, showCmd: SW_HIDE.0 as u32, rcNormalPosition: r, ..Default::default() };
    unsafe { r.right - r.left >= 200 && r.bottom - r.top >= 200 && !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_invalid() && SetWindowPlacement(hwnd, &at).is_ok() }
}

/// Whether Windows moves this window in pictures when it is shown, made large or put away.
pub fn animate(hwnd: HWND, on: bool) {
    use windows::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute};
    let off = windows::core::BOOL::from(!on);
    let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, &off as *const _ as _, 4) };
}

/// Open a window. `from` is the one it was asked for in, if any.
pub fn open(from: HWND, new: New) -> Option<HWND> {
    let Ok(hwnd) = crate::make_window(matches!(new, New::App(_) | New::Popup(Popup { full: false, .. }))) else {
        tell("The window could not be opened. Close other programs and try again.".into());
        return None;
    };
    let px = |v: i32| v * unsafe { GetDpiForWindow(hwnd) } as i32 / 96;
    frames::change(hwnd, |a| a.handle(Ev::Theme));
    if quiet() {
        unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, GetWindowLongPtrW(hwnd, GWL_EXSTYLE) | WS_EX_TOOLWINDOW.0 as isize) }; // not in the taskbar either
        put(hwnd, RECT { left: -5000, top: 100, right: -3720, bottom: 960 });
    }
    let mut how = SW_SHOWDEFAULT;
    // one that was there before comes back to its place, any other shows that it is new
    let place = match &new {
        New::Start(_) => frames::read_at(hwnd, |a| std::fs::read_to_string(a.dir.join("window.txt")).ok()).flatten().and_then(|t| read_place(&t)),
        New::Saved(rows) => rows.first().filter(|e| e.url == WINDOW).and_then(|e| read_place(&e.place)),
        _ => None,
    };
    if let Some([left, top, right, bottom, max]) = place {
        if put(hwnd, RECT { left, top, right, bottom }) && max != 0 {
            how = SW_SHOWMAXIMIZED;
        }
    } else if let Some(r) = normal_place(from) {
        let by = px(32);
        let mut to = RECT { left: r.left + by, top: r.top + by, right: r.right + by, bottom: r.bottom + by };
        if let New::Popup(Popup { size: Some([left, top, w, h]), .. }) = &new {
            // with room for the bar on top
            let (w, h) = (px((*w).clamp(240, 4000)) + px(16), px((*h).clamp(160, 4000)) + px(40));
            if *left >= 0 && *top >= 0 && !quiet() {
                (to.left, to.top) = (px(*left), px(*top));
            }
            (to.right, to.bottom) = (to.left + w, to.top + h);
        }
        put(hwnd, to);
    }
    // the program starts: at once in its place, not on the way there from its small one. `main` switches it back on
    if how == SW_SHOWMAXIMIZED && from.is_invalid() && matches!(new, New::Start(_)) {
        animate(hwnd, false);
    }
    let behind = matches!(new, New::Saved(_)) && !from.is_invalid();
    // a workspace stays out of sight, but only when another one of its desk is there to come back from
    let (desk, parked) = if let New::Saved(rows) = &new { rows.first().map_or((0, false), |e| read_desk(&e.place)) } else { (0, false) };
    let parked = parked && desk != 0 && frames::find(|h, a| (h != hwnd && a.desk == desk && !a.parked).then_some(())).is_some();
    frames::change(hwnd, |a| (a.desk, a.parked) = (desk, parked));
    match new {
        New::Tabs(ids) => move_tabs(from, ids, hwnd, 0),
        New::Popup(p) => drop(frames::change(hwnd, |a| {
            let id = a.add_tab(0, Kind::Web, String::new());
            if let Some(t) = a.tab(id) {
                t.jar = p.jar;
            }
            a.start_page(id, Some(p));
            a.select_id(id);
        })),
        new => drop(frames::change(hwnd, |a| match new {
            New::Start(what) => a.open_arg(&what),
            New::Open(url) | New::App(url) => a.start_with(Kind::Web, url),
            New::Saved(rows) => {
                a.add_saved(rows);
                if a.tabs.is_empty() { a.start_with(Kind::Home, String::new()) } else { a.select(a.active) }
            }
            _ => a.start_with(Kind::Home, String::new()),
        })),
    }
    unsafe {
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        if parked {
            return Some(hwnd);
        }
        let _ = ShowWindow(hwnd, if (behind || quiet()) && how != SW_SHOWMAXIMIZED { SW_SHOWNOACTIVATE } else { how });
        if behind {
            let _ = SetWindowPos(from, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
    Some(hwnd)
}

/// Pages keep running on the way. A window with nothing left in it closes.
fn move_tabs(from: HWND, ids: Vec<u32>, to: HWND, at: usize) {
    if from == to || !frames::all().contains(&to) {
        return;
    }
    if let Some(Some(carried)) = frames::change(from, |a| a.hand_over(&ids)) {
        frames::change(to, |a| a.receive(carried, at));
    }
}

fn ids_in(hwnd: HWND) -> Vec<u32> {
    frames::read_at(hwnd, |a| a.tabs.iter().map(|t| t.id).collect()).unwrap_or_default()
}

/// No `App` is busy when this runs.
pub fn between(from: HWND, b: Between) {
    match b {
        Between::Open(new) => drop(open(from, new)),
        Between::Move(ids, to, at) => {
            move_tabs(from, ids, to, at);
            to_front(to);
        }
        Between::Pull(ids, at, grip) => {
            let whole = ids_in(from).iter().all(|id| ids.contains(id));
            BENEATH.set(None);
            let hold = |h: HWND, mut spot: POINT| {
                let _ = unsafe { ScreenToClient(h, &mut spot) };
                SPOT.set((spot, grip, unsafe { GetDpiForWindow(h) }));
            };
            if whole {
                hold(from, at);
                // nothing would be left, so the window itself goes along, by the spot that was pressed
                let to = mouse().unwrap_or(at);
                let mut r = RECT::default();
                unsafe {
                    // a maximised or snapped one gets its own size back from Windows, and only if it wasn't moved before
                    let own = normal_place(from).map(|n| (n.right - n.left, n.bottom - n.top));
                    if GetWindowRect(from, &mut r).is_ok() && own == Some((r.right - r.left, r.bottom - r.top)) {
                        let _ = SetWindowPos(from, None, r.left + to.x - at.x, r.top + to.y - at.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                }
                BENEATH.set(goal(from, to).map(|t| t.0));
                return tow(from, to);
            }
            let Some(hwnd) = open(from, New::Tabs(ids)) else { return };
            let at = mouse().unwrap_or(at); // it went on while the window opened
            // under the mouse, by the same spot of the tab
            let first = frames::read_at(hwnd, |a| a.parts().into_iter().find(|p| matches!(p.0, Part::Tab(_) | Part::Group(_))).map(|p| p.1)).flatten().unwrap_or_default();
            let (mut r, mut c) = (RECT::default(), POINT::default());
            unsafe {
                let _ = GetWindowRect(hwnd, &mut r);
                let _ = ClientToScreen(hwnd, &mut c);
                let (x, y) = (at.x - (c.x - r.left) - first.left - grip.x.clamp(0, first.right - first.left), at.y - (c.y - r.top) - first.top - grip.y);
                let _ = SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            hold(hwnd, at);
            tow(hwnd, at);
        }
        Between::Dock(moved, at) => {
            let Some(place) = frames::read_at(from, |a| a.slot_at(a.here(at))).filter(|_| TOWED.get() == Some(moved) && DOCKED.with_borrow(Option::is_none)) else { return };
            let ids = ids_in(moved);
            DOCKED.set(Some((from, ids.clone())));
            unsafe {
                SendMessageW(moved, WM_CANCELMODE, None, None);
                let _ = ShowWindow(moved, SW_HIDE);
            }
            move_tabs(moved, ids, from, place);
            to_front(from);
        }
        Between::Beside(to, left) => {
            let (ids, front) = (ids_in(from), frames::read_at(from, |a| a.front().map_or(0, |t| t.id)).unwrap_or(0));
            let Some((there, end)) = frames::read_at(to, |a| (a.front().map_or(0, |t| t.id), a.active + 1)) else { return };
            move_tabs(from, ids, to, end);
            frames::change(to, |a| if left { a.pair_up(front, there) } else { a.pair_up(there, front) });
            to_front(to);
        }
        Between::Hold(ids, at) if mouse_down() => {
            unsafe { SetCapture(from) };
            frames::change(from, |a| a.hold(ids, at));
        }
        Between::Hold(..) => {}
        Between::Show(id) => {
            if let Some(h) = frames::owner(id) {
                frames::change(h, |a| {
                    a.select_id(id);
                    a.come_forward();
                });
                to_front(h);
            }
        }
        Between::Gather => {
            let Some(front) = frames::read_at(from, |a| a.front().map_or(0, |t| t.id)) else { return };
            for h in frames::all() {
                if h != from && frames::read_at(h, |a| a.bare) == Some(false) {
                    move_tabs(h, ids_in(h), from, usize::MAX);
                }
            }
            frames::change(from, |a| a.select_id(front));
        }
        Between::NewSpace(name) => {
            let desk = frames::change(from, |a| {
                if a.desk == 0 {
                    a.desk = now();
                }
                if a.name.is_empty() {
                    a.name = "First".into();
                }
                a.desk
            });
            let Some(to) = open(HWND::default(), New::Blank) else { return };
            frames::change(to, |a| (a.desk, a.name) = (desk.unwrap_or(0), name));
            take_place(from, to);
            frames::push_to(from, Ev::Parked(true));
            to_front(to);
        }
        Between::Space(to) => {
            show_space(to);
            to_front(to);
        }
        Between::NextSpace => {
            let mates = frames::read_at(from, App::mates).unwrap_or_default();
            let at = mates.iter().position(|m| m.0 == from).unwrap_or(0);
            match mates.get((at + 1) % mates.len().max(1)).filter(|m| m.0 != from) {
                Some(m) => {
                    show_space(m.0);
                    to_front(m.0);
                }
                None => frames::push_to(from, Ev::Do(Action::NewSpace)),
            }
        }
        Between::CloseSpace => drop(frames::change(from, App::shut_down)),
        Between::CloseDesk => {
            let mut all: Vec<HWND> = frames::read_at(from, App::mates).unwrap_or_default().into_iter().map(|m| m.0).collect();
            if frames::find(|h, a| (!a.bare && !all.contains(&h)).then_some(())).is_none() {
                return between(from, Between::Quit); // they come back at the next start
            }
            all.sort_by_key(|h| *h == from); // the one in sight last, so that no other one shows up
            for h in all {
                frames::change(h, App::shut_down);
            }
        }
        Between::Save => save_all(),
        Between::Panic => privacy::hide_all(),
        Between::Lock => privacy::lock(from),
        Between::Unlock => privacy::unlock(from),
        Between::Unlocked => privacy::show_all(),
        Between::Share(title, url) => if system::share(from, &title, &url).is_err() {
            frames::push_to(from, Ev::Say("Windows could not share this.".into()));
        },
        Between::Certificate(der) => {
            if !system::show_certificate(from, &der) {
                frames::push_to(from, Ev::Say("This page has no certificate.".into()));
            }
        }
        Between::Drag(what) => system::drag(from, &what),
        Between::DragPage(url, title) => super::drop::drag_link(from, &url, &title),
        Between::PartFocus => access::moved(from),
        Between::Quit => {
            save_all();
            QUITTING.set(true);
            for h in frames::all() {
                frames::change(h, App::shut_down);
            }
        }
        Between::NewEngine => {
            save_all();
            let old = frames::all().into_iter().find_map(|h| frames::read_at(h, App::engine_process).flatten());
            web::engine_leaves();
            for h in frames::all() {
                frames::change(h, App::end_pages);
            }
            crate::in_background(from, move || Some(News::EngineGone(old.is_none_or(|p| system::wait_for_end(p, 10_000)))));
        }
    }
}

/// Remember the tabs of all windows for next time.
fn save_all() {
    // the one used last at the end
    let list: Vec<HWND> = frames::all().into_iter().rev().filter(|h| frames::read_at(*h, |a| !a.bare && !a.gone && !a.leaving) == Some(true)).collect();
    let mark = list.len() > 1 || list.iter().any(|h| frames::read_at(*h, |a| !a.name.is_empty()) == Some(true));
    let rows: Vec<Entry> = list.iter().filter_map(|h| frames::read_at(*h, |a| a.session(mark))).flatten().collect();
    if let Some(h) = list.first() {
        frames::change(*h, |a| {
            if a.store.unread("tabs.txt") {
                a.last_tabs = a.store.load_tabs(); // they couldn't be brought back at the start: the empty tab offers them
            }
            a.keep_session(rows);
        });
    }
}

impl App {
    pub fn holds(&self, id: u32) -> bool {
        self.panel_id == id || self.engine.id == id || self.scout.as_ref().is_some_and(|s| s.id == id) || self.tabs.iter().any(|t| t.id == id)
    }

    pub fn has_page(&self, id: u32) -> bool {
        self.scout.as_ref().is_some_and(|s| s.id == id && s.page().is_some()) || self.tabs.iter().any(|t| t.id == id && t.page().is_some())
    }

    pub(super) fn between(&self, b: Between) {
        frames::push_to(self.hwnd, Ev::Between(b));
    }

    /// The other windows with tabs, the one used last first, by the name of the tab in front.
    pub(super) fn neighbours(&self) -> Vec<(HWND, String)> {
        let mut out = vec![];
        frames::find(|h, a| -> Option<()> {
            if h != self.hwnd && !a.bare && !a.gone {
                let more = if a.tabs.len() > 1 { format!(" and {} more", a.tabs.len() - 1) } else { String::new() };
                out.push((h, if a.name.is_empty() { format!("{}{more}", menus::clip(a.front().map_or("", Tab::label))) } else { a.name.clone() }));
            }
            None
        });
        out
    }

    /// All workspaces of this window in the order they were made, itself too. None when there is only one.
    pub(super) fn mates(&self) -> Vec<(HWND, String)> {
        if self.desk == 0 {
            return vec![];
        }
        let mut out = vec![(self.panel_id, self.hwnd, self.name.clone())];
        frames::find(|h, a| -> Option<()> {
            if h != self.hwnd && a.desk == self.desk && !a.gone && !a.leaving {
                out.push((a.panel_id, h, a.name.clone()));
            }
            None
        });
        out.sort_by_key(|m| m.0);
        out.into_iter().map(|m| (m.1, m.2)).collect()
    }

    pub(super) fn has_mates(&self) -> bool {
        self.desk != 0 && frames::find(|h, a| (h != self.hwnd && a.desk == self.desk && !a.leaving).then_some(())).is_some()
    }

    /// Before this window goes: another workspace comes in its place.
    pub(super) fn show_mate(&self) {
        if let Some((h, _)) = self.mates().into_iter().find(|m| m.0 != self.hwnd).filter(|_| !self.parked && !QUITTING.get()) {
            take_place(self.hwnd, h);
        }
    }

    /// For what a window without tabs has no place for: the one with tabs that was used last, or else a new one.
    pub(super) fn send_to_normal(&self, ev: Ev, or: New) {
        match self.neighbours().first() {
            Some((h, _)) => {
                frames::push_to(*h, ev);
                to_front(*h);
            }
            None => self.between(Between::Open(or)),
        }
    }

    pub(super) fn start_with(&mut self, kind: Kind, url: String) {
        let id = self.add_tab(0, kind, url);
        self.select_id(id);
    }

    /// Take tabs out of this window without ending their pages.
    fn hand_over(&mut self, ids: &[u32]) -> Option<Carried> {
        if !self.tabs.iter().any(|t| ids.contains(&t.id)) {
            return None;
        }
        self.hide_drops();
        self.close_sound();
        self.close_dark(false);
        self.close_exts(false);
        self.handle(Ev::ClosePanel);
        (self.drag, self.hover, self.focus) = (None, None, None);
        self.picked.clear();
        let front = self.front().map_or(0, |t| t.id);
        let stays = |t: &&Tab| !ids.contains(&t.id);
        let next = self.tabs[self.active..].iter().find(stays).or(self.tabs[..self.active].iter().rev().find(stays)).map(|t| t.id);
        let (mut tabs, keep): (Vec<Tab>, Vec<Tab>) = std::mem::take(&mut self.tabs).into_iter().partition(|t| ids.contains(&t.id));
        self.tabs = keep;
        self.offered.take_if(|o| ids.contains(&o.0));
        let pair = self.pair.clone().filter(|p| p.ids.iter().all(|id| ids.contains(id)));
        for id in ids {
            self.unpair(*id);
        }
        // a part of a group leaves it, a whole one goes along
        for t in tabs.iter_mut().filter(|t| self.tabs.iter().any(|o| o.group == t.group)) {
            t.group = 0;
        }
        let (groups, stay) = std::mem::take(&mut self.groups).into_iter().partition(|g| tabs.iter().any(|t| t.group == g.id));
        self.groups = stay;
        match next {
            Some(id) if ids.contains(&front) => {
                self.active = usize::MAX; // there is nothing to leave behind
                self.select_id(id);
            }
            Some(_) => {
                self.active = self.place(front).unwrap_or(0);
                self.layout();
            }
            None => {
                self.gone = true;
                // a window that Windows is still moving has to wait for the end of that
                if DOCKED.with_borrow(Option::is_none) {
                    frames::push_to(self.hwnd, Ev::Leave);
                }
            }
        }
        Some(Carried { tabs, groups, pair })
    }

    fn receive(&mut self, c: Carried, at: usize) {
        let front = c.tabs.iter().max_by_key(|t| t.last_used).map_or(0, |t| t.id);
        let mut at = at.min(self.tabs.len());
        let ids: Vec<u32> = c.tabs.iter().map(|t| t.id).collect();
        let near = |i: Option<usize>| i.and_then(|i| self.tabs.get(i)).map_or(0, |t| t.group);
        // dropped in the middle of a group: it belongs there
        let inside = Some(near(at.checked_sub(1))).filter(|g| *g != 0 && *g == near(Some(at)));
        self.groups.extend(c.groups);
        for mut t in c.tabs {
            t.group = inside.filter(|_| t.group == 0 && !t.pinned).unwrap_or(t.group);
            if let Some(p) = t.page() {
                let _ = unsafe { p.ctrl.SetParentWindow(self.hwnd) };
            }
            self.tabs.insert(at, t);
            at += 1;
        }
        self.pair = c.pair.or(self.pair.take());
        self.applied.set(0); // the pages may have older options
        self.sync_pages();
        ids.into_iter().for_each(|id| self.live_moved(id));
        self.tidy_tabs(front);
        self.active = usize::MAX;
        self.select_id(front);
    }

    // ---- dragging ----

    /// The mouse went down on a tab or on the name of a group.
    pub(super) fn grab(&mut self, part: Part, p: POINT) {
        let (ids, group) = match part {
            Part::Tab(i) => (self.marked(self.tabs[i].id), None),
            Part::Group(id) => (self.tabs.iter().filter(|t| t.group == id).map(|t| t.id).collect(), Some(id)),
            _ => return,
        };
        let r = self.rect_of(part).unwrap_or_default();
        self.drag = Some(Drag { ids, group, start: p, at: p, grip: POINT { x: p.x - r.left, y: p.y - r.top }, moved: false, over: None, home: self.tabs.iter().map(|t| (t.id, t.group)).collect() });
    }

    /// The tabs came along from another window. `at` is on the screen.
    fn hold(&mut self, ids: Vec<u32>, at: POINT) {
        let mut p = at;
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        let r = self.rect_of(Part::Tab(self.active)).unwrap_or_default();
        let (_, grip, _) = SPOT.get();
        let grip = POINT { x: grip.x.clamp(0, (r.right - r.left).max(0)), ..grip }; // tabs can be narrower here
        self.repaint();
        self.drag = Some(Drag { ids, group: None, start: p, at: p, grip, moved: true, over: None, home: vec![] });
    }

    /// The mouse moves with its button down. False when it holds no tab.
    pub(super) fn drag_to(&mut self, p: POINT) -> bool {
        let Some(d) = &mut self.drag else { return false };
        let slop = unsafe { GetSystemMetrics(SM_CXDRAG) }.max(4);
        if !d.moved && (p.x - d.start.x).abs() <= slop && (p.y - d.start.y).abs() <= slop {
            return true;
        }
        (d.moved, d.at, d.over) = (true, p, None);
        let (ids, grip, group, start) = (d.ids.clone(), d.grip, d.group, d.start);
        self.repaint(); // the tab goes along with the mouse
        // with all the tabs in hand there is nothing to put in order, so the window moves straight away
        let whole = self.restore.is_none() && self.tabs.iter().all(|t| ids.contains(&t.id));
        if whole || !self.near_strip(p) {
            self.drag = None;
            let mut at = if whole { start } else { p };
            let _ = unsafe { ClientToScreen(self.hwnd, &mut at) };
            self.between(Between::Pull(ids, at, grip));
            return true;
        }
        let Some((own, r)) = self.held() else { return true };
        let (along_x, along_y) = self.ways(own);
        // the tab stays in its row when the mouse is a little beside it
        let q = POINT { x: if along_x { p.x } else { (r.left + r.right) / 2 }, y: if along_y { p.y } else { (r.top + r.bottom) / 2 } };
        let to = match self.part_at(q) {
            Some(Part::Tab(to) | Part::CloseTab(to) | Part::Mute(to)) => to,
            Some(Part::Group(_)) => return true,
            // past the last one
            _ => {
                let parts = self.parts();
                let last = parts.iter().rev().find_map(|(part, r)| if let Part::Tab(i) = part { Some((*i, *r)) } else { None });
                let past = |r: &RECT| if along_y { q.y > r.bottom } else { q.x > r.right };
                match last.filter(|l| past(&l.1) && !parts.iter().any(|x| matches!(x.0, Part::Hidden(_)))) {
                    Some((i, _)) => i,
                    None => return true,
                }
            }
        };
        let from = if let Part::Tab(i) = own { i } else { self.place(ids[0]).unwrap_or(0) };
        if self.tabs.get(to).is_none_or(|t| ids.contains(&t.id)) {
            self.hover = Some(own);
            return true;
        }
        // a group is as big as its name and its tabs together
        let own = self.parts().iter().filter(|x| group.is_some() && matches!(x.0, Part::Tab(i) if ids.contains(&self.tabs[i].id)))
            .fold(r, |a, (_, r)| RECT { left: a.left.min(r.left), top: a.top.min(r.top), right: a.right.max(r.right), bottom: a.bottom.max(r.bottom) });
        let Some(r) = self.rect_of(Part::Tab(to)) else { return true };
        let (grouping, goal) = (self.on(Setting::DropGroup) && group.is_none() && ids.len() == 1 && !self.tabs[to].pinned, self.tabs[to].id);
        // only when it ends up under the mouse, or it would jump back and forth
        let (w, h, side, behind) = (own.right - own.left, own.bottom - own.top, self.on(Setting::Side), to > from);
        let there = match (behind, side) {
            (true, false) => p.x > r.right - w,
            (false, false) => p.x < r.left + w,
            (true, true) => p.y > r.bottom - h,
            (false, true) => p.y < r.top + h,
        };
        // the first half of the other one is for dropping on it
        let half = if side { p.y > (r.top + r.bottom) / 2 } else { p.x > (r.left + r.right) / 2 };
        let there = there && (!grouping || half == behind);
        if let Some(d) = &mut self.drag {
            d.over = (grouping && !there).then_some(goal);
        }
        if there {
            if let [_] = ids[..] { self.move_tab(from, to) } else { self.move_block(&ids, to, behind) }
        }
        // another one only lights up when letting go would make a group with it
        self.hover = if grouping && !there { Some(Part::Tab(to)) } else { self.held().map(|h| h.0) };
        true
    }

    /// The tab or the name that was pressed, and its place in the row.
    fn held(&self) -> Option<(Part, RECT)> {
        let d = self.drag.as_ref()?;
        let first = self.front().map(|t| t.id).filter(|id| d.ids.contains(id)).or(d.ids.first().copied())?;
        let own = d.group.map(Part::Group).or(self.place(first).map(Part::Tab))?;
        Some((own, self.rect_of(own)?))
    }

    /// Whether it can go sideways, and up and down. Pinned tabs at the side stand in rows.
    fn ways(&self, own: Part) -> (bool, bool) {
        let side = self.on(Setting::Side);
        (!side || matches!(own, Part::Tab(i) if self.tabs[i].pinned), side)
    }

    /// What the mouse holds is drawn last and under the mouse, not in its place in the row. Returns how many others there are.
    pub(super) fn carry(&self, parts: &mut Vec<(Part, RECT)>) -> usize {
        let (Some(d), Some((own, r))) = (self.drag.as_ref().filter(|d| d.moved), self.held()) else { return parts.len() };
        let (area, (along_x, along_y)) = (self.strip_area(), self.ways(own));
        let end = parts.iter().filter(|x| !self.on(Setting::Side) && matches!(x.0, Part::Search | Part::Min)).map(|x| x.1.left).min().unwrap_or(area.right);
        let by = |go: bool, to: i32, from: i32, low: i32, high: i32| if go { to.min(high).max(low) - from } else { 0 };
        let x = by(along_x, d.at.x - d.grip.x, r.left, area.left, end - (r.right - r.left));
        let y = by(along_y, d.at.y - d.grip.y, r.top, area.top, area.bottom - (r.bottom - r.top));
        let (held, mut rest): (Vec<_>, Vec<_>) = std::mem::take(parts).into_iter().partition(|(part, _)| match *part {
            Part::Tab(i) | Part::CloseTab(i) | Part::Mute(i) => d.ids.contains(&self.tabs[i].id),
            part => part == own,
        });
        let others = rest.len();
        rest.extend(held.into_iter().map(|(part, r)| (part, RECT { left: r.left + x, right: r.right + x, top: r.top + y, bottom: r.bottom + y })));
        *parts = rest;
        others
    }

    /// Several tabs to the place of tab `to`, behind it or before it.
    fn move_block(&mut self, ids: &[u32], to: usize, behind: bool) {
        let (front, goal) = (self.front().map_or(0, |t| t.id), self.tabs[to].id);
        let (mut block, mut rest): (Vec<Tab>, Vec<Tab>) = std::mem::take(&mut self.tabs).into_iter().partition(|t| ids.contains(&t.id));
        let own = block[0].group;
        let whole = own != 0 && block.iter().all(|t| t.group == own) && !rest.iter().any(|t| t.group == own);
        let mut at = rest.iter().position(|t| t.id == goal).map_or(rest.len(), |i| i + behind as usize);
        let near = |i: usize| (i.checked_sub(1).and_then(|i| rest.get(i)).map_or(0, |t| t.group), rest.get(i).map_or(0, |t| t.group));
        // a whole group goes past another one, not into it
        while let (a, b) = near(at) && whole && a == b && a != 0 {
            at = if behind { at + 1 } else { at - 1 };
        }
        let (a, b) = near(at);
        if !whole {
            for t in block.iter_mut().filter(|t| !t.pinned) {
                t.group = if a == b { a } else if t.group == a || t.group == b { t.group } else { 0 };
            }
        }
        rest.splice(at..at, block);
        self.tabs = rest;
        self.tidy_tabs(front);
    }

    /// The mouse button is up again.
    pub(super) fn let_go(&mut self, up: bool) {
        self.end_pull();
        if let Some(id) = self.cross.take() {
            self.repaint();
            // not when the mouse went elsewhere first
            if let Some(part @ Part::CloseTab(i)) = self.hover && up && self.tabs.get(i).is_some_and(|t| t.id == id) {
                if !self.on(Setting::Side) {
                    self.tab_width.set(self.parts().iter().find(|x| matches!(x.0, Part::Tab(i) if !self.tabs[i].pinned)).map(|x| x.1.right - x.1.left));
                }
                self.press(part);
            }
            return;
        }
        if self.drop_mark(up) {
            return;
        }
        if self.drop_state.icon.take().is_some() && self.hover == Some(Part::Site) {
            return self.act(Action::SiteMenu); // it was a click after all
        }
        let Some(d) = self.drag.take() else { return };
        self.repaint(); // into its place
        if let Some(goal) = d.over {
            return match self.tab(goal).map_or(0, |t| t.group) {
                0 => self.new_group(vec![goal, d.ids[0]], String::new()),
                g => self.tab_do(d.ids[0], TabDo::Join(g)),
            };
        }
        if d.moved {
            return;
        }
        if let Some(g) = d.group {
            self.act(Action::OnGroup(g, GroupDo::Fold));
        } else if d.ids.len() > 1 && unsafe { GetKeyState(VK_CONTROL.0 as i32) >= 0 && GetKeyState(VK_SHIFT.0 as i32) >= 0 } {
            self.picked.clear(); // a plain click on one of them
            self.repaint();
        }
    }

    /// Esc: everything goes back.
    pub(super) fn drop_drag(&mut self) {
        self.repaint(); // also when there is no place to go back to
        self.leave_mark();
        let Some(d) = self.drag.take().filter(|d| d.moved && !d.home.is_empty()) else { return };
        let front = self.front().map_or(0, |t| t.id);
        self.tabs.sort_by_key(|t| d.home.iter().position(|h| h.0 == t.id).unwrap_or(usize::MAX));
        for t in &mut self.tabs {
            let old = d.home.iter().find(|h| h.0 == t.id).map_or(0, |h| h.1);
            t.group = if self.groups.iter().any(|g| g.id == old) { old } else { 0 };
        }
        self.tidy_tabs(front);
    }

    pub fn dragging(&self) -> bool {
        self.drag.as_ref().is_some_and(|d| d.moved) || self.drop_state.held.as_ref().is_some_and(|h| h.moved)
    }

    /// A tab stays in its row until the mouse is clearly away from it: about as far as the toolbar is high.
    fn near_strip(&self, p: POINT) -> bool {
        let (r, more) = (self.strip_area(), self.px(40));
        p.x > r.left - more && p.x < r.right + more && p.y > r.top - more && p.y < r.bottom + more
    }

    pub(super) fn here(&self, screen: POINT) -> POINT {
        let mut p = screen;
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        p
    }

    fn over_strip(&self, at: POINT) -> bool {
        !self.bare && !self.gone && self.restore.is_none() && unsafe { PtInRect(&self.strip_area(), self.here(at)) }.as_bool()
    }

    /// At the left end of the page, or the right one, where a second page can go.
    fn over_edge(&self, at: POINT) -> Option<bool> {
        let (p, r) = (self.here(at), self.content());
        let edge = (r.right - r.left) / 6;
        let fits = self.front().is_some_and(|t| t.kind == Kind::Web) && self.beside().len() < split::MOST && !self.bare && !self.gone && self.client().right >= self.px(660);
        if !fits || !unsafe { PtInRect(&r, p) }.as_bool() {
            return None;
        }
        if p.x < r.left + edge { Some(true) } else if p.x > r.right - edge { Some(false) } else { None }
    }

    /// Between which tabs a point of the window is.
    pub(super) fn slot_at(&self, p: POINT) -> usize {
        let side = self.on(Setting::Side);
        let mut tabs: Vec<(usize, RECT)> = self.parts().into_iter().filter_map(|x| if let Part::Tab(i) = x.0 { Some((i, x.1)) } else { None }).collect();
        tabs.sort_by_key(|t| t.0);
        let before = |r: &RECT| if side { p.y < (r.top + r.bottom) / 2 } else { p.x < (r.left + r.right) / 2 };
        tabs.iter().find(|(i, r)| !self.tabs[*i].pinned && before(r)).map(|t| t.0).or(tabs.last().map(|t| t.0 + 1)).unwrap_or(self.tabs.len())
    }

    // ---- from one start to the next ----

    /// The rows of this window in `tabs.txt`. `mark`: with one before them for the window itself, as there are several.
    pub(super) fn session(&self, mark: bool) -> Vec<Entry> {
        let mut out = vec![];
        if mark {
            out.push(Entry { place: self.where_it_is().map_or(String::new(), |(r, max)| format!("{} {} {}", place_words(r, max), self.desk, self.parked as u8)), ..Entry::new(WINDOW, &self.name) });
        }
        out.extend(self.tabs.iter().enumerate().filter(|(_, t)| t.is_site() && !self.brief(t.jar))
            .map(|(i, t)| Entry { time: (i == self.active) as u64, place: tabs::place_text(t, &self.groups), ..Entry::new(&t.url, if t.title.is_empty() { &t.url } else { &t.title }) }));
        out
    }

    pub(super) fn keep_session(&self, rows: Vec<Entry>) {
        if SAVED.with_borrow(|s| *s != rows) && self.store.save_tabs(&rows) {
            SAVED.set(rows);
        }
    }

    /// Where the window is when it isn't maximised, and whether it is.
    fn where_it_is(&self) -> Option<(RECT, bool)> {
        let mut at = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let known = self.restore.map(|r| at = r).is_some() || unsafe { GetWindowPlacement(self.hwnd, &mut at) }.is_ok();
        known.then_some((at.rcNormalPosition, at.showCmd == SW_SHOWMAXIMIZED.0 as u32 || at.flags.contains(WPF_RESTORETOMAXIMIZED)))
    }

    /// Bring back last time's tabs, or only the pinned ones. They load when they are first looked at.
    pub(super) fn restore_tabs(&mut self) {
        let list = std::mem::take(&mut self.last_tabs);
        let list = if list.is_empty() { self.store.load_tabs() } else { list };
        if !self.on(Setting::Restore) && self.tabs.is_empty() {
            // the others are offered on the new tab
            let (now, later) = list.into_iter().partition(|e| tabs::name_from(&e.place).1 == "pin");
            self.last_tabs = later;
            return self.add_saved(now);
        }
        let mut windows = split_windows(list).into_iter();
        self.add_saved(windows.next().unwrap_or_default());
        self.restore_dock();
        windows.for_each(|w| self.between(Between::Open(New::Saved(w))));
    }

    fn add_saved(&mut self, rows: Vec<Entry>) {
        // the numbers of groups are only good for one run
        let mut known: Vec<(u32, u32)> = vec![];
        for e in rows {
            if e.url == WINDOW {
                self.name = e.title;
                self.desk = read_desk(&e.place).0;
                continue;
            }
            let jar = boxes::jar_from(&e.place).0;
            if self.brief(jar) {
                continue; // its container is gone, and nobody wants to be there as somebody else
            }
            let id = self.add_tab(self.tabs.len(), Kind::Web, e.url);
            let (name, place) = tabs::name_from(&e.place);
            let group = tabs::group_from(place).map(|g| {
                let new = known.iter().find(|k| k.0 == g.id).map(|k| k.1).unwrap_or_else(next_id);
                known.push((g.id, new));
                Group { id: new, ..g }
            });
            let i = self.place(id).unwrap_or(0);
            let t = &mut self.tabs[i];
            t.jar = jar;
            (t.title, t.name, t.pinned, t.group) = (e.title, name.into(), place == "pin", group.as_ref().map_or(0, |g| g.id));
            self.groups.extend(group.filter(|g| !self.groups.iter().any(|o| o.id == g.id)));
            if e.time > 0 {
                self.active = i;
            }
        }
        if !self.tabs.is_empty() {
            let front = self.tabs[self.active.min(self.tabs.len() - 1)].id;
            self.tidy_tabs(front);
        }
    }

    /// `all`: every window.
    pub(super) fn ask_to_leave(&mut self, all: bool) {
        let (mut tabs, mut windows) = (self.tabs.len(), 1);
        if all {
            frames::find(|_, a| -> Option<()> { (tabs, windows) = (tabs + a.tabs.len(), windows + 1); None });
        }
        let mates = self.mates().len().max(1);
        let desk = !all && mates > 1;
        if desk {
            frames::find(|_, a| -> Option<()> { if a.desk == self.desk { tabs += a.tabs.len() } None });
        }
        let last = all || self.neighbours().len() < mates;
        let ends = all || frames::all().len() == mates;
        let busy = self.downs.borrow().iter().filter(|d| d.running() && (ends || self.holds(d.tab))).count();
        let (main, more) = if busy > 0 {
            (format!("Stop {}?", many(busy, "download")), "Closing the window stops what isn't finished.")
        } else if self.on(Setting::AskClose) && !self.bare && (tabs > 1 || windows > 1) {
            let more = if self.store.private { "They won't come back." } else if !last { "Ctrl+Shift+T brings them back." } else if self.on(Setting::Restore) { "They come back at the next start." } else { "They won't come back at the next start." };
            (if windows > 1 { format!("Close {windows} windows with {}?", many(tabs, "tab")) } else { format!("Close {tabs} tabs?") }, more)
        } else {
            return if all { self.between(Between::Quit) } else if desk { self.between(Between::CloseDesk) } else { self.shut_down() };
        };
        let then = if all { Ev::Between(Between::Quit) } else if desk { Ev::Between(Between::CloseDesk) } else { Ev::Shutdown };
        ask(Ask::Confirm { main, more: more.into(), yes: if ends { "Exit" } else { "Close window" }, no: "Stay", then, other: None });
    }

    /// Start the newer engine, but ask first when that loses something.
    pub(super) fn ask_new_engine(&mut self) {
        if self.other_kind_runs() {
            return tell(format!("Close the {} windows first. They run on the same engine.", if self.store.private { "normal" } else { "private" }));
        }
        let lost = |a: &App| {
            let live = || a.tabs.iter().filter(|t| t.page().is_some());
            (live().filter(|t| t.typed != Typed::Nothing || t.unsaved).count(), live().any(|t| a.store.private || a.brief(t.jar)))
        };
        let (mut typed, mut brief) = lost(self);
        frames::find(|_, a| -> Option<()> {
            let l = lost(a);
            (typed, brief) = (typed + l.0, brief || l.1);
            None
        });
        let downs = self.downs.borrow().iter().filter(|d| d.running()).count();
        let mut more = vec![];
        if downs > 0 {
            more.push(format!("This stops {}.", many(downs, "download")));
        }
        if typed > 0 {
            more.push(format!("What you typed in {} will be lost.", many(typed, "tab")));
        }
        if brief {
            more.push("Private and temporary tabs forget their sign-ins.".into());
        }
        if more.is_empty() {
            return self.between(Between::NewEngine);
        }
        ask(Ask::Confirm { main: "Restart all pages?".into(), more: more.join(" "), yes: "Restart pages", no: "Later", then: Ev::Between(Between::NewEngine), other: None });
    }

    fn engine_process(&self) -> Option<u32> {
        let hidden = |v| if let &View::Live(ref p) = v { Some(p) } else { None };
        self.tabs.iter().find_map(Tab::page).or(self.scout.as_ref().and_then(ahead::Scout::page)).or(hidden(&self.panel)).or(hidden(&self.engine.view)).map(Page::browser).filter(|p| *p != 0)
    }

    fn end_pages(&mut self) {
        if self.page_full {
            self.full_screen(false);
        }
        self.drop_ahead();
        self.tabs.iter_mut().for_each(|t| drop(t.drop_page()));
        self.downs_died(None);
        self.close_panel();
        self.engine_close();
        self.repaint();
    }

    pub(super) fn shut_down(&mut self) {
        if std::mem::replace(&mut self.leaving, true) {
            return;
        }
        if !self.bare && !QUITTING.get() {
            if !self.neighbours().is_empty() {
                self.remember_window();
                frames::push_others(|| Ev::Between(Between::Save));
            } else if !self.tabs.is_empty() {
                self.keep_session(self.session(!self.name.is_empty()));
            }
        }
        if let Some((r, max)) = self.where_it_is().filter(|_| !self.store.private && !self.bare) {
            store::write_file(&self.dir.join("window.txt"), &place_words(r, max));
        }
        for id in self.tabs.iter().map(|t| t.id).collect::<Vec<_>>() {
            self.downs_died(Some(id));
        }
        self.jobs.clear();
        self.engine_close();
        if self.store.private && self.on(Setting::PrivateBin) && frames::all().len() == 1 {
            self.bin_downs();
        }
        if self.on(Setting::ExitClear) && !self.store.private && frames::all().len() == 1 {
            // out of sight while the engine clears up; if that doesn't work out, the next start does it
            store::write_file(&self.dir.join("clear-at-start"), "");
            let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
            unsafe { SetTimer(Some(self.hwnd), TIMER_LEAVE, 5000, None) };
            return self.with_page(|p| p.clear_data(0, web::CLEAR_KINDS[1], sites::with(|s| s.all(sites::STAY))));
        }
        self.close_panel();
        self.handle(Ev::Leave);
    }

    /// Its tabs can be opened again, all at once.
    fn remember_window(&mut self) {
        let rows = self.session(true);
        if rows.len() > 1 {
            let tag = format!("w{}-{}", now(), next_id());
            self.closed.extend(rows.into_iter().map(|e| Entry { time: now(), place: format!("{tag} {} {}", e.time, e.place), ..e }));
            self.save_closed();
        }
    }
}

/// Which window an entry of `closed.txt` was in, when that was closed as a whole.
fn window_tag(e: &Entry) -> Option<&str> {
    e.place.split(' ').next().filter(|t| t.starts_with('w'))
}

/// The container of a row in `closed.txt`.
pub(super) fn row_jar(e: &Entry) -> u8 {
    boxes::jar_from(if window_tag(e).is_some() { e.place.splitn(3, ' ').nth(2).unwrap_or("") } else { &e.place }).0
}

/// A row for the window itself, which isn't a page.
pub(super) fn is_window_row(e: &Entry) -> bool {
    e.url == WINDOW
}

/// The rows of the window that was closed last, as in `tabs.txt`, if no tab was closed after it.
pub(super) fn closed_window(closed: &mut Vec<Entry>) -> Option<Vec<Entry>> {
    let tag = closed.last().and_then(window_tag)?.to_string();
    Some(take_window(closed, &tag))
}

pub(super) fn take_window(closed: &mut Vec<Entry>, tag: &str) -> Vec<Entry> {
    closed.extract_if(.., |e| window_tag(e) == Some(tag)).map(|e| {
        let mut parts = e.place.splitn(3, ' ').skip(1);
        let time = parts.next().and_then(|t| t.parse().ok()).unwrap_or(0);
        Entry { time, place: parts.next().unwrap_or("").into(), ..e }
    }).collect()
}

/// The closed windows, the last one first: their marks, how many tabs, and what those were.
pub(super) fn closed_windows(closed: &[Entry]) -> Vec<(String, usize, String)> {
    let mut out: Vec<(String, usize, String)> = vec![];
    for e in closed.iter().rev() {
        let Some(tag) = window_tag(e) else { continue };
        if out.last().is_none_or(|w| w.0 != tag) {
            out.push((tag.into(), 0, String::new()));
        }
        if let Some(w) = out.last_mut().filter(|_| !is_window_row(e)) {
            w.1 += 1;
            w.2 = if w.2.is_empty() { e.title.clone() } else { format!("{}, {}", e.title, w.2) };
        }
    }
    out
}

/// For tabs and groups, which can go from window to window.
pub(super) fn next_id() -> u32 {
    thread_local!(static NEXT: Cell<u32> = const { Cell::new(1) });
    NEXT.replace(NEXT.get() + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(u: &str, place: &str) -> Entry {
        Entry { place: place.into(), ..Entry::new(u, "") }
    }

    #[test]
    fn containers_of_closed_rows() {
        let row = |place: &str| row_jar(&Entry { place: place.into(), ..Entry::new("https://a.b/", "") });
        assert_eq!([row("4"), row("in2|4"), row("w17 0 in3|pin"), row("w17 1 pin"), row("w17 0 ")], [0, 2, 3, 0, 0]);
    }

    #[test]
    fn windows_come_back() {
        let old = split_windows(vec![e("https://a.com", ""), e("https://b.com", "pin")]);
        assert_eq!((old.len(), old[0].len()), (1, 2));
        let new = split_windows(vec![e(WINDOW, "1 2 3 4 0"), e("https://a.com", ""), e(WINDOW, "5 6 7 8 1"), e("https://b.com", "")]);
        assert_eq!((new.len(), new[0][1].url.as_str(), read_place(&new[0][0].place)), (2, "https://b.com", Some([5, 6, 7, 8, 1])));
        assert!(split_windows(vec![]).is_empty() && read_place("1 2 x").is_none());
        assert_eq!((read_desk("1 2 3 4 0"), read_desk("1 2 3 4 0 99 1")), ((0, false), (99, true)));
        assert_eq!((tabs::name_from("name|Mine|pin"), tabs::name_from("group|1|0|3|a|b")), (("Mine", "pin"), ("", "group|1|0|3|a|b")));
    }

    #[test]
    fn a_closed_window_is_one_thing() {
        let mut closed = vec![e("https://x.com", "3"), e(WINDOW, "w1-2 0 1 2 3 4 0"), e("https://a.com", "w1-2 1 group|1|0|3|My news")];
        let rows = closed_window(&mut closed).unwrap();
        assert_eq!((closed.len(), rows.len(), rows[0].place.as_str(), rows[1].place.as_str(), rows[1].time), (1, 2, "1 2 3 4 0", "group|1|0|3|My news", 1));
        assert!(closed_window(&mut closed).is_none());
    }
}
