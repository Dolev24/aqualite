//! Sites as programs of their own: the list of them, and the number of unread messages on the taskbar button.
use super::{menus::{Item, clip}, *};
use windows::Win32::{System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance}, UI::Shell::{ITaskbarList3, TaskbarList}};

const FILE: &str = "apps.txt";

/// "(3) Inbox" has 3 unread, "(1,204) Inbox" 1204, and "(99+) Inbox" at least 99.
fn unread(title: &str) -> u32 {
    let Some((n, _)) = title.trim_start().strip_prefix('(').and_then(|t| t.split_once(')')) else { return 0 };
    let n = n.trim_end_matches('+');
    if !n.starts_with(|c: char| c.is_ascii_digit()) || n.contains(|c: char| !c.is_ascii_digit() && !matches!(c, ',' | '.')) {
        return 0;
    }
    n.replace([',', '.'], "").parse().unwrap_or(0)
}

/// How opaque a dot of a circle that fills a square of `size` is.
fn cover(x: i32, y: i32, size: i32) -> u8 {
    let (r, at) = (size as f32 / 2., |v: i32| v as f32 + 0.5 - size as f32 / 2.);
    ((r + 0.5 - at(x).hypot(at(y))).clamp(0., 1.) * 255.) as u8
}

impl App {
    pub(super) fn app_items(&self) -> Vec<Item> {
        let mut m: Vec<Item> = self.store.read(FILE).into_iter().map(|e| Item::More(clip(if e.title.is_empty() { &e.url } else { &e.title }), vec![
            Item::Do(Ev::Between(Between::Open(New::App(e.url.clone()))), "Open".into()), Item::Do(Ev::Site(e.url, SiteDo::AppGone), "Remove from this list".into()),
        ])).collect();
        if m.is_empty() {
            m.push(Item::Off("Sites that open in a window of their own".into()));
        }
        m.push(Item::Line);
        m.push(match self.front().filter(|t| t.url.starts_with("http")) {
            Some(t) => Item::Do(Ev::Site(t.url.clone(), SiteDo::Shortcut), "Make one of this site".into()),
            None => Item::Off("Make one of this site".into()),
        });
        m
    }

    /// The other windows read the file when they show it.
    pub(super) fn keep_app(&self, url: &str, title: Option<&str>) {
        if self.store.private {
            return;
        }
        let mut list = self.store.read(FILE);
        list.retain(|e| e.url != url);
        list.extend(title.map(|t| Entry::new(url, t)));
        self.store.save(FILE, &list);
    }

    /// The title of a site app changed.
    pub(super) fn show_unread(&self, title: &str) {
        let n = unread(title);
        if self.unread.replace(n) == n {
            return;
        }
        let icon = if n > 0 { self.number_icon(n) } else { None };
        unsafe {
            if let Ok(bar) = CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER) {
                let _ = bar.SetOverlayIcon(self.hwnd, icon.unwrap_or_default(), &HSTRING::from(if n > 0 { format!("{n} unread") } else { String::new() }));
            }
            if let Some(i) = icon {
                let _ = DestroyIcon(i); // the taskbar has its own copy
            }
        }
    }

    /// A white number on a red dot.
    fn number_icon(&self, n: u32) -> Option<HICON> {
        let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(self.hwnd)) };
        let head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size, biHeight: -size, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        unsafe {
            let bmp = CreateDIBSection(None, &head, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let (dc, all) = (CreateCompatibleDC(None), RECT { right: size, bottom: size, ..Default::default() });
            let old = SelectObject(dc, bmp.into());
            draw::fill(dc, all, 0xc42b1c);
            // without ClearType, which needs a solid background
            let font = CreateFontW(-size * if n > 9 { 9 } else { 11 } / 16, 0, 0, 0, 700, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"));
            self.label(dc, &n.min(99).to_string(), font, 0xffffff, all, DT_CENTER);
            let _ = GdiFlush();
            for (i, dot) in std::slice::from_raw_parts_mut(bits as *mut [u8; 4], (size * size) as usize).iter_mut().enumerate() {
                dot[3] = cover(i as i32 % size, i as i32 / size, size);
            }
            SelectObject(dc, old);
            let _ = DeleteDC(dc);
            let _ = DeleteObject(font.into());
            let mask = CreateBitmap(size, size, 1, 1, None);
            let icon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: bmp, ..Default::default() });
            let _ = DeleteObject(mask.into());
            let _ = DeleteObject(bmp.into());
            icon.ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unread_numbers() {
        for (title, n) in [("(3) Inbox", 3), ("(1,204) Inbox", 1204), ("(99+) Chat", 99), ("Inbox", 0), ("Film (1999)", 0), ("(new) Inbox", 0), ("() a", 0), ("(3", 0), ("(12:30) Meeting", 0), ("(99999999999) a", 0), ("(+) a", 0)] {
            assert_eq!(unread(title), n, "{title}");
        }
        assert_eq!((cover(0, 0, 16), cover(8, 8, 16)), (0, 255));
    }
}
