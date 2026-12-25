//! Mouse cursors to choose from. Each is a few lines here: the window draws them with GDI+, pages get the same as an SVG.
use crate::{app::icons::trace, web::{Page, TOKEN}};
use std::cell::{Cell, RefCell};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    Graphics::{Gdi::{DeleteObject, HBITMAP}, GdiPlus::*},
    UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
};
use windows::core::HSTRING;

/// In the settings; what comes after the first is `CURSORS`. The place is what is kept, so new ones go at the end.
pub const NAMES: &[&str] = &["Like Windows", "Black", "White", "Accent colour", "Ring", "Cross", "Mac", "Mac, white", "iPad", "Gold", "Silver", "Rose gold", "Midnight", "Emerald", "Glass", "Cat paw", "Rocket", "Pencil", "Heart", "Pizza", "Sword", "Carrot", "Lightning", "Star", "Neon", "Pixels", "Sunset", "Drop", "Laser dot", "Highlighter", "Prism", "Aurora", "Magenta", "Ice blue", "Red", "Orange", "Violet", "Lime", "Moonlight", "Material", "Fluent", "Graphite", "Candy", "Mint", "Fire"];
/// Where a new heading begins in Settings.
pub const HEADS: [(usize, &str); 6] = [(6, "Apple style"), (9, "Premium"), (15, "Fun"), (24, "More"), (30, "Neon"), (39, "Modern")];

/// A shape on a square of 24 by 24, in the letters of `Icon` without A and F, which makes it a path for SVG too.
struct Shape {
    path: &'static str,
    /// Thin lines on it.
    lines: &'static str,
    /// The point that clicks.
    tip: (i32, i32),
    /// What is painted on it in colours of its own, 0xAARRGGBB.
    more: &'static [(&'static str, u32)],
}

#[derive(Clone, Copy)]
struct Cursor {
    arrow: &'static Shape,
    /// Over links and buttons of a page.
    link: &'static Shape,
    /// From the top to the bottom, 0xAARRGGBB.
    fill: [u32; 2],
    /// The line around it, in the same way.
    edge: [u32; 2],
    /// With a shadow.
    soft: bool,
    /// The line shines.
    glow: bool,
}

const fn plain(arrow: &'static Shape, link: &'static Shape, color: u32) -> Cursor {
    Cursor { arrow, link, fill: [color, color], edge: [edge(color); 2], soft: false, glow: false }
}

const fn soft(arrow: &'static Shape, fill: [u32; 2], edge: u32) -> Cursor {
    Cursor { arrow, link: &HAND, fill, edge: [edge; 2], soft: true, glow: false }
}

const fn neon(fill: [u32; 2], edge: [u32; 2]) -> Cursor {
    Cursor { arrow: &DART, link: &HAND, fill, edge, soft: false, glow: true }
}

/// How large the square is at 100% scaling.
pub const SIZES: [i32; 4] = [24, 32, 40, 48];
/// The engine lets no picture reach over the right and the bottom edge of a page and takes the next one in the list there, at
/// last the one of Windows. So a large one has this one after it.
const NEAR: i32 = 32;
/// How much of it is left, in percent.
pub const FADES: [u32; 4] = [100, 80, 60, 40];

/// What is chosen in Settings.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Look {
    /// Of `NAMES`.
    pub choice: usize,
    /// Of `SIZES`.
    pub size: usize,
    /// Of `FADES`.
    pub fade: usize,
    /// 0xRRGGBB
    pub accent: u32,
}

const ARROW: Shape = Shape { path: "M4 3 L4 18.5 L7.8 15.1 L10.4 21 L13.2 19.8 L10.6 14 L15.6 13.7 Z", lines: "", tip: (4, 3), more: &[] };
const WEDGE: Shape = Shape { path: "M4 3 L19.5 9.3 L12.6 12.1 L9.8 19 Z", lines: "", tip: (4, 3), more: &[] };
const HAND: Shape = Shape {
    path: "M8.2 4.2 C8.2 2.1 11.2 2.1 11.2 4.2 L11.2 9.6 C11.5 8.3 13.9 8.5 14 10 C14.4 8.9 16.6 9.1 16.7 10.7 C17.2 9.9 19.2 10.2 19.2 12 L19.2 15.4 C19.2 19.2 17 21.5 13.7 21.5 C10.9 21.5 9.3 20.6 8 18.6 L4.5 13.4 C3.3 11.6 5.6 10.1 6.9 11.6 L8.2 13.1 Z",
    lines: "M11.2 9.6 L11.2 12 M14 10 L14 12.3 M16.7 10.7 L16.7 12.6",
    tip: (10, 3),
    more: &[],
};
const DROP: Shape = Shape { path: "M4 4 C9 4.6 13.3 5.4 16.5 8.6 C19.8 11.9 19.8 15.5 17.7 17.7 C15.5 19.8 11.9 19.8 8.6 16.5 C5.4 13.3 4.6 9 4 4 Z", lines: "", tip: (4, 4), more: &[] };
const RING: Shape = Shape { path: "M20 12 C20 16.4 16.4 20 12 20 C7.6 20 4 16.4 4 12 C4 7.6 7.6 4 12 4 C16.4 4 20 7.6 20 12 Z M17.6 12 C17.6 8.9 15.1 6.4 12 6.4 C8.9 6.4 6.4 8.9 6.4 12 C6.4 15.1 8.9 17.6 12 17.6 C15.1 17.6 17.6 15.1 17.6 12 Z M13.2 12 C13.2 12.7 12.7 13.2 12 13.2 C11.3 13.2 10.8 12.7 10.8 12 C10.8 11.3 11.3 10.8 12 10.8 C12.7 10.8 13.2 11.3 13.2 12 Z", lines: "", tip: (12, 12), more: &[] };
const DISC: Shape = Shape { path: "M20 12 C20 16.4 16.4 20 12 20 C7.6 20 4 16.4 4 12 C4 7.6 7.6 4 12 4 C16.4 4 20 7.6 20 12 Z M17.6 12 C17.6 8.9 15.1 6.4 12 6.4 C8.9 6.4 6.4 8.9 6.4 12 C6.4 15.1 8.9 17.6 12 17.6 C15.1 17.6 17.6 15.1 17.6 12 Z M15.4 12 C15.4 13.9 13.9 15.4 12 15.4 C10.1 15.4 8.6 13.9 8.6 12 C8.6 10.1 10.1 8.6 12 8.6 C13.9 8.6 15.4 10.1 15.4 12 Z", lines: "", tip: (12, 12), more: &[] };
const CROSS: Shape = Shape { path: "M11 3 L13 3 L13 11 L21 11 L21 13 L13 13 L13 21 L11 21 L11 13 L3 13 L3 11 L11 11 Z", lines: "", tip: (12, 12), more: &[] };
const MAC: Shape = Shape { path: "M5 3.2 C5 2.6 5.7 2.3 6.1 2.7 L17.2 13.3 C17.7 13.8 17.4 14.6 16.7 14.6 L12.4 14.8 L14.9 20 C15.1 20.4 14.9 20.8 14.5 21 L13 21.7 C12.6 21.9 12.2 21.7 12 21.3 L9.6 16 L6.1 19.1 C5.7 19.5 5 19.2 5 18.6 Z", lines: "", tip: (5, 3), more: &[] };
const DOT: Shape = Shape { path: "M18.6 12 C18.6 15.6 15.6 18.6 12 18.6 C8.4 18.6 5.4 15.6 5.4 12 C5.4 8.4 8.4 5.4 12 5.4 C15.6 5.4 18.6 8.4 18.6 12 Z", lines: "", tip: (12, 12), more: &[] };
const BIG_DOT: Shape = Shape { path: "M21.4 12 C21.4 17.2 17.2 21.4 12 21.4 C6.8 21.4 2.6 17.2 2.6 12 C2.6 6.8 6.8 2.6 12 2.6 C17.2 2.6 21.4 6.8 21.4 12 Z", lines: "", tip: (12, 12), more: &[] };
const FACET: Shape = Shape { path: "M4 3 L19.5 9.3 L12.6 12.1 L9.8 19 Z", lines: "", tip: (4, 3), more: &[("M4 3 L12.6 12.1 L9.8 19 Z", 0x38000000), ("M4 3 L19.5 9.3 L17.3 10.2 Z", 0x70ffffff)] };
const PAW: Shape = Shape { path: "M12 11.6 C15.4 11.6 18.4 15.3 18.4 18 C18.4 20.6 15.8 20.8 12 19.9 C8.2 20.8 5.6 20.6 5.6 18 C5.6 15.3 8.6 11.6 12 11.6 Z M11 6.2 C11 7.7 10.1 9 9.1 9 C8.1 9 7.2 7.7 7.2 6.2 C7.2 4.7 8.1 3.4 9.1 3.4 C10.1 3.4 11 4.7 11 6.2 Z M16.8 6.2 C16.8 7.7 15.9 9 14.9 9 C13.9 9 13 7.7 13 6.2 C13 4.7 13.9 3.4 14.9 3.4 C15.9 3.4 16.8 4.7 16.8 6.2 Z M6.3 11 C6.3 12.3 5.5 13.4 4.6 13.4 C3.7 13.4 2.9 12.3 2.9 11 C2.9 9.7 3.7 8.6 4.6 8.6 C5.5 8.6 6.3 9.7 6.3 11 Z M21.1 11 C21.1 12.3 20.3 13.4 19.4 13.4 C18.5 13.4 17.7 12.3 17.7 11 C17.7 9.7 18.5 8.6 19.4 8.6 C20.3 8.6 21.1 9.7 21.1 11 Z", lines: "", tip: (9, 4), more: &[] };
const ROCKET: Shape = Shape { path: "M4 3.2 C7.7 3.2 10.6 5 13.3 8 L17.7 8.4 L20 11.3 L16.4 12 L15.7 12.7 L18.1 17.3 L13.5 14.9 L12.8 15.6 L12.1 19.2 L9.2 16.9 L8.8 12.5 C5.8 9.8 4 6.9 4 3.2 Z", lines: "", tip: (4, 3), more: &[("M4 3.2 C7.7 3.2 10.6 5 13.3 8 L16.4 12 L12.8 15.6 L8.8 12.5 C5.8 9.8 4 6.9 4 3.2 Z", 0xfff4f5f7), ("M4 3.2 C5.8 3.2 7.5 3.7 8.9 4.5 L5.3 8.1 C4.5 6.7 4 5 4 3.2 Z", 0xffe5383b), ("M15.7 12.7 L18.1 17.3 L13.5 14.9 Z", 0xffffa62b), ("M10.9 7.7 C11.5 8.3 11.5 9.4 10.9 10.1 C10.2 10.7 9.1 10.7 8.5 10.1 C7.8 9.4 7.8 8.3 8.5 7.7 C9.1 7 10.2 7 10.9 7.7 Z", 0xff2f80ed)] };
const PENCIL: Shape = Shape { path: "M4 3.2 L9.4 5.1 L19.9 15.6 L16.4 19.1 L5.9 8.6 Z", lines: "", tip: (4, 3), more: &[("M4 3.2 L9.4 5.1 L5.9 8.6 Z", 0xffffe3b8), ("M4 3.2 L6.3 4 L4.8 5.5 Z", 0xff26282c), ("M16.5 12.2 L17.8 13.5 L14.3 17 L13 15.7 Z", 0xffb9bec6), ("M17.8 13.5 L19.9 15.6 L16.4 19.1 L14.3 17 Z", 0xfff2849e), ("M9.4 5.1 L16.5 12.2 L15.4 13.3 L8.3 6.2 Z", 0x30000000)] };
const HEART: Shape = Shape { path: "M12 21.2 C6.2 16.8 2.6 13.4 2.6 9 C2.6 3.4 9.6 2.2 12 7 C14.4 2.2 21.4 3.4 21.4 9 C21.4 13.4 17.8 16.8 12 21.2 Z", lines: "", tip: (12, 12), more: &[("M8.7 8.2 C8.7 9 8 9.7 7.2 9.7 C6.4 9.7 5.7 9 5.7 8.2 C5.7 7.4 6.4 6.7 7.2 6.7 C8 6.7 8.7 7.4 8.7 8.2 Z", 0xa0ffffff)] };
const PIZZA: Shape = Shape { path: "M4 3.2 L19.3 9.1 C22 11.5 12.3 21.2 9.9 18.5 Z", lines: "", tip: (4, 3), more: &[("M17.9 8.6 L19.3 9.1 C22 11.5 12.3 21.2 9.9 18.5 L9.4 17.1 C12.8 16.2 17 12 17.9 8.6 Z", 0xffc77b30), ("M9.5 6.7 C10.1 7.3 10.1 8.2 9.5 8.7 C9 9.3 8.1 9.3 7.5 8.7 C7 8.2 7 7.3 7.5 6.7 C8.1 6.2 9 6.2 9.5 6.7 Z", 0xffd9362b), ("M14.9 8.4 C15.5 9.1 15.5 10.1 14.9 10.7 C14.3 11.3 13.3 11.3 12.6 10.7 C12 10.1 12 9.1 12.6 8.4 C13.3 7.8 14.3 7.8 14.9 8.4 Z", 0xffd9362b), ("M11.1 11.7 C11.7 12.3 11.7 13.2 11.1 13.8 C10.5 14.4 9.5 14.4 8.9 13.8 C8.4 13.2 8.4 12.3 8.9 11.7 C9.5 11.1 10.5 11.1 11.1 11.7 Z", 0xffd9362b)] };
const SWORD: Shape = Shape { path: "M4 3.2 L7.5 4.2 L14.5 11.1 L16.7 8.9 L18.3 10.4 L15.7 13 L19.4 16.8 L17.6 18.6 L13.8 14.9 L11.2 17.5 L9.7 15.9 L11.9 13.7 L5 6.7 Z", lines: "", tip: (4, 3), more: &[("M4 3.2 L7.5 4.2 L14.5 11.1 L13.2 12.4 Z", 0x38000000), ("M16.7 8.9 L18.3 10.4 L11.2 17.5 L9.7 15.9 Z", 0xffe0a526), ("M15.7 13 L19.4 16.8 L17.6 18.6 L13.8 14.9 Z", 0xff7a4a24)] };
const CARROT: Shape = Shape { path: "M4 3.2 C8.2 4.6 13.3 6.6 16 10.1 L21 12.5 L17 13.7 L18.6 17.8 L14.5 16.2 L13.3 20.2 L10.9 15.2 C7.4 12.5 5.4 7.4 4 3.2 Z", lines: "", tip: (4, 3), more: &[("M16 10.1 L21 12.5 L17 13.7 L18.6 17.8 L14.5 16.2 L13.3 20.2 L10.9 15.2 C13.3 14.8 15.6 12.5 16 10.1 Z", 0xff3f9b45), ("M6.4 8.7 L8.2 6.9 L8.9 7.6 L6.8 9.7 Z", 0x40000000), ("M13.1 7.4 L11.1 9.4 L11.8 10.1 L13.9 8 Z", 0x40000000)] };
const BOLT: Shape = Shape { path: "M4 3.2 L15.5 6.5 L12.9 8.7 L20.7 15.4 L5.8 13 L8.7 10.6 Z", lines: "", tip: (4, 3), more: &[] };
const STAR: Shape = Shape { path: "M4 3.2 L10.3 5.6 L15.5 1.4 L15.2 8.1 L20.8 11.7 L14.3 13.5 L12.5 20 L8.9 14.4 L2.2 14.7 L6.4 9.5 Z", lines: "", tip: (4, 3), more: &[] };
const PIXEL: Shape = Shape { path: "M4 3 L5.6 3 L5.6 4.6 L7.2 4.6 L7.2 6.2 L8.8 6.2 L8.8 7.8 L10.4 7.8 L10.4 9.4 L12 9.4 L12 11 L13.6 11 L13.6 12.6 L15.2 12.6 L15.2 14.2 L16.8 14.2 L16.8 15.8 L12 15.8 L12 17.4 L13.6 17.4 L13.6 20.6 L10.4 20.6 L10.4 17.4 L8.8 17.4 L8.8 15.8 L7.2 15.8 L7.2 17.4 L5.6 17.4 L5.6 19 L4 19 Z", lines: "", tip: (4, 3), more: &[] };
const PIXEL_HAND: Shape = Shape { path: "M8.4 2.4 L11.6 2.4 L11.6 8.8 L14.8 8.8 L14.8 10.4 L18 10.4 L18 12 L19.6 12 L19.6 18.4 L18 18.4 L18 21.6 L8.4 21.6 L8.4 18.4 L6.8 18.4 L6.8 16.8 L5.2 16.8 L5.2 15.2 L3.6 15.2 L3.6 12 L6.8 12 L6.8 13.6 L8.4 13.6 Z", lines: "", tip: (10, 3), more: &[] };
const LASER: Shape = Shape { path: "M16 12 C16 14.2 14.2 16 12 16 C9.8 16 8 14.2 8 12 C8 9.8 9.8 8 12 8 C14.2 8 16 9.8 16 12 Z", lines: "", tip: (12, 12), more: &[] };
const BIG_LASER: Shape = Shape { path: "M18 12 C18 15.3 15.3 18 12 18 C8.7 18 6 15.3 6 12 C6 8.7 8.7 6 12 6 C15.3 6 18 8.7 18 12 Z", lines: "", tip: (12, 12), more: &[("M14.6 12 C14.6 13.4 13.4 14.6 12 14.6 C10.6 14.6 9.4 13.4 9.4 12 C9.4 10.6 10.6 9.4 12 9.4 C13.4 9.4 14.6 10.6 14.6 12 Z", 0xffffffff)] };
const LAMP: Shape = Shape { path: "M22.4 12 C22.4 17.7 17.7 22.4 12 22.4 C6.3 22.4 1.6 17.7 1.6 12 C1.6 6.3 6.3 1.6 12 1.6 C17.7 1.6 22.4 6.3 22.4 12 Z", lines: "", tip: (12, 12), more: &[("M14 12 C14 13.1 13.1 14 12 14 C10.9 14 10 13.1 10 12 C10 10.9 10.9 10 12 10 C13.1 10 14 10.9 14 12 Z", 0xff111214)] };
const SMALL_LAMP: Shape = Shape { path: "M19.4 12 C19.4 16.1 16.1 19.4 12 19.4 C7.9 19.4 4.6 16.1 4.6 12 C4.6 7.9 7.9 4.6 12 4.6 C16.1 4.6 19.4 7.9 19.4 12 Z", lines: "", tip: (12, 12), more: &[("M14 12 C14 13.1 13.1 14 12 14 C10.9 14 10 13.1 10 12 C10 10.9 10.9 10 12 10 C13.1 10 14 10.9 14 12 Z", 0xff111214)] };

const DART: Shape = Shape { path: "M4.6 3.4 L18.8 14 L11.6 14.6 L6.6 20.2 Z", lines: "M4.6 3.4 L11.6 14.6", tip: (4, 3), more: &[("M4.6 3.4 L18.8 14 L11.6 14.6 Z", 0x28ffffff)] };
const TRIANGLE: Shape = Shape { path: "M4.8 3.2 C4.6 2.6 5.2 2.2 5.7 2.6 L18.2 12.6 C18.8 13.2 18.5 14 17.7 14 L12 14.4 L8.3 19 C7.8 19.6 7 19.4 6.8 18.6 Z", lines: "", tip: (5, 3), more: &[] };
/// Stands for the accent colour of the window.
const ACCENT: u32 = 0;
const CURSORS: [Cursor; 44] = [
    plain(&ARROW, &HAND, 0xff111214),
    plain(&ARROW, &HAND, 0xffffffff),
    plain(&WEDGE, &HAND, ACCENT),
    plain(&RING, &DISC, 0xff111214),
    plain(&CROSS, &HAND, 0xff111214),
    soft(&MAC, [0xff000000, 0xff000000], 0xffffffff),
    soft(&MAC, [0xffffffff, 0xffffffff], 0xff000000),
    Cursor { arrow: &DOT, link: &BIG_DOT, fill: [0xa08e8e93, 0xa08e8e93], edge: [0x60ffffff; 2], soft: false, glow: false },
    soft(&FACET, [0xfff9dc7c, 0xffb8811f], 0xff4a3208),
    soft(&FACET, [0xfff7f8fa, 0xff9aa1ab], 0xff33383f),
    soft(&FACET, [0xfff9cfc3, 0xffb76e79], 0xff4b2229),
    soft(&FACET, [0xff31406e, 0xff0b1026], 0xffd9b45b),
    soft(&FACET, [0xff4fd59a, 0xff04633f], 0xffffffff),
    soft(&WEDGE, [0xc0ffffff, 0x50a9c8ff], 0xff2a3a55),
    plain(&PAW, &HAND, 0xfff08bab),
    Cursor { edge: [0xff26282c; 2], ..plain(&ROCKET, &HAND, 0xffe5383b) },
    plain(&PENCIL, &HAND, 0xffffc93c),
    plain(&HEART, &HAND, 0xffe8344e),
    plain(&PIZZA, &HAND, 0xffffd152),
    plain(&SWORD, &HAND, 0xffd5dbe3),
    plain(&CARROT, &HAND, 0xffff8a2a),
    plain(&BOLT, &HAND, 0xffffd60a),
    plain(&STAR, &HAND, 0xffffc107),
    Cursor { edge: [0xff39ff14; 2], ..plain(&ARROW, &HAND, 0xff111214) },
    plain(&PIXEL, &PIXEL_HAND, 0xffffffff),
    soft(&WEDGE, [0xffffb347, 0xffd6336c], 0xffffffff),
    soft(&DROP, [0xff5fd3e8, 0xff12728c], 0xffffffff),
    plain(&LASER, &BIG_LASER, 0xffff2d2d),
    Cursor { arrow: &LAMP, link: &SMALL_LAMP, fill: [0x80ffe600, 0x80ffe600], edge: [0x90b39b00; 2], soft: false, glow: false },
    neon([0xff24262c, 0xff0c0d10], [0xff22e0ff, 0xffff2fb3]),
    neon([0xff24262c, 0xff0c0d10], [0xff2df5c8, 0xff8a5cff]),
    neon([0xff3a1040, 0xff14061a], [0xffff3ed8, 0xffff3ed8]),
    neon([0xff24262c, 0xff0c0d10], [0xff7fe9ff, 0xff1a9bff]),
    neon([0xff24262c, 0xff0c0d10], [0xffff6a5e, 0xffe3122b]),
    neon([0xff24262c, 0xff0c0d10], [0xffffc24a, 0xffff6a13]),
    neon([0xff5b2bd9, 0xff1b0b4a], [0xffc9a8ff, 0xffc9a8ff]),
    neon([0xff24262c, 0xff0c0d10], [0xffd8ff3e, 0xff39d353]),
    neon([0xff3b4252, 0xff171a22], [0xffffffff, 0xffb9c8e8]),
    plain(&TRIANGLE, &HAND, 0xff111214),
    soft(&TRIANGLE, [0xff6fd0ff, 0xff0b62d6], 0xffffffff),
    soft(&FACET, [0xff70757f, 0xff24272d], 0xffffffff),
    soft(&TRIANGLE, [0xffffa9d6, 0xffa98bff], 0xffffffff),
    soft(&TRIANGLE, [0xffb5f5dc, 0xff3cc9a3], 0xff17463b),
    soft(&TRIANGLE, [0xffffd93b, 0xffe8261c], 0xff4a1208),
];

/// How wide the line around it is, half of it on the shape itself, so that it can be seen on any page.
const EDGE: f32 = 2.4;
/// The shadow: how far down and to the right, its colour, and how wide it is.
const SHADOW: (f32, u32, f32) = (0.7, 0x38000000, 3.2);

/// The light around a line that shines: how much of its colour is left, of 255, and how wide it is.
const GLOW: [(u32, f32); 2] = [(0x30, 5.4), (0x58, 3.8)];

/// The same two colours, as clear as `alpha`.
fn clear(colors: [u32; 2], alpha: u32) -> [u32; 2] {
    colors.map(|c| c & 0xffffff | alpha << 24)
}

/// A line that can be told from `color`.
const fn edge(color: u32) -> u32 {
    let light = (color >> 16 & 0xff) * 3 + (color >> 8 & 0xff) * 6 + (color & 0xff);
    if light > 1400 { 0xff111214 } else { 0xffffffff }
}

impl Look {
    fn cursor(self) -> Option<Cursor> {
        let c = CURSORS.get(self.choice.checked_sub(1)?)?;
        Some(if c.fill[0] == ACCENT { plain(c.arrow, c.link, 0xff000000 | self.accent) } else { *c })
    }

    fn px(self) -> i32 {
        SIZES[self.size.min(SIZES.len() - 1)]
    }

    fn percent(self) -> u32 {
        FADES[self.fade.min(FADES.len() - 1)]
    }
}

/// A picture of `px` by `px`, to be disposed of.
fn draw(c: &Cursor, s: &Shape, px: i32, percent: u32) -> *mut GpBitmap {
    let (mut bmp, mut g) = (std::ptr::null_mut(), std::ptr::null_mut());
    unsafe {
        GdipCreateBitmapFromScan0(px, px, 0, 0x26200a, None, &mut bmp); // 32 bits with alpha
        GdipGetImageGraphicsContext(bmp as _, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        GdipScaleWorldTransform(g, px as f32 / 24., px as f32 / 24., MatrixOrderPrepend);
        let with = |shape: &str, paint: &dyn Fn(*mut GpPath)| {
            let mut path = std::ptr::null_mut();
            GdipCreatePath(FillModeAlternate, &mut path);
            trace(path, shape);
            paint(path);
            GdipDeletePath(path);
        };
        let brush = |[from, to]: [u32; 2]| -> *mut GpBrush {
            let (mut plain, mut both) = (std::ptr::null_mut(), std::ptr::null_mut());
            if from == to {
                GdipCreateSolidFill(from, &mut plain);
                return plain as _;
            }
            let (top, bottom) = (PointF { X: 0., Y: 0. }, PointF { X: 0., Y: 24. });
            GdipCreateLineBrush(&top, &bottom, from, to, WrapModeTileFlipXY, &mut both);
            both as _
        };
        let line = |shape: &str, colors: [u32; 2], wide: f32| with(shape, &|path| {
            let (mut pen, brush) = (std::ptr::null_mut(), brush(colors));
            GdipCreatePen2(brush, wide, UnitWorld, &mut pen);
            GdipSetPenLineJoin(pen, LineJoinRound);
            GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
            GdipDeleteBrush(brush);
        });
        let fill = |shape: &str, colors: [u32; 2]| with(shape, &|path| {
            let brush = brush(colors);
            GdipFillPath(g, brush, path);
            GdipDeleteBrush(brush);
        });
        if c.soft {
            GdipTranslateWorldTransform(g, SHADOW.0, SHADOW.0, MatrixOrderPrepend);
            line(s.path, [SHADOW.1; 2], SHADOW.2);
            GdipTranslateWorldTransform(g, -SHADOW.0, -SHADOW.0, MatrixOrderPrepend);
        }
        for (alpha, wide) in GLOW.into_iter().filter(|_| c.glow) {
            line(s.path, clear(c.edge, alpha), wide);
        }
        line(s.path, c.edge, EDGE);
        fill(s.path, c.fill);
        for (shape, color) in s.more {
            fill(shape, [*color; 2]);
        }
        if !s.lines.is_empty() {
            line(s.lines, c.edge, 1.);
        }
        GdipDeleteGraphics(g);
        if percent < 100 {
            let mut data = BitmapData::default();
            // read and write, 32 bits with alpha
            if GdipBitmapLockBits(bmp, std::ptr::null(), 3, 0x26200a, &mut data) == Ok {
                for dot in std::slice::from_raw_parts_mut(data.Scan0 as *mut u32, (px * px) as usize) {
                    *dot = *dot & 0xffffff | (*dot >> 24) * percent / 100 << 24;
                }
                GdipBitmapUnlockBits(bmp, &mut data);
            }
        }
    }
    bmp
}

/// The arrow and the hand for Settings, as large as they are with `px` for the scaling. Whoever shows them deletes them.
/// `None` for those of Windows.
pub fn pictures(look: Look, px: impl Fn(i32) -> i32) -> Option<[HBITMAP; 2]> {
    let c = look.cursor()?;
    Some([c.arrow, c.link].map(|s| unsafe {
        let (bmp, mut out) = (draw(&c, s, px(look.px()), look.percent()), HBITMAP::default());
        GdipCreateHBITMAPFromBitmap(bmp, &mut out, 0);
        GdipDisposeImage(bmp as _);
        out
    }))
}

fn make(c: &Cursor, s: &Shape, px: i32, percent: u32) -> HCURSOR {
    let (mut icon, mut info) = (HICON::default(), ICONINFO::default());
    unsafe {
        let bmp = draw(c, s, px, percent);
        GdipCreateHICONFromBitmap(bmp, &mut icon);
        GdipDisposeImage(bmp as _);
        if GetIconInfo(icon, &mut info).is_err() {
            return HCURSOR::default();
        }
        let _ = DestroyIcon(icon);
        (info.fIcon, info.xHotspot, info.yHotspot) = (false.into(), (s.tip.0 * px / 24) as u32, (s.tip.1 * px / 24) as u32);
        let made = CreateIconIndirect(&info).unwrap_or_default();
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        HCURSOR(made.0)
    }
}

thread_local! {
    static CHOSEN: Cell<Look> = const { Cell::new(Look { choice: 0, size: 0, fade: 0, accent: 0 }) };
    /// The one in use, what it was made for, and the scaling of that window.
    static MADE: RefCell<(Look, u32, HCURSOR)> = RefCell::default();
}

pub fn choose(look: Look) {
    CHOSEN.set(look);
}

/// For `WM_SETCURSOR`. False when Windows should do what it always does: over text, edges to pull at, and pages.
pub fn show(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> bool {
    let what = CHOSEN.get();
    let Some(c) = what.cursor() else { return false };
    if !matches!(lp.0 as u32 & 0xffff, HTCLIENT | HTCAPTION | HTSYSMENU | HTMINBUTTON | HTMAXBUTTON | HTCLOSE) {
        return false;
    }
    let mut name = [0; 16];
    let n = unsafe { GetClassNameW(HWND(wp.0 as _), &mut name) } as usize;
    let name = String::from_utf16_lossy(&name[..n]);
    if name.eq_ignore_ascii_case("Edit") || name.starts_with("Chrome") {
        return false;
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    MADE.with_borrow_mut(|m| {
        if (m.0, m.1) != (what, dpi) || m.2.is_invalid() {
            let new = make(&c, c.arrow, what.px() * dpi as i32 / 96, what.percent());
            if new.is_invalid() {
                return false;
            }
            let old = std::mem::replace(m, (what, dpi, new)).2;
            unsafe {
                SetCursor(Some(new)); // one in use can't be destroyed
                if !old.is_invalid() {
                    let _ = DestroyCursor(old);
                }
            }
        }
        unsafe { SetCursor(Some(m.2)) };
        true
    })
}

/// For CSS: the picture, its tip, and what shows where a website allows no pictures of others.
fn css(look: Look, c: &Cursor, s: &Shape, or: &str) -> String {
    let color = |c: u32| format!("%23{:06x}{:02x}", c & 0xffffff, c >> 24);
    let mut svg = String::new();
    if look.percent() < 100 {
        svg += &format!(" opacity='{}'", look.percent() as f32 / 100.);
    }
    svg += ">";
    if c.soft {
        svg += &format!("<path d='{}' transform='translate({1} {1})' fill='none' stroke='{2}' stroke-width='{3}' stroke-linejoin='round'/>", s.path, SHADOW.0, color(SHADOW.1), SHADOW.2);
    }
    let paint = |svg: &mut String, name: &str, [from, to]: [u32; 2]| {
        if from == to {
            return color(from);
        }
        *svg += &format!("<linearGradient id='{name}' gradientUnits='userSpaceOnUse' x1='0' y1='0' x2='0' y2='24'><stop stop-color='{}'/><stop offset='1' stop-color='{}'/></linearGradient>", color(from), color(to));
        format!("url(%23{name})")
    };
    let (fill, edge) = (paint(&mut svg, "f", c.fill), paint(&mut svg, "e", c.edge));
    for (alpha, wide) in GLOW.into_iter().filter(|_| c.glow) {
        svg += &format!("<path d='{}' fill='none' stroke='{edge}' stroke-opacity='{:.2}' stroke-width='{wide}' stroke-linejoin='round'/>", s.path, alpha as f32 / 255.);
    }
    svg += &format!("<path d='{0}' fill='none' stroke='{edge}' stroke-width='{EDGE}' stroke-linejoin='round'/><path d='{0}' fill='{fill}' fill-rule='evenodd'/>", s.path);
    for (shape, c) in s.more {
        svg += &format!("<path d='{shape}' fill='{}'/>", color(*c));
    }
    if !s.lines.is_empty() {
        svg += &format!("<path d='{}' fill='none' stroke='{edge}'/>", s.lines);
    }
    let one = |size: i32| format!("url(\"data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='{size}' height='{size}' viewBox='0 0 24 24'><g{svg}</g></svg>\") {} {},", s.tip.0 * size / 24, s.tip.1 * size / 24);
    let near = if look.px() > NEAR { one(NEAR) } else { String::new() };
    one(look.px()) + &near + or
}

/// What `Options` keeps for the pages: the two cursors for `cursor.js`.
pub fn for_pages(look: Look) -> String {
    let (arrow, link) = look.cursor().map_or_else(Default::default, |c| (css(look, &c, c.arrow, "auto"), css(look, &c, c.link, "pointer")));
    format!("{},{}", serde_json::Value::from(arrow), serde_json::Value::from(link))
}

fn script(both: &str) -> String {
    format!("{}(Symbol.for('cursor-{}'),{both})", include_str!("cursor.js").trim_end(), *TOKEN)
}

/// What a page has of it.
#[derive(Default)]
pub struct Shown {
    both: RefCell<String>,
    script: crate::web::Script,
}

impl Page {
    /// Bring the page in line with the choice, also one that is open already.
    pub fn point(&self, both: &str) {
        let was = self.cursor.both.replace(both.into());
        // a new page has nothing yet, and needs nothing for the cursor of Windows
        if was != both && !(was.is_empty() && both == for_pages(Look::default())) {
            self.point_again();
            self.keep_script(&self.cursor.script, script(both));
        }
    }

    /// Back brought a page as it was: another one may have been chosen since.
    pub fn point_again(&self) {
        if self.cursor.script.borrow().is_some() || *self.cursor.both.borrow() != for_pages(Look::default()) {
            self.run_everywhere(&HSTRING::from(script(&self.cursor.both.borrow())), || None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cursor_is_whole() {
        assert_eq!(NAMES.len(), CURSORS.len() + 1);
        for (i, c) in CURSORS.iter().enumerate() {
            for s in [c.arrow, c.link] {
                let numbers: Vec<f32> = format!("{} {} {}", s.path, s.lines, s.more.iter().map(|m| m.0).collect::<Vec<_>>().join(" ")).split(' ').filter_map(|w| w.trim_start_matches(['M', 'L', 'C']).parse().ok()).collect();
                // with its edge, or that would be cut off
                assert!(numbers.len() % 2 == 0 && numbers.iter().all(|n| (EDGE / 2. ..=24. - EDGE / 2.).contains(n)), "{}", NAMES[i + 1]);
                assert!(!s.path.contains(['A', 'F']) && s.path.ends_with('Z') && (0..24).contains(&s.tip.0) && (0..24).contains(&s.tip.1));
            }
            let look = Look { choice: i + 1, accent: 0x8ab4f8, ..Default::default() };
            let (small, large) = (for_pages(look), for_pages(Look { size: 3, fade: 1, ..look }));
            // a large one has a smaller one for the edge of the page
            assert!(small.contains(",pointer") && small.matches("url(\\\"").count() == 2 && !small.contains(" opacity="));
            assert!(large.contains("width='48'") && large.contains("width='32'") && large.contains(" opacity='0.8'"));
        }
        assert!(HEADS.iter().all(|h| h.0 % 3 == 0) && NAMES.len() % 3 == 0, "three on a line");
        let none = "\"\",\"\"";
        assert_eq!((for_pages(Look::default()), for_pages(Look { choice: 99, ..Default::default() })), (none.into(), none.into()));
        assert_eq!((edge(0xff111214), edge(0xffffffff), edge(0xff8ab4f8)), (0xffffffff, 0xff111214, 0xff111214));
        assert!(CURSORS.iter().filter(|c| c.fill[0] == ACCENT).count() == 1);
    }
}
