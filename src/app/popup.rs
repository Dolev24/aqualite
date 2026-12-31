//! Showing a menu. It is Windows' own, so keys, submenus and scrolling come with it; only the rows are drawn here.
use super::{icons::Icon, menus::{Item, Under}, *};
use crate::{WM_ARROWS, frames::{change, push_to, read_at}};
use std::ffi::c_void;
use windows::Win32::{System::{LibraryLoader::GetModuleHandleW, Threading::{GetCurrentProcessId, GetCurrentThreadId}}, UI::Accessibility::MSAAMENUINFO};

#[derive(Clone, Copy, PartialEq)]
enum Shape { Text, Line, More, Zoom }

/// What Windows keeps with an item for us. Screen readers look for the first field at the start.
#[repr(C)]
struct Row {
    spoken: MSAAMENUINFO,
    name: Vec<u16>,
    text: String,
    key: String,
    icon: Option<Icon>,
    picture: HBITMAP,
    ticked: bool,
    off: bool,
    shape: Shape,
}

/// The zoom row of the open menu, which works without closing it.
#[derive(Clone, Copy)]
struct Zoom { hwnd: HWND, menu: HMENU, at: u32 }

#[derive(Clone, Copy, PartialEq)]
enum Cell4 { Out, Reset, In, Full, None }

thread_local! {
    static ZOOM: Cell<Option<Zoom>> = const { Cell::new(None) };
    /// The button of it that the mouse is on, and the percentage it was drawn with.
    static HOT: Cell<Cell4> = const { Cell::new(Cell4::None) };
    static DRAWN: Cell<i32> = const { Cell::new(0) };
    /// What the wheel turned over a menu and isn't a whole row yet.
    static TURNED: Cell<i32> = const { Cell::new(0) };
    /// While a row is only chosen to scroll to it, so it must not light up.
    static PASSING: Cell<bool> = const { Cell::new(false) };
}

/// What Windows sends a menu to choose a row, which it then scrolls to. Not in its headers, and there is no other way to scroll one.
const MN_SELECTITEM: u32 = 0x1E5;

/// Show the menu that `App` made. It runs its own message loop, so `App` must not be borrowed.
pub fn show_menu(hwnd: HWND) {
    let Some((menu, list, back)) = change(hwnd, |a| Some((a.take_menu()?, a.list, a.theme.bar))).flatten() else { return };
    let push = |ev| push_to(hwnd, ev);
    unsafe {
        let (mut events, mut rows) = (vec![], vec![]);
        let Some(handle) = build(menu.items, &mut events, &mut rows) else { return };
        let brush = CreateSolidBrush(rgb(back));
        let _ = SetMenuInfo(handle, &MENUINFO { cbSize: size_of::<MENUINFO>() as u32, fMask: MIM_BACKGROUND | MIM_APPLYTOSUBMENUS, hbrBack: brush, ..Default::default() });
        // a long folder is a list to scroll, not a wall from top to bottom
        if let Some(Under::Part(Part::Folder(_) | Part::MoreMarks)) = menu.under {
            let high = read_at(hwnd, |a| a.tx(28) * 16).unwrap_or(0) as u32; // 0 is no limit
            let _ = SetMenuInfo(handle, &MENUINFO { cbSize: size_of::<MENUINFO>() as u32, fMask: MIM_MAXHEIGHT | MIM_APPLYTOSUBMENUS, cyMax: high, ..Default::default() });
        }
        let zoom = (0..GetMenuItemCount(Some(handle)) as u32).find(|i| rows_at(handle, *i).is_some_and(|r| r.shape == Shape::Zoom));
        ZOOM.set(zoom.map(|at| Zoom { hwnd, menu: handle, at }));
        HOT.set(Cell4::None);
        TURNED.set(0);
        let hook = SetWindowsHookExW(WH_MSGFILTER, Some(filter), None, GetCurrentThreadId()).ok();
        let wheel = SetWindowsHookExW(WH_MOUSE_LL, Some(real_wheel), GetModuleHandleW(None).ok().map(Into::into), 0).ok();
        // while a page has the focus the arrow keys would go there, not to the menu
        let mut owner = 0;
        GetWindowThreadProcessId(GetFocus(), Some(&mut owner));
        let in_page = owner != GetCurrentProcessId();
        if in_page {
            let _ = SetFocus(Some(list));
        }
        let picked = TrackPopupMenu(handle, TPM_RETURNCMD | TPM_NOANIMATION | if menu.right { TPM_RIGHTALIGN } else { TPM_LEFTALIGN }, menu.at.x, menu.at.y, None, hwnd, None);
        match menu.under {
            Some(Under::Part(part)) => drop_click(hwnd, |p| read_at(hwnd, |a| a.part_at(p)).flatten() == Some(part)),
            Some(Under::Row(r)) => drop_click(list, |p| PtInRect(&r, p).as_bool()),
            Some(Under::Child(h, r)) => drop_click(h, |p| PtInRect(&r, p).as_bool()),
            None => {}
        }
        ZOOM.set(None);
        for h in [hook, wheel].into_iter().flatten() {
            let _ = UnhookWindowsHookEx(h);
        }
        let _ = DestroyMenu(handle); // and the ones inside it
        let _ = DeleteObject(brush.into());
        for r in rows.iter().filter(|r| !r.picture.is_invalid()) {
            let _ = DeleteObject(r.picture.into());
        }
        let picked = (picked.0 as usize).checked_sub(1).filter(|i| *i < events.len()).map(|i| events.swap_remove(i));
        // a box of ours takes the keyboard itself, and would close again when the page gets it
        if in_page && !matches!(picked, Some(Ev::Sound(volume::Input::Open) | Ev::Do(Action::DarkMenu | Action::Extensions))) {
            push(Ev::Do(Action::FocusPage));
        }
        if let Some(ev) = picked {
            push(ev);
        }
    }
}

/// Windows closes a menu at a click elsewhere and leaves the click for whoever is there. On the button of the
/// menu it would open the menu again.
fn drop_click(hwnd: HWND, on: impl Fn(POINT) -> bool) {
    let mut m = MSG::default();
    unsafe {
        if PeekMessageW(&mut m, Some(hwnd), WM_LBUTTONDOWN, WM_LBUTTONDBLCLK, PM_NOREMOVE).as_bool() && m.message != WM_LBUTTONUP {
            let p = POINT { x: m.lParam.0 as i16 as i32, y: (m.lParam.0 >> 16) as i16 as i32 };
            if on(p) {
                let _ = PeekMessageW(&mut m, Some(hwnd), m.message, m.message, PM_REMOVE);
            }
        }
    }
}

/// `events` gets what each item does; an item's number is its place in there, from 1.
fn build(items: Vec<Item>, events: &mut Vec<Ev>, rows: &mut Vec<Box<Row>>) -> Option<HMENU> {
    let menu = unsafe { CreatePopupMenu() }.ok()?;
    for mut item in items {
        let mut row = Row { spoken: Default::default(), name: vec![], text: String::new(), key: String::new(), icon: None, picture: HBITMAP::default(), ticked: false, off: false, shape: Shape::Text };
        loop {
            item = match item {
                Item::With(i, inner) => {
                    row.icon = Some(i);
                    *inner
                }
                Item::Pic(p, inner) => {
                    row.picture = p;
                    *inner
                }
                _ => break,
            }
        }
        let mut info = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE | MIIM_STRING | MIIM_DATA | MIIM_STATE | MIIM_ID, fType: MFT_OWNERDRAW, ..Default::default() };
        let mut does = |ev, row: &mut Row| {
            row.icon = row.icon.or_else(|| menus::icon_of(&ev));
            events.push(ev);
            events.len() as u32
        };
        let text = match item {
            Item::Line => {
                (row.shape, info.fType) = (Shape::Line, MFT_OWNERDRAW | MFT_SEPARATOR);
                String::new()
            }
            Item::Off(text) => {
                (row.off, info.fState) = (true, MFS_GRAYED);
                text
            }
            Item::Do(ev, text) => {
                info.wID = does(ev, &mut row);
                text
            }
            Item::Tick(ev, text, on) => {
                info.wID = does(ev, &mut row);
                row.ticked = on;
                // no mark means no: an icon there would look like one
                row.icon = None;
                if on {
                    info.fState = MFS_CHECKED;
                }
                text
            }
            Item::Zoom(now) => {
                info.wID = does(Ev::Do(Action::ZoomReset), &mut row);
                (row.shape, row.off) = (Shape::Zoom, now.is_none());
                if row.off {
                    info.fState = MFS_GRAYED;
                }
                now.map_or("Zoom".into(), |z| format!("Zoom\t{z}%"))
            }
            Item::More(text, inside) => {
                let Some(m) = build(inside, events, rows) else { continue };
                (row.shape, info.hSubMenu) = (Shape::More, m);
                info.fMask |= MIIM_SUBMENU;
                text
            }
            Item::With(..) | Item::Pic(..) => continue,
        };
        row.name = text.replace('\t', " ").encode_utf16().chain([0]).collect();
        let (text, key) = text.split_once('\t').unwrap_or((&text, ""));
        (row.text, row.key) = (text.into(), key.into());
        let mut row = Box::new(row);
        let name = PWSTR(row.name.as_mut_ptr());
        row.spoken = MSAAMENUINFO { dwMSAASignature: 0xAA0DF00D, cchWText: row.name.len() as u32 - 1, pszWText: name };
        (info.dwItemData, info.dwTypeData) = (&*row as *const Row as usize, name);
        let _ = unsafe { InsertMenuItemW(menu, u32::MAX, true, &info) };
        rows.push(row);
    }
    Some(menu)
}

/// The row of an item, for as long as its menu is there.
fn rows_at<'a>(menu: HMENU, at: u32) -> Option<&'a Row> {
    let mut info = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_DATA, ..Default::default() };
    unsafe {
        GetMenuItemInfoW(menu, at, true, &mut info).ok()?;
        (info.dwItemData as *const Row).as_ref()
    }
}

/// A letter goes to the next item that starts with it. Windows only does that for items it draws itself.
pub fn menu_letter(letter: u32, menu: HMENU) -> LRESULT {
    let letter = char::from_u32(letter).map(|c| c.to_lowercase().to_string());
    let n = unsafe { GetMenuItemCount(Some(menu)) }.max(0) as u32;
    let starts = |i: &u32| rows_at(menu, *i).is_some_and(|r| !r.off && r.text.chars().next().map(|c| c.to_lowercase().to_string()) == letter && letter.is_some());
    let on = (0..n).find(|i| unsafe { GetMenuState(menu, *i, MF_BYPOSITION) } & MF_HILITE.0 != 0);
    let all: Vec<u32> = (0..n).map(|i| (i + on.map_or(0, |o| o + 1)) % n).filter(starts).collect();
    match all[..] {
        [] => LRESULT((MNC_IGNORE << 16) as isize),
        [only] => LRESULT((MNC_EXECUTE << 16 | only) as isize),
        [next, ..] => LRESULT((MNC_SELECT << 16 | next) as isize),
    }
}

/// Sees what the mouse and the keys do before the open menu does.
extern "system" fn filter(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == MSGF_MENU as i32 {
        let m = unsafe { &*(lp.0 as *const MSG) };
        if on_wheel(m) || on_zoom(m) {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

/// Turning a real wheel did nothing to an open menu, only posted messages did. So it is caught before Windows gives it to a window, and posted to the menu under the mouse.
extern "system" fn real_wheel(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && wp.0 as u32 == WM_MOUSEWHEEL {
        unsafe {
            let m = &*(lp.0 as *const MSLLHOOKSTRUCT);
            let popup = WindowFromPoint(m.pt);
            if GetWindowThreadProcessId(popup, None) == GetCurrentThreadId() && SendMessageW(popup, MN_GETHMENU, None, None).0 != 0 {
                let at = (m.pt.y as u32) << 16 | m.pt.x as u32 & 0xffff;
                if PostMessageW(Some(popup), WM_MOUSEWHEEL, WPARAM((m.mouseData & 0xffff0000) as usize), LPARAM(at as isize)).is_ok() {
                    return LRESULT(1);
                }
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

/// The wheel scrolls a menu that is higher than it may be. Windows itself only does that with its arrows and the keys.
fn on_wheel(m: &MSG) -> bool {
    if m.message != WM_MOUSEWHEEL {
        return false;
    }
    let p = POINT { x: m.lParam.0 as i16 as i32, y: (m.lParam.0 >> 16) as i16 as i32 };
    unsafe {
        let popup = WindowFromPoint(p);
        let menu = HMENU(SendMessageW(popup, MN_GETHMENU, None, None).0 as _);
        let (count, mut all, mut top) = (GetMenuItemCount(Some(menu)), RECT::default(), POINT::default());
        if count <= 0 || GetClientRect(popup, &mut all).is_err() || !ClientToScreen(popup, &mut top).as_bool() {
            return false;
        }
        let row = |y| MenuItemFromPoint(None, menu, POINT { x: top.x + all.right / 2, y });
        let first = row(top.y);
        // at the very end there can be some room below the last one
        let last = Some(row(top.y + all.bottom - 1)).filter(|i| *i >= 0).unwrap_or(count - 1);
        if first < 0 || (first == 0 && last == count - 1) {
            return false;
        }
        let mut lines = 3u32;
        let _ = SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some(&mut lines as *mut _ as _), Default::default());
        // "one screen at a time" is a huge number
        let turned = TURNED.get() + (m.wParam.0 >> 16) as i16 as i32 * lines.min((last - first).max(1) as u32) as i32;
        TURNED.set(turned % 120);
        let rows = turned / 120;
        if rows != 0 {
            let mut to = if rows > 0 { first - rows } else { last - rows }.clamp(0, count - 1);
            // Windows doesn't scroll to a line
            if rows_at(menu, to as u32).is_some_and(|r| r.shape == Shape::Line) {
                to -= rows.signum();
            }
            // then the one under the mouse, or none (-1) on the arrows
            PASSING.set(true);
            SendMessageW(popup, MN_SELECTITEM, Some(WPARAM(to as usize)), None);
            PASSING.set(false);
            SendMessageW(popup, MN_SELECTITEM, Some(WPARAM(MenuItemFromPoint(None, menu, p).max(-1) as u32 as usize)), None);
        }
    }
    true
}

/// Whether this was for the zoom row, and the menu needn't know of it.
fn on_zoom(m: &MSG) -> bool {
    let Some(z) = ZOOM.get() else { return false };
    let does = |a| push_to(z.hwnd, Ev::Do(a));
    match m.message {
        WM_KEYDOWN if m.wParam.0 == VK_LEFT.0 as usize || m.wParam.0 == VK_RIGHT.0 as usize => {
            let on = unsafe { GetMenuState(z.menu, z.at, MF_BYPOSITION) };
            if on & MF_HILITE.0 == 0 {
                return false;
            }
            if on & MF_GRAYED.0 == 0 {
                does(if m.wParam.0 == VK_LEFT.0 as usize { Action::ZoomOut } else { Action::ZoomIn });
            }
            true
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP => {
            let mut p = POINT { x: m.lParam.0 as i16 as i32, y: (m.lParam.0 >> 16) as i16 as i32 };
            let mut r = RECT::default();
            let inside = unsafe {
                let _ = ClientToScreen(m.hwnd, &mut p);
                // the rectangle is where the row was before the menu scrolled
                let on = GetMenuItemRect(None, z.menu, z.at, &mut r).is_ok() && MenuItemFromPoint(None, z.menu, p) == z.at as i32;
                (r.top, r.bottom) = (p.y, p.y + 1);
                on
                    // a submenu can lie over it
                    && SendMessageW(WindowFromPoint(p), MN_GETHMENU, None, None).0 == z.menu.0 as isize
            };
            let cell = if inside { read_at(z.hwnd, |a| a.zoom_cells(r).into_iter().find(|c| unsafe { PtInRect(&c.1, p) }.as_bool()).map_or(Cell4::None, |c| c.0)).unwrap_or(Cell4::None) } else { Cell4::None };
            if HOT.replace(cell) != cell {
                redraw();
            }
            if m.message == WM_MOUSEMOVE || !inside {
                return false;
            }
            let live = read_at(z.hwnd, |a| a.zoom_now().is_some()) == Some(true);
            // the second press of two fast ones comes as a double click, and counts when it is let go
            if m.message == WM_LBUTTONUP {
                match cell {
                    Cell4::Full => {
                        let _ = unsafe { EndMenu() };
                        does(Action::FullScreen);
                    }
                    Cell4::Out if live => does(Action::ZoomOut),
                    Cell4::In if live => does(Action::ZoomIn),
                    Cell4::Reset if live => does(Action::ZoomReset),
                    _ => {}
                }
            }
            true
        }
        _ => false,
    }
}

/// The windows of the open menus.
fn open_menus() -> Vec<HWND> {
    extern "system" fn each(h: HWND, out: LPARAM) -> BOOL {
        let mut name = [0u16; 8];
        unsafe {
            let n = GetClassNameW(h, &mut name) as usize;
            if String::from_utf16_lossy(&name[..n]) == "#32768" {
                (*(out.0 as *mut Vec<HWND>)).push(h);
            }
        }
        true.into()
    }
    let mut out = vec![];
    let _ = unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(each), LPARAM(&mut out as *mut _ as isize)) };
    out
}

/// Draw the open menus again.
fn redraw() {
    for h in open_menus() {
        let _ = unsafe { InvalidateRect(Some(h), None, false) };
    }
}

/// A menu has done what there was to do. When the mouse comes on an arrow or leaves it, Windows draws its own without a word, so ours come after it.
pub fn menu_idle(hwnd: HWND) {
    for h in open_menus() {
        read_at(hwnd, |a| a.draw_arrows(h));
    }
}

/// Something happened: the engine tells the new zoom a moment later.
pub fn menu_news() {
    if let Some(z) = ZOOM.get() && read_at(z.hwnd, |a| a.zoom_now()).flatten().is_some_and(|n| n != DRAWN.get()) {
        redraw();
    }
}

impl App {
    /// The zoom of the page in front, in percent. `None` when there is no page.
    pub(super) fn zoom_now(&self) -> Option<i32> {
        self.front().filter(|t| t.page().is_some()).map(|t| (t.zoom * 100.).round() as i32)
    }

    /// Where text starts, behind the icon.
    fn menu_left(&self) -> i32 {
        self.px(46)
    }

    pub fn measure_menu(&self, m: &mut MEASUREITEMSTRUCT) {
        let row = unsafe { &*(m.itemData as *const Row) };
        if row.shape == Shape::Line {
            m.itemHeight = self.px(13) as u32;
            return;
        }
        let key = if row.key.is_empty() { 0 } else { self.px(16) + self.text_width(&row.key) };
        let end = match row.shape {
            Shape::More => self.px(40),
            Shape::Zoom => self.px(28 + 36 + 36 + 1 + 48) + self.tx(52) - key,
            _ => self.px(24),
        };
        let wide = (self.menu_left() + self.text_width(&row.text) + key + end).max(self.px(180));
        m.itemWidth = wide as u32; // and Windows adds the room of a check mark
        m.itemHeight = self.tx(28) as u32;
    }

    fn zoom_cells(&self, r: RECT) -> [(Cell4, RECT); 4] {
        let mut right = r.right;
        let mut cell = |wide: i32| {
            let c = RECT { left: right - wide, right, ..r };
            right -= wide;
            c
        };
        let full = cell(self.px(48));
        cell(self.px(1));
        [(Cell4::Full, full), (Cell4::In, cell(self.px(36))), (Cell4::Reset, cell(self.tx(52))), (Cell4::Out, cell(self.px(36)))]
    }

    pub fn draw_menu(&self, d: &DRAWITEMSTRUCT) {
        let (row, th, p) = (unsafe { &*(d.itemData as *const Row) }, &self.theme, |v| self.px(v));
        self.off_screen(d, |dc, r| {
            if row.shape == Shape::Line {
                let y = (r.bottom - self.px(1)) / 2;
                return draw::fill(dc, RECT { top: y, bottom: y + p(1).max(1), ..r }, th.control);
            }
            if d.itemState.0 & ODS_SELECTED.0 != 0 && !PASSING.get() {
                draw::fill(dc, r, th.hover);
            }
            let color = if row.off { th.off } else { th.text };
            let side = RECT { left: r.left + p(16), right: r.left + p(36), ..r };
            if !row.picture.is_invalid() {
                self.draw_picture(dc, row.picture, side, if row.off { 110 } else { 255 });
            } else if row.ticked {
                self.icon(dc, icons::CHECK, th.accent_text, side);
            } else if let Some(i) = row.icon {
                self.icon(dc, i, color, side);
            }
            let mut text = RECT { left: r.left + self.menu_left(), right: r.right - p(24), ..r };
            match row.shape {
                Shape::More => {
                    self.icon(dc, icons::NEXT, color, RECT { left: r.right - p(32), right: r.right - p(12), ..r });
                    text.right = r.right - p(36);
                }
                Shape::Zoom => {
                    let now = self.zoom_now();
                    DRAWN.set(now.unwrap_or(0));
                    for (cell, c) in self.zoom_cells(r) {
                        let color = if cell == Cell4::Full { th.text } else { color };
                        if HOT.get() == cell && (cell == Cell4::Full || !row.off) {
                            draw::fill(dc, c, th.control);
                        }
                        match cell {
                            Cell4::Out => self.icon(dc, icons::MINUS, color, c),
                            Cell4::In => self.icon(dc, icons::PLUS, color, c),
                            Cell4::Full => {
                                draw::fill(dc, RECT { left: c.left - p(1).max(1), right: c.left, ..c }, th.control);
                                self.icon(dc, icons::FULL, color, c);
                            }
                            _ => self.label(dc, &format!("{}%", now.unwrap_or(100)), self.font, color, c, DT_CENTER),
                        }
                        text.right = text.right.min(c.left);
                    }
                }
                _ if !row.key.is_empty() => {
                    self.label(dc, &row.key, self.font, if row.off { th.off } else { th.dim }, text, DT_RIGHT);
                    text.right -= self.text_width(&row.key) + p(12);
                }
                _ => {}
            }
            self.label(dc, &row.text, self.font, color, text, DT_LEFT);
        });
        // or Windows draws its own arrow over ours
        let r = d.rcItem;
        unsafe {
            ExcludeClipRect(d.hDC, r.left, r.top, r.right, r.bottom);
            let popup = WindowFromDC(d.hDC);
            self.draw_frame(popup);
            let (mut all, mut at) = (RECT::default(), [POINT { x: 0, y: r.top }, POINT { x: 0, y: r.bottom }]);
            let _ = LPtoDP(d.hDC, &mut at);
            // Windows draws the arrows of a high menu after the rows at its ends, so ours come later
            if GetClientRect(popup, &mut all).is_ok() && (at[0].y <= 0 || at[1].y >= all.bottom) {
                let _ = PostMessageW(Some(self.hwnd), WM_ARROWS, WPARAM(popup.0 as usize), LPARAM(0));
            }
        }
    }

    /// The edge of a menu, which Windows makes light grey around our colours.
    pub(super) unsafe fn draw_frame(&self, popup: HWND) {
        if popup.is_invalid() {
            return;
        }
        let (edge, round, mut r) = (rgb(self.theme.control), draw::corners(DWMWCP_ROUNDSMALL), RECT::default());
        unsafe {
            let _ = DwmSetWindowAttribute(popup, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
            let _ = DwmSetWindowAttribute(popup, DWMWA_BORDER_COLOR, &edge as *const _ as _, 4);
            let _ = GetWindowRect(popup, &mut r);
            let dc = GetWindowDC(Some(popup));
            let brush = CreateSolidBrush(edge);
            FrameRect(dc, &RECT { left: 0, top: 0, right: r.right - r.left, bottom: r.bottom - r.top }, brush);
            let _ = DeleteObject(brush.into());
            ReleaseDC(Some(popup), dc);
        }
    }

    /// The arrows of a menu with more rows than it shows, at its edges outside the rows: white on dark themes, black on light ones.
    pub fn draw_arrows(&self, popup: HWND) {
        let (mut all, mut r) = (RECT::default(), RECT::default());
        unsafe {
            let known = GetWindowRect(popup, &mut r).and(GetClientRect(popup, &mut all));
            let (wide, high) = (r.right - r.left, r.bottom - r.top);
            let band = (high - all.bottom) / 2;
            if known.is_err() || band < self.px(10) {
                return; // closed in the meantime, or only the frame
            }
            let (dc, edge) = (GetWindowDC(Some(popup)), self.px(1).max(1));
            for (top, icon) in [(edge, icons::UP), (high - band, icons::DOWN)] {
                let place = RECT { left: edge, top, right: wide - edge, bottom: top + band - edge };
                self.off_screen(&DRAWITEMSTRUCT { hDC: dc, rcItem: place, ..Default::default() }, |dc, r| self.icon(dc, icon, if self.theme.dark { 0xffffff } else { 0 }, r));
            }
            ReleaseDC(Some(popup), dc);
        }
    }

    /// One of `menu_picture`, in the middle of `r`. `strong`: 255 is not see-through at all.
    pub(super) fn draw_picture(&self, dc: HDC, picture: HBITMAP, r: RECT, strong: u8) {
        let mut b = BITMAP::default();
        unsafe {
            GetObjectW(picture.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as *mut c_void));
            let from = CreateCompatibleDC(Some(dc));
            let old = SelectObject(from, picture.into());
            let (w, h) = (b.bmWidth, b.bmHeight);
            let _ = AlphaBlend(dc, (r.left + r.right - w) / 2, (r.top + r.bottom - h) / 2, w, h, from, 0, 0, w, h, BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: strong, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() });
            SelectObject(from, old);
            let _ = DeleteDC(from);
        }
    }
}
