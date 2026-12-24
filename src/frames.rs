//! The windows of this program. Each has its own `App`; they share the page engine and one queue of events.
use crate::{WM_EVENT, app::{App, Ev, News, between}, web};
use std::{cell::{Cell, RefCell}, collections::VecDeque, rc::Rc};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

const NONE: HWND = HWND(std::ptr::null_mut());

thread_local! {
    /// The one used last comes first.
    static ALL: RefCell<Vec<(HWND, Rc<RefCell<App>>)>> = const { RefCell::new(vec![]) };
    static QUEUE: RefCell<VecDeque<(HWND, Ev)>> = const { RefCell::new(VecDeque::new()) };
    /// The window whose event is being handled.
    static NOW: Cell<HWND> = const { Cell::new(NONE) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    /// Never shown, and there for as long as the program runs. What belongs to no window in particular is posted to it.
    pub static BUS: Cell<HWND> = const { Cell::new(NONE) };
}

/// Everything that changes the browser goes through this queue. WebView2 and Win32 both call back
/// into us in the middle of calls we make, so handlers never touch an `App` directly.
///
/// This one is for the window that is busy now, or the one used last.
pub fn push(ev: Ev) {
    push_to(here(), ev);
}

pub fn push_to(hwnd: HWND, ev: Ev) {
    QUEUE.with_borrow_mut(|q| q.push_back((hwnd, ev)));
    let _ = unsafe { PostMessageW(Some(BUS.get()), WM_EVENT, WPARAM(0), LPARAM(0)) };
}

/// The same for all other windows.
pub fn push_others(make: impl Fn() -> Ev) {
    let me = here();
    all().into_iter().filter(|h| *h != me).for_each(|h| push_to(h, make()));
}

/// A file with something of the user's was written: the other windows have a copy of what was in it.
pub fn changed(name: &str) {
    push_others(|| Ev::Changed(name.into()));
}

/// The window an event without a target is for.
pub fn here() -> HWND {
    let now = NOW.get();
    if now != NONE { now } else { all().first().copied().unwrap_or(NONE) }
}

/// Our own window that `h` is in.
pub fn top(h: HWND) -> HWND {
    unsafe { GetAncestor(h, GA_ROOTOWNER) }
}

pub fn all() -> Vec<HWND> {
    ALL.with_borrow(|l| l.iter().map(|f| f.0).collect())
}

pub fn add(hwnd: HWND, app: App) {
    ALL.with_borrow_mut(|l| l.push((hwnd, Rc::new(RefCell::new(app)))));
}

/// The window is being destroyed.
pub fn gone(hwnd: HWND) {
    // dropped outside the borrow: that ends pages, which can call back
    let old: Vec<_> = ALL.with_borrow_mut(|l| l.extract_if(.., |f| f.0 == hwnd).collect());
    drop(old);
    if all().is_empty() {
        unsafe { PostQuitMessage(0) };
    }
}

/// The user turned to this window.
pub fn used(hwnd: HWND) {
    ALL.with_borrow_mut(|l| l.sort_by_key(|f| f.0 != hwnd));
}

fn app_of(hwnd: HWND) -> Option<Rc<RefCell<App>>> {
    ALL.with_borrow(|l| l.iter().find(|f| f.0 == hwnd).map(|f| f.1.clone()))
}

/// Look at a window's `App`. `None` while it is busy.
pub fn read_at<R>(hwnd: HWND, f: impl FnOnce(&App) -> R) -> Option<R> {
    let app = app_of(hwnd)?;
    let app = app.try_borrow().ok()?;
    Some(f(&app))
}

/// Change a window's `App` outside the queue. Not from inside another one's event.
pub fn change<R>(hwnd: HWND, f: impl FnOnce(&mut App) -> R) -> Option<R> {
    let app = app_of(hwnd)?;
    let mut app = app.try_borrow_mut().ok()?;
    let before = NOW.replace(hwnd);
    let out = f(&mut app);
    NOW.set(before);
    Some(out)
}

/// The first window that has an answer, leaving out the busy one.
pub fn find<R>(mut f: impl FnMut(HWND, &App) -> Option<R>) -> Option<R> {
    all().into_iter().find_map(|h| read_at(h, |a| f(h, a)).flatten())
}

/// The window a tab is in, or a panel.
pub fn owner(id: u32) -> Option<HWND> {
    find(|h, a| a.holds(id).then_some(h))
}

pub fn drain() {
    if BUSY.replace(true) {
        return; // further up the stack, where the loop will pick the event up
    }
    while let Some((to, ev)) = QUEUE.with_borrow_mut(VecDeque::pop_front) {
        give(to, ev);
    }
    BUSY.set(false);
}

fn give(to: HWND, ev: Ev) {
    let every = |make: &dyn Fn() -> Ev| all().into_iter().for_each(|h| run(h, make()));
    match ev {
        Ev::Between(b) => between(to, b),
        // a tab can have moved to another window in the meantime. When it is gone, someone still has to clean up
        Ev::For(id, ev) => run(owner(id).or_else(|| all().first().copied()).unwrap_or(to), *ev),
        Ev::Env(res) => {
            web::engine_is(res.as_ref().ok().cloned());
            every(&|| Ev::Env(res.clone()));
        }
        // every page reports this; the first report resets them all
        Ev::EngineDied(id) => {
            if find(|_, a| a.has_page(id).then_some(())).is_some() {
                web::engine_is(None);
                every(&|| Ev::EngineReset);
            }
        }
        Ev::NewEngine if web::NEWER.replace(true) => {} // said before
        // here, because the window that asked may be closed by now
        Ev::News(News::EngineGone(gone)) => {
            web::engine_is(None);
            web::NEWER.set(!gone);
            every(&|| Ev::EngineReset);
            if !gone {
                push_to(to, Ev::Say("The old engine is still running. Close Aqualite and open it again.".into()));
            }
        }
        Ev::Channels(found) => every(&|| Ev::Channels(found.clone())),
        ev => match ev.tab() {
            Some(id) => run(owner(id).or_else(|| all().first().copied()).unwrap_or(to), ev),
            None => run(to, ev),
        },
    }
}

fn run(hwnd: HWND, ev: Ev) {
    // nobody is left to hear it when the window is gone
    change(hwnd, |a| a.handle(ev));
}
