//! Pictures from files: the small ones of sites, kept so that bookmarks and tiles can show them, and the one
//! behind the home page.
use super::{icons::Icon, *};
use crate::settings::PICTURES;
use std::{cell::RefCell, collections::{HashMap, HashSet}, path::Path};
use windows::Win32::Graphics::GdiPlus::{
    GdipCreateFromHDC, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDisposeImage, GdipDrawImageRectI, GdipFillRectangleI, GdipGetImageHeight, GdipGetImageWidth, GdipLoadImageFromFile,
    GdipSetInterpolationMode, InterpolationModeHighQualityBicubic, Status,
};

thread_local! {
    /// By the name of the site, the size, and whether it is for a dark background. An invalid one means there is no file.
    static FACES: RefCell<HashMap<(String, i32, bool), Face>> = RefCell::default();
}

/// The picture of a site, made for one size.
#[derive(Clone, Copy, Default)]
pub(super) struct Face {
    pub icon: HICON,
    size: i32,
    /// How wide the picture in the file is.
    wide: u32,
}

thread_local! {
    /// Sites that were asked for their picture in this run, those that will be, and how many are being asked now.
    static ASKED: RefCell<HashSet<String>> = RefCell::default();
    static WAITING: RefCell<Vec<String>> = RefCell::default();
    static BUSY: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Where a page says its picture is: the largest one of a kind that can be drawn here.
fn picture_link(html: &str, base: &str) -> Option<String> {
    let mut best: Option<(u32, String)> = None;
    for tag in html.split("<link").skip(1).filter_map(|t| t.split('>').next()) {
        let get = |name: &str| {
            let at = tag.to_ascii_lowercase().find(&format!("{name}="))? + name.len() + 1;
            let rest = &tag[at..];
            let quote = rest.chars().next().filter(|c| "\"'".contains(*c));
            Some(match quote { Some(q) => rest[1..].split(q).next()?, None => rest.split_whitespace().next()? }.to_string())
        };
        let (Some(rel), Some(href)) = (get("rel"), get("href")) else { continue };
        if !rel.to_ascii_lowercase().split(' ').any(|r| r == "icon" || r == "apple-touch-icon") || href.contains(".svg") || href.starts_with("data:") {
            continue;
        }
        let size = get("sizes").and_then(|s| s.split(['x', 'X']).next()?.parse().ok()).unwrap_or(16);
        // more than enough for a tile is only slower
        let worth = if size > 200 { 1 } else { size };
        let href = href.replace("&amp;", "&");
        let full = if href.starts_with("https://") { href } else if let Some(h) = href.strip_prefix("//") { format!("https://{h}") }
            else if href.contains("://") { continue } else { format!("{base}/{}", href.trim_start_matches(['.', '/'])) };
        if best.as_ref().is_none_or(|b| worth > b.0) {
            best = Some((worth, full));
        }
    }
    best.map(|b| b.1)
}

/// Whether these are the bytes of a kind of picture that is drawn here. GDI+ would read others too, such as drawings made of commands.
fn is_picture(b: &[u8]) -> bool {
    [&b"\x89PNG"[..], b"\0\0\x01\0", b"GIF8", b"\xff\xd8"].iter().any(|k| b.starts_with(k))
}

/// Slow. Empty when the site has none.
fn find_picture(name: &str) -> Vec<u8> {
    let base = format!("https://{name}");
    let good = |b: &Vec<u8>| (50..200_000).contains(&b.len()) && is_picture(b);
    let named = crate::update::fetch(&base, 10).and_then(|h| picture_link(&String::from_utf8_lossy(&h), &base));
    named.and_then(|u| crate::update::fetch(&u, 10)).filter(good).or_else(|| crate::update::fetch(&format!("{base}/favicon.ico"), 10).filter(good)).unwrap_or_default()
}

/// Its date is when a site with only a small picture was last asked for a larger one.
fn asked_file(picture: &Path) -> PathBuf {
    picture.with_added_extension("asked")
}

fn site(url: &str) -> &str {
    host(url).trim_start_matches("www.")
}

/// The part of a picture of `w` by `h` that fills `to`: where to put its corner, and how large to draw it.
fn cover((w, h): (u32, u32), to: SIZE) -> RECT {
    let share = (to.cx as f64 / w.max(1) as f64).max(to.cy as f64 / h.max(1) as f64);
    let (cx, cy) = ((w as f64 * share).ceil() as i32, (h as f64 * share).ceil() as i32);
    let (left, top) = ((to.cx - cx) / 2, (to.cy - cy) / 2);
    RECT { left, top, right: left + cx, bottom: top + cy }
}

fn read(png: &[u8], size: i32, on_dark: bool) -> Face {
    let (dark, wide) = web::look_of(png);
    if wide == 0 {
        return Face::default();
    }
    Face { icon: web::icon_of(png, size, dark && on_dark), size, wide }
}

/// The files of these are others now.
fn forget(which: impl Fn(&str) -> bool) {
    FACES.with_borrow_mut(|all| all.retain(|(name, ..), face| {
        let gone = which(name);
        if gone {
            let _ = unsafe { DestroyIcon(face.icon) };
        }
        !gone
    }));
}

/// In front of the id of an extension in `FACES`: no site has a colon in its name.
const EXT: &str = "ext:";

/// For every list of extensions that is made: one may have been added, updated or removed, also by another window.
pub(super) fn forget_extensions() {
    forget(|name| name.starts_with(EXT));
}

impl App {
    pub(super) fn draw_face(&self, dc: HDC, Face { icon, size, .. }: Face, left: i32, top: i32) {
        let _ = unsafe { DrawIconEx(dc, left, top, icon, size, size, 0, None, DI_NORMAL) };
    }

    /// A picture of 16 pixels for a menu, or `icon` when there is none. Whoever shows it deletes it.
    pub(super) fn menu_picture(&self, face: Option<Face>, icon: Icon) -> HBITMAP {
        let size = self.px(16);
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size, biHeight: -size, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        unsafe {
            let mut bits = std::ptr::null_mut();
            let Ok(bmp) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) else { return HBITMAP::default() };
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, bmp.into());
            if let Some(face) = face {
                self.draw_face(dc, face, 0, 0);
            } else {
                self.icon(dc, icon, 0xffffff, RECT { left: 0, top: 0, right: size, bottom: size });
                let _ = GdiFlush();
                // white on black says how much each pixel is covered: the same in the right colour, on nothing
                for px in std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize) {
                    let cover = *px & 0xff;
                    let part = |shift: u32| (self.theme.dim >> shift & 0xff) * cover / 255 << shift;
                    *px = cover << 24 | part(16) | part(8) | part(0);
                }
            }
            SelectObject(dc, old);
            let _ = DeleteDC(dc);
            bmp
        }
    }

    fn face_file(&self, site: &str) -> Option<PathBuf> {
        let safe = !site.is_empty() && site.len() < 100 && site.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
        safe.then(|| self.store.path("icons").join(format!("{site}.png")))
    }

    /// The picture of the site that `at` begins with, such as "example.com/page".
    pub(super) fn face(&self, at: &str, size: i32) -> Option<Face> {
        let name = at.split(['/', ':', ',', ' ', '?', '#']).next()?.trim_start_matches("www.");
        let file = self.face_file(name)?;
        let face = FACES.with_borrow_mut(|all| *all.entry((name.into(), size, self.theme.dark)).or_insert_with(|| std::fs::read(file).map_or(Face::default(), |png| read(&png, size, self.theme.dark))));
        (!face.icon.is_invalid()).then_some(face)
    }

    /// The icon of an extension, from its own files.
    pub(super) fn extension_face(&self, id: &str, size: i32) -> Option<Face> {
        let face = FACES.with_borrow_mut(|all| *all.entry((format!("{EXT}{id}"), size, self.theme.dark)).or_insert_with(|| {
            let e = self.store.extensions.iter().find(|e| e.id == id);
            e.and_then(|e| ext::icons(&e.dir, size as u32).filter(|f| is_picture(f)).map(|f| read(&f, size, self.theme.dark)).find(|f| !f.icon.is_invalid())).unwrap_or_default()
        }));
        (!face.icon.is_invalid()).then_some(face)
    }

    /// The same as `face` for something the user chose to have in sight. When there is no picture yet, or one
    /// that is too small for a tile, the site is asked for it.
    pub(super) fn face_or_ask(&self, url: &str, size: i32) -> Option<Face> {
        let found = self.face(pages::short(url), size);
        // shortcut: a proxy isn't used for this, so with one the picture comes with the next visit
        if found.is_none_or(|f| f.wide < 32) && !self.store.private && self.store.text("proxy").is_empty() && url.starts_with("http") && !web::at_home(url) {
            let name = site(url).to_string();
            let asked = |f: PathBuf| std::fs::metadata(f).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|a| a.as_secs() < 7 * 86_400));
            let last = self.face_file(&name).map(|f| if found.is_some() { asked_file(&f) } else { f });
            if ASKED.with_borrow_mut(|a| a.insert(name.clone())) && !last.is_none_or(asked) {
                WAITING.with_borrow_mut(|w| w.push(host(url).into()));
                self.ask_faces();
            }
        }
        found
    }

    /// A few at a time.
    fn ask_faces(&self) {
        while BUSY.get() < 4 {
            let Some(name) = WAITING.with_borrow_mut(|w| w.pop()) else { return };
            BUSY.set(BUSY.get() + 1);
            crate::in_background(self.hwnd, move || {
                let png = find_picture(&name);
                Some(News::Face(name, png))
            });
        }
    }

    pub(super) fn face_came(&self, name: &str, png: Vec<u8>) {
        BUSY.set(BUSY.get() - 1);
        let name = name.trim_start_matches("www.");
        if let Some(file) = self.face_file(name) {
            let _ = std::fs::create_dir_all(self.store.path("icons"));
            let (old, new) = (std::fs::read(&file).map_or(0, |old| web::look_of(&old).1), web::look_of(&png).1);
            if old > 0 && new < 32 {
                let _ = std::fs::write(asked_file(&file), ""); // not again this week
            }
            if new > old || old == 0 {
                let _ = std::fs::write(&file, &png); // an empty one: the same
                forget(|n| n == name);
                self.repaint();
            }
        }
        self.ask_faces();
    }

    /// Keep the picture of a site that is a bookmark, or was visited a few times.
    pub(super) fn keep_face(&self, url: &str, png: &[u8]) {
        let name = site(url);
        let known = || self.store.bookmarks.iter().any(|b| site(&b.url) == name) || self.store.history.iter().filter(|e| site(&e.url) == name).take(3).count() == 3;
        let Some(file) = self.face_file(name).filter(|_| !self.store.private && (50..200_000).contains(&png.len()) && known()) else { return };
        // the engine makes them as small as a tab needs, and tiles want more
        if std::fs::read(&file).is_ok_and(|old| old == png || web::look_of(&old).1 > web::look_of(png).1) {
            return;
        }
        let _ = std::fs::create_dir_all(self.store.path("icons"));
        if std::fs::write(&file, png).is_ok() {
            forget(|n| n == name);
            self.repaint();
        }
    }

    /// Nothing may be left of sites that are in neither the bookmarks nor the history, and no copy of a page that
    /// is no longer kept for later.
    pub(super) fn tidy_files(&self) {
        if self.store.private {
            return;
        }
        let sites: HashSet<String> = self.store.bookmarks.iter().chain(&self.store.history).map(|e| format!("{}.png", site(&e.url))).collect();
        let copies: HashSet<String> = self.store.bookmarks.iter().filter(|b| b.place == LATER).filter_map(|b| Some(self.copy_file(&b.url).file_name()?.to_string_lossy().into())).collect();
        for (folder, wanted) in [("icons", sites), ("offline", copies)] {
            for f in std::fs::read_dir(self.store.path(folder)).into_iter().flatten().flatten() {
                if !wanted.contains(f.file_name().to_string_lossy().trim_end_matches(".asked")) {
                    let _ = std::fs::remove_file(f.path());
                }
            }
        }
        // the ones without a file may have got one
        FACES.with_borrow_mut(|all| all.retain(|_, face| !face.icon.is_invalid()));
    }

    // ---- copies of pages ----

    /// Where the copy of a page is that was kept for later.
    pub(super) fn copy_file(&self, url: &str) -> PathBuf {
        // FNV-1a: has to stay the same in every version
        let name = url.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        self.store.path("offline").join(format!("{name:016x}.mhtml"))
    }

    pub(super) fn has_copy(&self, url: &str) -> bool {
        self.copy_file(url).is_file()
    }

    // ---- behind the home page ----

    /// Draw the picture of the home page. (0, 0) of `dc` is at `at` in the window.
    pub(super) fn draw_backdrop(&self, dc: HDC, at: POINT) {
        let (file, area) = (self.store.text("backdrop"), self.content());
        if self.store.private || !self.at_home() {
            return;
        }
        if file.is_empty() {
            // in a low window it would be behind everything
            if self.on(Setting::Water) && self.theme.name != "High contrast" && area.bottom - area.top >= self.px(480) {
                draw::draw_water(dc, RECT { top: area.bottom - (area.bottom - area.top) * 24 / 100, ..area }, at, self.theme.water());
            }
            return;
        }
        let size = SIZE { cx: area.right - area.left, cy: area.bottom - area.top };
        let mut kept = self.backdrop.borrow_mut();
        if kept.as_ref().is_none_or(|k| k.0 != size || k.1 != file) {
            free(kept.take());
            *kept = load(dc, Path::new(file), size, (255 - PICTURES[self.setting(Setting::Picture)]) << 24 | self.theme.page).map(|b| (size, file.into(), b));
        }
        let Some((_, _, bmp)) = &*kept else { return };
        unsafe {
            let from = CreateCompatibleDC(Some(dc));
            let old = SelectObject(from, (*bmp).into());
            let _ = BitBlt(dc, area.left - at.x, area.top - at.y, size.cx, size.cy, Some(from), 0, 0, SRCCOPY);
            SelectObject(from, old);
            let _ = DeleteDC(from);
        }
    }

    /// It takes a few MB, so it goes as soon as it isn't on the screen.
    pub(super) fn drop_backdrop(&self) {
        free(self.backdrop.take());
    }
}

pub(super) type Backdrop = Option<(SIZE, String, HBITMAP)>;

fn free(b: Backdrop) {
    if let Some(b) = b {
        let _ = unsafe { DeleteObject(b.2.into()) };
    }
}

/// The picture at the size it is shown, under a veil of the colour `over` so that text on it can be read.
fn load(screen: HDC, file: &Path, size: SIZE, over: u32) -> Option<HBITMAP> {
    unsafe {
        let mut image = std::ptr::null_mut();
        if size.cx <= 0 || size.cy <= 0 || GdipLoadImageFromFile(&HSTRING::from(file), &mut image) != Status(0) {
            return None;
        }
        let (mut w, mut h) = (0, 0);
        GdipGetImageWidth(image, &mut w);
        GdipGetImageHeight(image, &mut h);
        let dc = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, size.cx, size.cy);
        let old = SelectObject(dc, bmp.into());
        let (mut g, mut veil) = (std::ptr::null_mut(), std::ptr::null_mut());
        GdipCreateFromHDC(dc, &mut g);
        GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
        let to = cover((w, h), size);
        GdipDrawImageRectI(g, image, to.left, to.top, to.right - to.left, to.bottom - to.top);
        GdipCreateSolidFill(over, &mut veil);
        GdipFillRectangleI(g, veil as _, 0, 0, size.cx, size.cy);
        GdipDeleteBrush(veil as _);
        GdipDeleteGraphics(g);
        GdipDisposeImage(image);
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        Some(bmp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_in_pages() {
        let at = |html: &str| picture_link(html, "https://a.b");
        let two = r#"<link rel="icon" sizes="16x16" href="/s.png"><link rel='apple-touch-icon' sizes=180x180 href='//c.d/big.png?a=1&amp;b=2'><link rel=icon sizes=512x512 href=/huge.png>"#;
        assert_eq!(at(two).as_deref(), Some("https://c.d/big.png?a=1&b=2"));
        assert_eq!(at(r#"<link rel="shortcut icon" href="img/x.ico">"#).as_deref(), Some("https://a.b/img/x.ico"));
        for no in ["", "<link", r#"<link rel=stylesheet href=/a.css>"#, r#"<link rel=icon href=/a.svg>"#, r#"<link rel=icon href="http://x/a.png">"#, r#"<link rel=icon href="data:x">"#] {
            assert_eq!(at(no), None);
        }
    }

    #[test]
    fn covers() {
        let r = |a: (u32, u32), b: (i32, i32)| cover(a, SIZE { cx: b.0, cy: b.1 });
        assert_eq!(r((100, 100), (200, 100)), RECT { left: 0, top: -50, right: 200, bottom: 150 });
        assert_eq!(r((400, 100), (200, 100)), RECT { left: -100, top: 0, right: 300, bottom: 100 });
        assert_eq!(r((3, 7), (3, 7)), RECT { left: 0, top: 0, right: 3, bottom: 7 });
    }
}
