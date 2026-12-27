//! Dropping links, files, text and bookmarks on the window, and dragging the page out by the icon at the left of its address.
use super::*;
use crate::{frames, store::Mark};
use windows::Win32::{
    System::{Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, TYMED_HGLOBAL}, DataExchange::RegisterClipboardFormatW, Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock}, Ole::*, SystemServices::MODIFIERKEYS_FLAGS},
    UI::Shell::{CFSTR_FILECONTENTS, CFSTR_FILEDESCRIPTORW, CFSTR_INETURLA, CFSTR_INETURLW, DragQueryFileW, FD_FILESIZE, FD_UNICODE, FILEDESCRIPTORW, FILEGROUPDESCRIPTORW, HDROP, SHCreateDataObject, SHDoDragDrop},
};

/// The form that browsers give each other: the address, a new line and the title.
const NAMED: PCWSTR = w!("text/x-moz-url");
/// More words than this no search engine takes.
const WORDS: usize = 300;
/// More files than this at once are a mistake.
const MOST: usize = 20;

#[derive(Clone, PartialEq, Debug)]
pub enum Thing {
    /// An address, and its title if that is known.
    Page(String, String),
    /// To search for.
    Words(String),
}

/// Where something can be let go.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    /// Before this tab, and in this group unless that is 0.
    Tab(usize, u32),
    /// In the page of this tab.
    Into(usize),
    Address,
    /// Before this bookmark or folder, or behind the last one.
    Mark(Option<Part>),
    Folder(usize),
}

/// Something in the bookmarks bar that the mouse went down on: a click, until it moves.
pub(super) struct Held {
    part: Part,
    what: Mark,
    from: POINT,
    /// Where the mouse is now.
    at: POINT,
    pub moved: bool,
    /// How it hangs on the mouse once it moves.
    ghost: Option<Ghost>,
}

/// A picture in a window of its own, so that it can follow the mouse over pages and out of the window, and nothing has
/// to be drawn again for that.
struct Ghost {
    hwnd: HWND,
    /// From the mouse to its corner.
    by: POINT,
}

impl Drop for Ghost {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// What `App` remembers about dragging.
#[derive(Default)]
pub(super) struct State {
    /// The mark that shows where it lands, and whether that is a ring.
    pub mark: Option<(RECT, bool)>,
    /// Where the mouse went down on the site icon.
    pub icon: Option<POINT>,
    pub held: Option<Held>,
}

/// An address that other programs and pages may bring in. Never a script, and no file on another PC: Windows would
/// sign in there only to look at it.
fn allowed(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    if url.contains(char::is_control) {
        return false;
    }
    match u.strip_prefix("file:///").map(str::as_bytes) {
        Some([drive, b':', ..]) => drive.is_ascii_alphabetic(),
        Some(_) => false,
        None => ["http://", "https://"].iter().any(|p| u.strip_prefix(p).is_some_and(|r| !r.is_empty())),
    }
}

/// Text from a page or another program: a plain web address, or words to search for.
fn from_text(text: &str) -> Option<Thing> {
    let words = text.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    if !words.contains(' ') {
        // "and/" is a machine at home when it is typed, but not in a sentence
        let plain = words.contains("://") || words.trim_end_matches('/').contains(['.', ':']);
        if let Some(url) = resolve(&words, "?").filter(|u| plain && u.starts_with("http") && allowed(u)) {
            return Some(Thing::Page(url, String::new()));
        }
    }
    let words: String = words.chars().take(WORDS).collect();
    (!words.is_empty()).then_some(Thing::Words(words))
}

/// The address and title in a link of another browser.
fn from_link(text: &str) -> Option<Thing> {
    let mut lines = text.lines().map(str::trim);
    let url = lines.next().filter(|u| allowed(u))?;
    Some(Thing::Page(url.into(), lines.next().unwrap_or("").chars().take(300).collect()))
}

fn from_file(path: &str) -> Option<Thing> {
    let url = store::file_url(path);
    let p = Path::new(path);
    (allowed(&url) && p.is_file()).then(|| Thing::Page(url, p.file_name().map_or(String::new(), |n| n.to_string_lossy().into())))
}

fn format(id: u32, index: i32) -> FORMATETC {
    FORMATETC { cfFormat: id as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: index, tymed: TYMED_HGLOBAL.0 as u32 }
}

fn named(name: PCWSTR) -> u32 {
    unsafe { RegisterClipboardFormatW(name) }
}

/// What `data` holds in this format, if anything.
fn get<R>(data: &IDataObject, id: u32, read: impl FnOnce(HGLOBAL) -> R) -> Option<R> {
    unsafe {
        let mut m: STGMEDIUM = data.GetData(&format(id, -1)).ok()?;
        let out = (m.tymed == TYMED_HGLOBAL.0 as u32 && !m.u.hGlobal.is_invalid()).then(|| read(m.u.hGlobal));
        ReleaseStgMedium(&mut m);
        out
    }
}

/// Text up to its end, or as much of it as anybody needs.
fn text(data: &IDataObject, id: u32, wide: bool) -> Option<String> {
    get(data, id, |mem| unsafe {
        let (p, size) = (GlobalLock(mem) as *const u8, GlobalSize(mem).min(0x20000));
        if p.is_null() {
            return String::new();
        }
        let bytes = std::slice::from_raw_parts(p, size);
        let out = if wide {
            let all: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
            String::from_utf16_lossy(&all)
        } else {
            String::from_utf8_lossy(bytes.split(|b| *b == 0).next().unwrap_or(&[])).into()
        };
        let _ = GlobalUnlock(mem);
        out
    }).filter(|t| !t.is_empty())
}

/// What is being dragged, as far as this browser can use it.
fn things(data: &IDataObject) -> Vec<Thing> {
    // a link also comes as text. When its address isn't allowed, that text isn't something to search for either
    let link = [(NAMED, true), (CFSTR_INETURLW, true), (CFSTR_INETURLA, false)].into_iter().find_map(|(f, wide)| text(data, named(f), wide));
    if let Some(link) = link {
        return from_link(&link).into_iter().collect();
    }
    let files = get(data, CF_HDROP.0 as u32, |mem| unsafe {
        let h = HDROP(mem.0);
        (0..DragQueryFileW(h, u32::MAX, None).min(MOST as u32)).filter_map(|i| {
            let mut name = vec![0u16; DragQueryFileW(h, i, None) as usize + 1];
            let n = DragQueryFileW(h, i, Some(&mut name)) as usize;
            from_file(&String::from_utf16_lossy(&name[..n]))
        }).collect::<Vec<_>>()
    });
    files.unwrap_or_else(|| text(data, CF_UNICODETEXT.0 as u32, true).and_then(|t| from_text(&t)).into_iter().collect())
}

/// Windows tells this one what is dragged over the window. Pages have a target of their own, in the engine.
#[implement(IDropTarget, Agile = false)]
struct Target {
    hwnd: HWND,
    held: RefCell<Vec<Thing>>,
}

impl Target {
    /// Show where it would land, and answer what would happen.
    fn over(&self, pt: &POINTL, effect: *mut DROPEFFECT) {
        let at = POINT { x: pt.x, y: pt.y };
        let fits = frames::change(self.hwnd, |a| a.held_over(at, &self.held.borrow())).unwrap_or(false);
        let Some(effect) = (unsafe { effect.as_mut() }) else { return };
        let can = |e: DROPEFFECT| effect.contains(e).then_some(e);
        *effect = can(DROPEFFECT_COPY).or(can(DROPEFFECT_LINK)).filter(|_| fits).unwrap_or(DROPEFFECT_NONE);
    }

    fn unmark(&self) {
        frames::change(self.hwnd, |a| a.set_mark(None));
    }
}

#[allow(non_snake_case)]
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.held.replace(data.as_ref().map_or(vec![], things));
        self.over(pt, effect);
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.over(pt, effect);
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        self.held.take();
        self.unmark();
        Ok(())
    }

    fn Drop(&self, _: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.over(pt, effect);
        self.unmark();
        frames::push_to(self.hwnd, Ev::Dropped(POINT { x: pt.x, y: pt.y }, self.held.take()));
        Ok(())
    }
}

pub fn accept(hwnd: HWND) {
    let target: IDropTarget = Target { hwnd, held: RefCell::default() }.into();
    let _ = unsafe { RegisterDragDrop(hwnd, &target) };
}

/// Only in a test build: "x y effects over|drop text|url|page|file", and on the next line what is dragged. A real drag
/// follows the user's mouse. Answers with the effect.
#[cfg(debug_assertions)]
pub fn pretend(hwnd: HWND, what: &str) -> Option<u32> {
    let (how, held) = what.split_once('\n')?;
    let how: Vec<&str> = how.split(' ').collect();
    let [x, y, effects] = [0, 1, 2].map(|i| how.get(i).and_then(|n| n.parse::<i32>().ok()).unwrap_or(0));
    let data = match *how.get(4)? {
        "page" => link(held, "A dragged page").ok()?,
        kind => {
            let data: IDataObject = unsafe { SHCreateDataObject(None, None, None) }.ok()?;
            let files = || [20u32, 0, 0, 0, 1].into_iter().flat_map(u32::to_le_bytes).chain(wide(held)).chain([0, 0]).collect::<Vec<u8>>();
            match kind {
                "file" => put(&data, CF_HDROP.0 as u32, -1, &files()),
                "url" => put(&data, named(CFSTR_INETURLW), -1, &wide(held)),
                _ => put(&data, CF_UNICODETEXT.0 as u32, -1, &wide(held)),
            }.ok()?;
            data
        }
    };
    let (target, keys, at): (IDropTarget, _, _) = (Target { hwnd, held: RefCell::default() }.into(), MODIFIERKEYS_FLAGS(0), POINTL { x, y });
    let mut effect = DROPEFFECT(effects as u32);
    unsafe {
        target.DragEnter(&data, keys, at, &mut effect).ok()?;
        if how[3] == "drop" && effect != DROPEFFECT_NONE {
            target.Drop(&data, keys, at, &mut effect).ok()?;
        }
    }
    Some(effect.0)
}

pub fn refuse(hwnd: HWND) {
    let _ = unsafe { RevokeDragDrop(hwnd) };
}

fn put(data: &IDataObject, id: u32, index: i32, bytes: &[u8]) -> Result<()> {
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(mem) as *mut u8, bytes.len());
        let _ = GlobalUnlock(mem);
        let mut m = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, ..Default::default() };
        m.u.hGlobal = mem;
        // on success the memory belongs to `data`
        data.SetData(&format(id, index), &m, true).inspect_err(|_| ReleaseStgMedium(&mut m))
    }
}

fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// A page as a link: for browsers, as text, and as a file for the desktop and folders.
fn link(url: &str, title: &str) -> Result<IDataObject> {
    let data: IDataObject = unsafe { SHCreateDataObject(None, None, None)? };
    put(&data, named(NAMED), -1, &wide(&format!("{url}\n{}", title.replace(['\r', '\n'], " "))))?;
    put(&data, named(CFSTR_INETURLW), -1, &wide(url))?;
    put(&data, CF_UNICODETEXT.0 as u32, -1, &wide(url))?;
    let body = format!("[InternetShortcut]\r\nURL={url}\r\n");
    let mut file = FILEDESCRIPTORW { dwFlags: (FD_UNICODE.0 | FD_FILESIZE.0) as u32, nFileSizeLow: body.len() as u32, ..Default::default() };
    let name = format!("{}.url", system::file_name(if title.is_empty() { host(url) } else { title }));
    let mut chars = [0u16; 260];
    chars.iter_mut().zip(name.encode_utf16()).for_each(|(to, c)| *to = c);
    file.cFileName = chars;
    let group = FILEGROUPDESCRIPTORW { cItems: 1, fgd: [file] };
    put(&data, named(CFSTR_FILEDESCRIPTORW), -1, unsafe { std::slice::from_raw_parts(&group as *const _ as *const u8, size_of_val(&group)) })?;
    put(&data, named(CFSTR_FILECONTENTS), 0, body.as_bytes())?;
    Ok(data)
}

/// Let the user drag a page to another program. Returns when it is dropped.
pub(super) fn drag_link(from: HWND, url: &str, title: &str) {
    if let Ok(data) = link(url, title) {
        // a test has no button down, so this would drop at once, wherever the user's mouse is
        #[cfg(debug_assertions)]
        if let (Some(_), Some(dir)) = (std::env::var_os("AQUALITE_QUIET"), std::env::var_os("AQUALITE_DATA")) {
            let _ = std::fs::write(Path::new(&dir).join("dragged.txt"), format!("{:?}", things(&data)));
            return;
        }
        let _ = unsafe { SHDoDragDrop(Some(from), &data, None, DROPEFFECT_COPY | DROPEFFECT_LINK) };
    }
}

/// Further than the hand shakes in a click.
fn far(from: POINT, to: POINT) -> bool {
    let slop = unsafe { GetSystemMetrics(SM_CXDRAG) }.max(4);
    (to.x - from.x).abs() > slop || (to.y - from.y).abs() > slop
}

/// A line at `x`, as high as `r`.
fn upright(x: i32, half: i32, r: &RECT) -> RECT {
    RECT { left: x - half, right: x + half, ..*r }
}

impl App {
    /// What is at this place on the screen, and the mark for it.
    fn landing(&self, at: POINT) -> Option<(Place, (RECT, bool))> {
        if self.bare || self.gone || !self.bars() {
            return None;
        }
        let p = self.here(at);
        let inside = |r: &RECT| unsafe { PtInRect(r, p) }.as_bool();
        if inside(&self.strip_area()) {
            return self.strip_landing(p, false);
        }
        if let Some(r) = self.rect_of(Part::Address).filter(inside) {
            return Some((Place::Address, (r, true)));
        }
        self.mark_landing(p, true)
    }

    /// The same for a place among the tabs. `into`: the middle of a tab stands for its page.
    fn strip_landing(&self, p: POINT, into: bool) -> Option<(Place, (RECT, bool))> {
        let (area, side, half) = (self.strip_area(), self.on(Setting::Side), self.px(1));
        let inside = |r: &RECT| unsafe { PtInRect(r, p) }.as_bool();
        if !self.bars() || !inside(&area) {
            return None;
        }
        let parts = self.parts();
        if into {
            // tabs react up to the edge of the screen
            let middle = |r: &RECT| {
                let (x, y) = ((r.right - r.left) / 4, (r.bottom - r.top) / 4);
                if side { RECT { top: r.top + y, bottom: r.bottom - y, ..*r } } else { RECT { left: r.left + x, right: r.right - x, top: area.top, ..*r } }
            };
            if let Some((i, r)) = parts.iter().find_map(|(part, r)| if let Part::Tab(i) = *part { Some((i, *r)) } else { None }.filter(|_| inside(&middle(r)))) {
                return Some((Place::Into(i), (r, true)));
            }
        }
        let line = |r: RECT, end: bool| if side {
            let y = if end { r.bottom } else { r.top };
            (RECT { top: y - half, bottom: y + half, ..r }, false)
        } else {
            (upright(if end { r.right } else { r.left }.max(half), half, &r), false)
        };
        let past = |r: &RECT| if side { p.y >= r.bottom } else { p.x >= r.right };
        // behind the name of a folded group, its tabs come first
        if let Some((Part::Group(g), r)) = parts.iter().rfind(|x| matches!(x.0, Part::Tab(_) | Part::Group(_))) && past(r) && let Some(last) = self.tabs.iter().rposition(|t| t.group == *g) {
            return Some((Place::Tab(last + 1, 0), line(*r, true)));
        }
        let to = self.slot_at(p);
        let at = |part: Part| parts.iter().find(|x| x.0 == part).map(|x| x.1);
        // the first tab of a group: the name before it decides whether this is in the group
        if let Some(t) = self.tabs.get(to).filter(|t| t.group != 0 && to.checked_sub(1).is_none_or(|i| self.tabs[i].group != t.group)) && let Some(name) = at(Part::Group(t.group)) {
            return Some(if past(&name) { (Place::Tab(to, t.group), line(at(Part::Tab(to))?, false)) } else { (Place::Tab(to, 0), line(name, false)) });
        }
        // before the tab there, or behind the last one
        let mark = at(Part::Tab(to)).map(|r| line(r, false)).or(to.checked_sub(1).and_then(|i| at(Part::Tab(i))).map(|r| line(r, true)))?;
        Some((Place::Tab(to, 0), mark))
    }

    /// The same for something of the bookmarks bar.
    fn held_landing(&self, held: &Held) -> Option<(Place, (RECT, bool))> {
        match &held.what {
            // a script works on the page in front, so it has no place among the tabs, and neither has a whole folder
            Mark::Page(url) if !url.to_ascii_lowercase().starts_with("javascript:") => self.strip_landing(held.at, true),
            _ => None,
        }.or_else(|| self.mark_landing(held.at, matches!(held.what, Mark::Page(_))))
    }

    /// The same for a place in the bookmarks bar. `folders`: it can go into one.
    fn mark_landing(&self, p: POINT, folders: bool) -> Option<(Place, (RECT, bool))> {
        let (top, room, half) = (self.strip_h() + self.bar_h(), self.room(), self.px(1));
        let inside = |r: &RECT| unsafe { PtInRect(r, p) }.as_bool();
        if !inside(&RECT { top, bottom: top + self.bar_height(), left: room.left.max(0), right: room.right }) {
            return None;
        }
        let shown: Vec<(Part, RECT)> = self.parts().into_iter().filter(|x| matches!(x.0, Part::Bookmark(_) | Part::Folder(_))).collect();
        for (part, r) in &shown {
            // the edges of a folder are places beside it
            let edge = (r.right - r.left) / 4;
            if let Part::Folder(i) = *part && folders && (r.left + edge..r.right - edge).contains(&p.x) {
                return Some((Place::Folder(i), (*r, true)));
            }
            if p.x < (r.left + r.right) / 2 {
                return Some((Place::Mark(Some(*part)), (upright(r.left, half, r), false)));
            }
        }
        // the last one that shows can have others behind it that didn't fit
        let (last, r) = shown.last()?;
        let next = self.bar_widths.iter().map(|b| b.0).skip_while(|b| b != last).nth(1);
        Some((Place::Mark(next), (upright(r.right, half, r), false)))
    }

    fn mark_of(&self, part: Part) -> Option<Mark> {
        match part {
            Part::Bookmark(i) => self.store.bookmarks.get(i).map(|b| Mark::Page(b.url.clone())),
            Part::Folder(i) => self.store.folders().get(i).map(|f| Mark::Folder(f.to_string())),
            _ => None,
        }
    }

    /// The mouse went down on something in the bookmarks bar. What a click does waits until the button is up.
    pub(super) fn hold_mark(&mut self, part: Part, from: POINT) {
        self.drop_state.held = self.mark_of(part).map(|what| Held { part, what, from, at: from, moved: false, ghost: None });
        if let Part::Bookmark(i) = part && let Some(url) = self.store.bookmarks.get(i).map(|b| b.url.clone()) {
            self.rush_ahead(&url);
        }
    }

    /// Something of the bookmarks bar as it looks there, see-through, and not shown yet.
    fn ghost(&self, part: Part, from: POINT) -> Option<Ghost> {
        let (r, tab) = (self.rect_of(part)?, self.front()?);
        let size = SIZE { cx: r.right - r.left, cy: r.bottom - r.top };
        let all = RECT { left: 0, top: 0, right: size.cx, bottom: size.cy };
        unsafe {
            let hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST, w!("STATIC"), None, WS_POPUP, 0, 0, size.cx, size.cy, Some(self.hwnd), None, None, None).ok()?;
            // a little below the mouse, so that the line where it lands stays in sight
            let ghost = Ghost { hwnd, by: POINT { x: r.left - from.x, y: self.px(6) } };
            // Windows owns the region from here on
            SetWindowRgn(hwnd, Some(CreateRoundRectRgn(0, 0, size.cx + 1, size.cy + 1, draw::cut(self.px(12)), draw::cut(self.px(12)))), false);
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let bmp = CreateCompatibleBitmap(screen, size.cx, size.cy);
            let old = SelectObject(dc, bmp.into());
            draw::fill(dc, all, self.theme.hover);
            self.draw_part(dc, part, all, tab);
            let look = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 225, ..Default::default() };
            let _ = UpdateLayeredWindow(hwnd, None, None, Some(&size), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&look), ULW_ALPHA);
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
            Some(ghost)
        }
    }

    /// The mouse moves with its button down. True when something of the bookmarks bar is held.
    pub(super) fn pull_mark(&mut self, p: POINT) -> bool {
        let Some(held) = &mut self.drop_state.held else { return false };
        held.at = p;
        let was_moved = held.moved;
        held.moved |= far(held.from, p);
        if held.moved {
            let new = held.ghost.is_none().then_some((held.part, held.from));
            if !was_moved {
                self.drop_ahead();
            }
            if let Some((part, from)) = new {
                let ghost = self.ghost(part, from);
                if let Some(held) = &mut self.drop_state.held {
                    held.ghost = ghost;
                }
            }
            if let Some(g) = self.drop_state.held.as_ref().and_then(|h| h.ghost.as_ref()) {
                let mut at = p;
                let _ = unsafe { ClientToScreen(self.hwnd, &mut at) };
                let _ = unsafe { SetWindowPos(g.hwnd, None, at.x + g.by.x, at.y + g.by.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW) };
            }
            let to = self.drop_state.held.as_ref().and_then(|h| self.held_landing(h));
            self.set_mark(to.map(|l| l.1));
        }
        true
    }

    /// The button is up again, or something else took the mouse. True when something of the bookmarks bar was held.
    pub(super) fn drop_mark(&mut self, up: bool) -> bool {
        let Some(held) = self.drop_state.held.take() else { return false };
        self.set_mark(None);
        if !held.moved {
            if self.hover == Some(held.part) && self.mark_of(held.part).as_ref() == Some(&held.what) {
                self.press(held.part);
            }
            return true;
        }
        let to = self.held_landing(&held).filter(|_| up);
        match (to.map(|l| l.0), &held.what) {
            (Some(Place::Tab(to, group)), Mark::Page(url)) => {
                let id = self.open_between(to, group, url.clone());
                self.select_id(id);
                return true;
            }
            (Some(Place::Into(i)), Mark::Page(url)) => {
                self.open_in(i, url.clone());
                return true;
            }
            (Some(Place::Mark(before)), what) => {
                let before = before.and_then(|b| self.mark_of(b));
                self.store.place_mark(what, before.as_ref());
            }
            (Some(Place::Folder(i)), Mark::Page(url)) => {
                let Some(folder) = self.store.folders().get(i).map(|f| f.to_string()) else { return true };
                self.store.bookmark(url, "", &folder);
            }
            _ => return true,
        }
        self.marks_changed();
        true
    }

    /// A tab for `url` before tab `to`. It loads once the user looks at it.
    fn open_between(&mut self, to: usize, group: u32, url: String) -> u32 {
        let id = self.add_tab(to, Kind::Web, url);
        self.settle_jar(id, 0);
        if let Some(t) = self.tab(id).filter(|_| group != 0) {
            t.group = group;
        }
        id
    }

    /// Go to tab `i`, and there to `url`, as a click on a bookmark does.
    fn open_in(&mut self, i: usize, url: String) {
        if self.tabs[i].is_site() && matches!(self.tabs[i].view, View::None) {
            // asleep: its page starts with the new address, never with the old one
            if self.jar_for(&url).is_some_and(|j| j != self.tabs[i].jar) {
                let id = self.open_between(i + 1, 0, url);
                return self.select_id(id);
            }
            let t = &mut self.tabs[i];
            t.leave(&url);
            (t.url, t.title, t.scroll) = (url, String::new(), 0);
            // what was known about the old page
            (t.insecure, t.waiting, t.live, t.original, t.offers) = (None, false, None, None, (false, false));
            t.visited.clear();
            let _ = unsafe { DestroyIcon(std::mem::take(&mut t.icon)) };
            return self.select(i);
        }
        if i != self.active {
            self.select(i);
        }
        self.open_at(url, How::Here);
    }

    /// Esc: it stays where it was.
    pub(super) fn leave_mark(&mut self) {
        if self.drop_state.held.take().is_some() {
            self.set_mark(None);
        }
    }

    /// Whether these things can be let go here. Marks the place.
    fn held_over(&mut self, at: POINT, held: &[Thing]) -> bool {
        let page = held.iter().any(|t| matches!(t, Thing::Page(..)));
        // words are no bookmark
        let to = self.landing(at).filter(|l| page || !held.is_empty() && matches!(l.0, Place::Tab(..) | Place::Address));
        self.set_mark(to.map(|l| l.1));
        to.is_some()
    }

    fn set_mark(&mut self, mark: Option<(RECT, bool)>) {
        if self.drop_state.mark != mark {
            self.drop_state.mark = mark;
            self.repaint();
        }
    }

    pub(super) fn dropped(&mut self, at: POINT, held: Vec<Thing>) {
        let Some((place, _)) = self.landing(at) else { return };
        let engine = self.store.engine().1.to_string();
        let url = |t: Thing| match t {
            Thing::Page(url, _) => url,
            Thing::Words(w) => store::search(&w, &engine),
        };
        match place {
            Place::Address => {
                if let Some(u) = held.into_iter().next().map(url) {
                    self.open(u);
                }
            }
            Place::Tab(to, group) => {
                // only the first loads now, the others when the user looks at them
                let ids: Vec<u32> = held.into_iter().map(url).enumerate().map(|(i, u)| self.open_between(to + i, group, u)).collect();
                if let Some(id) = ids.first() {
                    self.select_id(*id);
                }
            }
            Place::Into(_) => {} // only for bookmarks
            Place::Mark(_) | Place::Folder(_) => {
                let folder = if let Place::Folder(i) = place { self.store.folders().get(i).map_or(String::new(), |f| f.to_string()) } else { String::new() };
                let before = if let Place::Mark(Some(part)) = place { self.mark_of(part) } else { None };
                self.store.change_bookmarks(|list| for t in held {
                    let Thing::Page(url, title) = t else { continue };
                    if before == Some(Mark::Page(url.clone())) {
                        continue; // it is there already
                    }
                    let old = list.iter().position(|b| b.url == url).map(|i| list.remove(i));
                    let title = if title.is_empty() { host(&url).to_string() } else { title };
                    let new = Entry { place: folder.clone(), ..old.unwrap_or_else(|| Entry::new(url, title)) };
                    let at = before.as_ref().and_then(|b| b.spot(list)).unwrap_or(list.len());
                    list.insert(at, new);
                });
                self.marks_changed();
            }
        }
    }

    /// The mouse moves with its button down after it went down on the site icon. True once the page is on its way out.
    pub(super) fn pull_icon(&mut self, p: POINT) -> bool {
        let Some(from) = self.drop_state.icon else { return false };
        if !far(from, p) {
            return true;
        }
        self.drop_state.icon = None;
        if let Some((url, title)) = self.front().filter(|t| allowed(&t.url)).map(|t| (t.url.clone(), t.label().to_string())) {
            let _ = unsafe { ReleaseCapture() };
            self.between(Between::DragPage(url, title));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(u: &str, t: &str) -> Thing {
        Thing::Page(u.into(), t.into())
    }

    fn made(parts: &[(u32, Vec<u8>)]) -> IDataObject {
        let _ = unsafe { OleInitialize(None) };
        let data: IDataObject = unsafe { SHCreateDataObject(None, None, None) }.unwrap();
        parts.iter().for_each(|(id, b)| put(&data, *id, -1, b).unwrap());
        data
    }

    #[test]
    fn what_may_be_dropped() {
        for u in ["https://a.com/x", "HTTP://a.com", "file:///C:/a%20b.pdf"] {
            assert!(allowed(u), "{u}");
        }
        for u in ["javascript:alert(1)", "data:text/html,x", "file://server/share/a", "file:////server/a", "file:///%5C%5Cserver/a", "file:///", "https://", "https://a.com/\nx", "chrome://settings", "", " javascript:1"] {
            assert!(!allowed(u), "{u}");
        }
    }

    #[test]
    fn dropped_text() {
        let words = |t: &str, w: &str| assert_eq!(from_text(t), Some(Thing::Words(w.into())), "{t}");
        words("  blue\r\n  whale\tsong ", "blue whale song");
        words("javascript:alert(1)", "javascript:alert(1)");
        words("data:text/html,<b>x", "data:text/html,<b>x");
        words("file:///C:/x.txt", "file:///C:/x.txt");
        words("view-source:https://a.com", "view-source:https://a.com");
        words("about:blank", "about:blank");
        words("https://a.com and more", "https://a.com and more");
        words("and/", "and/");
        words("שלום עולם", "שלום עולם");
        assert_eq!(from_text(" example.com/a?b \n"), Some(page("https://example.com/a?b", "")));
        assert_eq!(from_text("https://a.com/x"), Some(page("https://a.com/x", "")));
        assert_eq!(from_text(" \r\n "), None);
        assert!(matches!(from_text(&"long ".repeat(500)), Some(Thing::Words(w)) if w.chars().count() == WORDS));
    }

    #[test]
    fn reading_what_is_dragged() {
        let (text, url) = (CF_UNICODETEXT.0 as u32, named(CFSTR_INETURLW));
        assert_eq!(things(&link("https://a.com/x", "A page").unwrap()), [page("https://a.com/x", "A page")]);
        assert_eq!(things(&made(&[(text, wide("blue\nwhale"))])), [Thing::Words("blue whale".into())]);
        assert_eq!(things(&made(&[(text, wide("words")), (url, wide("https://b.com/"))])), [page("https://b.com/", "")]);
        assert_eq!(things(&made(&[(text, wide("javascript:1")), (url, wide("javascript:1"))])), []);
        assert_eq!(things(&made(&[(named(CFSTR_INETURLA), b"https://c.com/\0".to_vec())])), [page("https://c.com/", "")]);
        // a DROPFILES: 20 bytes with where the names start and that they are wide, then the names and an empty one
        let exe = std::env::current_exe().unwrap().to_string_lossy().to_string();
        let mut files: Vec<u8> = [20u32, 0, 0, 0, 1].into_iter().flat_map(u32::to_le_bytes).collect();
        [&exe, "G:\\not there.txt", "\\\\server\\share\\a.txt", ""].iter().for_each(|f| files.extend(wide(f)));
        let name = Path::new(&exe).file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(things(&made(&[(CF_HDROP.0 as u32, files)])), [page(&store::file_url(&exe), &name)]);
        assert_eq!(things(&made(&[])), []);
    }
}
