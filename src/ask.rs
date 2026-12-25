//! Questions and messages. Each runs its own message loop, so they wait in a queue until nothing else is going on.
use crate::{WM_ASK, app::{Card, Colour, Ev, read_colour, show_card}, frames::{BUS, all, here, push_to}};
use std::{cell::RefCell, collections::VecDeque, path::{Path, PathBuf}};
use windows::{
    Win32::{
        Foundation::*,
        System::Com::*,
        UI::{Shell::{Common::COMDLG_FILTERSPEC, *}, WindowsAndMessaging::*},
    },
    core::*,
};

type Then<T> = Box<dyn FnOnce(T) -> Ev>;

pub enum Ask {
    /// What happened, and what to do about it.
    Tell(String, String),
    Confirm { main: String, more: String, yes: &'static str, no: &'static str, then: Ev, other: Option<Ev> },
    /// `fits` says whether what is typed can be used, and if not, `rule` explains it.
    Text { label: String, text: String, fits: fn(&str) -> bool, rule: &'static str, then: Then<String> },
    /// A colour of the theme, and the one chosen now, if any.
    Colour(Colour, String),
    Folder { title: String, then: Then<PathBuf> },
    /// The kinds of files, as "*.htm;*.html".
    File { title: String, kinds: &'static str, then: Then<PathBuf> },
    Save { name: String, folder: Option<PathBuf>, then: Then<PathBuf>, other: Option<Ev> },
}

thread_local! {
    /// Each with the window it belongs to.
    static WAITING: RefCell<VecDeque<(HWND, Ask)>> = const { RefCell::new(VecDeque::new()) };
    /// The question on the screen.
    static SHOWN: RefCell<String> = const { RefCell::new(String::new()) };
}

pub fn ask(a: Ask) {
    // a page can bring up the same question over and over
    let title = |a: &Ask| if let Ask::Tell(main, _) | Ask::Confirm { main, .. } = a { main.clone() } else { String::new() };
    let new = title(&a);
    if !new.is_empty() && (SHOWN.with_borrow(|s| *s == new) || WAITING.with_borrow(|q| q.iter().any(|w| title(&w.1) == new))) {
        return;
    }
    WAITING.with_borrow_mut(|q| q.push_back((here(), a)));
    let _ = unsafe { PostMessageW(Some(BUS.get()), WM_ASK, WPARAM(0), LPARAM(0)) };
}

/// The first sentence stands out.
fn parts(text: &str) -> (&str, &str) {
    text.split_once(". ").unwrap_or((text.trim_end_matches('.'), ""))
}

/// Say that something went wrong.
pub fn tell(text: String) {
    let (main, more) = parts(&text);
    ask(Ask::Tell(main.into(), more.into()));
}

#[cfg(test)]
pub fn waiting() -> usize {
    WAITING.with_borrow(VecDeque::len)
}

/// Show the next one. Call with no `App` borrowed.
pub fn run() {
    let Some((hwnd, next)) = WAITING.with_borrow_mut(VecDeque::pop_front) else { return };
    if !all().contains(&hwnd) {
        return;
    }
    let push = |ev| push_to(hwnd, ev);
    match next {
        Ask::Tell(main, more) => drop(card(hwnd, &main, &more, &["OK"], None)),
        Ask::Confirm { main, more, yes, no, then, other } => {
            if card(hwnd, &main, &more, &[yes, no], None).0 == 0 {
                push(then);
            } else if let Some(ev) = other {
                push(ev);
            }
        }
        Ask::Text { label, text, fits, rule, then } => {
            let (main, more) = parts(&label);
            if let (0, Some(t)) = card(hwnd, main, more, &["Save", "Cancel"], Some((text, fits, rule))) {
                push(then(t.trim().into()));
            }
        }
        Ask::Colour(c, text) => {
            let mut card = Card { main: c.name(), more: "Leave the box empty for the theme's own colour", buttons: &["Save", "Cancel"], text: Some((text, |t| t.is_empty() || read_colour(t).is_some(), "Six digits or letters up to F, like #1a2b3c")), colour: Some(c) };
            match (show_card(hwnd, &mut card), card.text) {
                (0, Some((t, ..))) => push(Ev::SetText(c.key(), read_colour(&t).map_or(String::new(), |c| format!("#{c:06x}")))),
                _ => push(Ev::TryColour(None, hwnd)),
            }
        }
        Ask::Folder { title, then } => drop(pick(hwnd, &title, None, true).map(|p| push(then(p)))),
        Ask::File { title, kinds, then } => drop(pick(hwnd, &title, Some(kinds), false).map(|p| push(then(p)))),
        Ask::Save { name, folder, then, other } => match save(hwnd, &name, folder.as_deref()) {
            Ok(p) => push(then(p)),
            Err(_) => drop(other.map(push)),
        },
    }
}

/// Which button was pressed, and what was typed.
fn card(hwnd: HWND, main: &str, more: &str, buttons: &[&str], text: Option<(String, fn(&str) -> bool, &'static str)>) -> (usize, Option<String>) {
    let mut card = Card { main, more, buttons, text, colour: None };
    SHOWN.set(main.into());
    let pressed = show_card(hwnd, &mut card);
    SHOWN.take();
    (pressed, card.text.map(|t| t.0))
}

fn path_of(item: IShellItem) -> Result<PathBuf> {
    unsafe {
        let name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = name.to_string().map(PathBuf::from);
        CoTaskMemFree(Some(name.0 as _));
        Ok(path?)
    }
}

fn pick(hwnd: HWND, title: &str, kinds: Option<&str>, folder: bool) -> Result<PathBuf> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetOptions(if folder { FOS_PICKFOLDERS } else { FOS_FILEMUSTEXIST } | FOS_FORCEFILESYSTEM)?;
        d.SetTitle(&HSTRING::from(title))?;
        if let Some(k) = kinds {
            let k = HSTRING::from(k);
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(k.as_ptr()), pszSpec: PCWSTR(k.as_ptr()) }])?;
        }
        d.Show(Some(hwnd))?;
        path_of(d.GetResult()?)
    }
}

fn save(hwnd: HWND, name: &str, folder: Option<&Path>) -> Result<PathBuf> {
    unsafe {
        let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetFileName(&HSTRING::from(name))?;
        if let Some(e) = Path::new(name).extension() {
            let e = HSTRING::from(format!("*.{}", e.to_string_lossy()));
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(e.as_ptr()), pszSpec: PCWSTR(e.as_ptr()) }, COMDLG_FILTERSPEC { pszName: w!("*.*"), pszSpec: w!("*.*") }])?;
        }
        if let Some(f) = folder.and_then(|f| SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(f), None).ok()) {
            let _ = d.SetFolder(&f);
        }
        d.Show(Some(hwnd))?;
        path_of(d.GetResult()?)
    }
}
