//! The icons of the toolbar, tabs and pages: drawn as lines, so they are sharp and equally heavy at any
//! scaling, and look the same on Windows 10 and 11.
use super::*;
use windows::Win32::Graphics::GdiPlus::{
    DashCapRound, GpPath, GdipAddPathArc, GdipAddPathBezier, GdipAddPathLine, GdipClosePathFigure, GdipCreatePen1, GdipDeletePen, GdipDrawPath, GdipScaleWorldTransform,
    GdipSetPenLineCap197819, GdipSetPenLineJoin, GdipSetPixelOffsetMode, GdipStartPathFigure, GdipTranslateWorldTransform, LineCapRound, LineJoinRound,
    MatrixOrderPrepend, PixelOffsetModeHalf, UnitWorld,
};

/// On a square of 16 by 16. M and L: move and line to x y. C: curve, three points. A: part of the ellipse
/// in the box x y w h, from an angle, by an angle, both in degrees and clockwise from the right. Z: back to
/// the start. F: filled too.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Icon(&'static str);

pub const BACK: Icon = Icon("M13.25 8 L2.75 8 M7.25 3.5 L2.75 8 L7.25 12.5");
pub const FORWARD: Icon = Icon("M2.75 8 L13.25 8 M8.75 3.5 L13.25 8 L8.75 12.5");
pub const RELOAD: Icon = Icon("A2.25 2.25 11.5 11.5 0 270 C9.6 2.25 11.2 2.9 12.3 4 L13.75 5.5 M13.75 2.25 L13.75 5.5 L10.5 5.5");
pub const CLOSE: Icon = Icon("M4 4 L12 12 M12 4 L4 12");
pub const PLUS: Icon = Icon("M8 3 L8 13 M3 8 L13 8");
pub const SEARCH: Icon = Icon("A2.25 2.25 9 9 0 360 M10 10 L13.75 13.75");
pub const MENU: Icon = Icon("M2.75 3.75 L13.25 3.75 M2.75 7.75 L13.25 7.75 M2.75 11.75 L13.25 11.75");
pub const DOWN: Icon = Icon("M4 6 L8 10 L12 6");
pub const LOADING: Icon = Icon("A2.5 2.5 11 11 -90 270");
pub const STAR: Icon = Icon("M8 1.9 L9.85 5.85 L14.18 6.39 L11 9.38 L11.82 13.66 L8 11.55 L4.18 13.66 L5 9.38 L1.82 6.39 L6.15 5.85 Z");
pub const STAR_ON: Icon = Icon("F M8 1.9 L9.85 5.85 L14.18 6.39 L11 9.38 L11.82 13.66 L8 11.55 L4.18 13.66 L5 9.38 L1.82 6.39 L6.15 5.85 Z");
pub const SHIELD: Icon = Icon("M8 1.75 L13.25 3.75 L13.25 7.75 C13.25 11 11 13.2 8 14.25 C5 13.2 2.75 11 2.75 7.75 L2.75 3.75 Z");
pub const SHIELD_ON: Icon = Icon("F M8 1.75 L13.25 3.75 L13.25 7.75 C13.25 11 11 13.2 8 14.25 C5 13.2 2.75 11 2.75 7.75 L2.75 3.75 Z");
pub const PUZZLE: Icon = Icon("M2 5.75 L4.6 5.75 A3.85 1.5 4.5 4.5 135 270 L10 5.75 L10 8.4 A9.75 7.65 4.5 4.5 225 270 L10 14 L2 14 Z");
pub const SPEAKER: Icon = Icon("M2.25 6 L4.75 6 L8 3 L8 13 L4.75 10 L2.25 10 Z M10.6 6 A5.25 5.25 5.5 5.5 -45 90 M12.4 4 A2.35 2.35 11.3 11.3 -45 90");
pub const MUTED: Icon = Icon("M2.25 6 L4.75 6 L8 3 L8 13 L4.75 10 L2.25 10 Z M10.75 6.25 L14.25 9.75 M14.25 6.25 L10.75 9.75");
pub const HOME: Icon = Icon("M2 7.75 L8 2.25 L14 7.75 M3.75 6.25 L3.75 13.5 L12.25 13.5 L12.25 6.25 M6.5 13.5 L6.5 9.75 L9.5 9.75 L9.5 13.5");
pub const WARNING: Icon = Icon("M8 2.25 L14.5 13.5 L1.5 13.5 Z M8 6.5 L8 9.25 M8 11.35 L8 11.4");
pub const DOWNLOAD: Icon = Icon("M8 2.25 L8 10.25 M4.5 6.75 L8 10.25 L11.5 6.75 M2.75 13.5 L13.25 13.5");
pub const FOLDER: Icon = Icon("M1.75 3.25 L6 3.25 L7.75 5.25 L14.25 5.25 L14.25 13 L1.75 13 Z");
pub const HELP: Icon = Icon("M14.25 8 A1.75 1.75 12.5 12.5 0 360 M6 6.4 C6 5.2 6.9 4.5 8 4.5 C9.1 4.5 10 5.2 10 6.3 C10 7.7 8 7.8 8 9.25 M8 11.4 L8 11.45");
pub const NOTE: Icon = Icon("M2.75 2.25 L13.25 2.25 L13.25 9.75 L9.25 13.75 L2.75 13.75 Z M13.25 9.75 L9.25 9.75 L9.25 13.75 M5.5 5.5 L10.5 5.5");
pub const WINDOW: Icon = Icon("M2 3 L14 3 L14 13 L2 13 Z M2 6 L14 6");
pub const CLOCK: Icon = Icon("M14.25 8 A1.75 1.75 12.5 12.5 0 360 M8 4.5 L8 8 L10.5 9.5");
pub const EYE: Icon = Icon("M1.75 8 C3.25 5.1 5.5 3.75 8 3.75 C10.5 3.75 12.75 5.1 14.25 8 C12.75 10.9 10.5 12.25 8 12.25 C5.5 12.25 3.25 10.9 1.75 8 Z A6 6 4 4 0 360");
pub const EYE_OFF: Icon = Icon("M1.75 8 C3.25 5.1 5.5 3.75 8 3.75 C10.5 3.75 12.75 5.1 14.25 8 C12.75 10.9 10.5 12.25 8 12.25 C5.5 12.25 3.25 10.9 1.75 8 Z M3 13.5 L13 2.5");
pub const MOON: Icon = Icon("M13.75 9.25 C12.9 9.7 12 9.9 11 9.9 C8.2 9.9 6.1 7.8 6.1 5 C6.1 4 6.3 3.1 6.75 2.25 C4 3 2.25 5.3 2.25 8 C2.25 11.3 4.7 13.75 8 13.75 C10.7 13.75 13 12 13.75 9.25 Z");
pub const MOON_ON: Icon = Icon("F M13.75 9.25 C12.9 9.7 12 9.9 11 9.9 C8.2 9.9 6.1 7.8 6.1 5 C6.1 4 6.3 3.1 6.75 2.25 C4 3 2.25 5.3 2.25 8 C2.25 11.3 4.7 13.75 8 13.75 C10.7 13.75 13 12 13.75 9.25 Z");
pub const SUN: Icon = Icon("A5 5 6 6 0 360 M8 1.5 L8 2.75 M8 13.25 L8 14.5 M1.5 8 L2.75 8 M13.25 8 L14.5 8 M3.4 3.4 L4.3 4.3 M11.7 11.7 L12.6 12.6 M3.4 12.6 L4.3 11.7 M11.7 4.3 L12.6 3.4");
pub const DOTS: Icon = Icon("M3.5 8 L3.5 8.05 M8 8 L8 8.05 M12.5 8 L12.5 8.05");
pub const SLIDERS: Icon = Icon("M2.25 5 L5 5 M8.5 5 L13.75 5 A5 3.25 3.5 3.5 0 360 M2.25 11 L7.5 11 M11 11 L13.75 11 A7.5 9.25 3.5 3.5 0 360");
pub const READER: Icon = Icon("M8 4 L8 13.25 M8 4 C6.5 2.9 4.5 2.6 2 2.75 L2 12 C4.5 11.85 6.5 12.15 8 13.25 C9.5 12.15 11.5 11.85 14 12 L14 2.75 C11.5 2.6 9.5 2.9 8 4");
pub const TRANSLATE: Icon = Icon("M1.75 3.75 L8.75 3.75 M5.25 2 L5.25 3.75 M7.25 3.75 C6.5 6.5 4.5 8.5 2 9.5 M3.5 5.75 C4.25 7.25 5.75 8.6 7.5 9.25 M7.75 14 L11 6.5 L14.25 14 M8.9 11.5 L13.1 11.5");
pub const FILE: Icon = Icon("M3.75 1.75 L9 1.75 L12.25 5 L12.25 14.25 L3.75 14.25 Z M9 1.75 L9 5 L12.25 5");

/// Kinds of files.
pub const PAPER: Icon = Icon("M3.75 1.75 L9 1.75 L12.25 5 L12.25 14.25 L3.75 14.25 Z M9 1.75 L9 5 L12.25 5 M6 8 L10 8 M6 11 L10 11");
pub const ARCHIVE: Icon = Icon("M2 2.75 L14 2.75 L14 6 L2 6 Z M3 6 L3 13.5 L13 13.5 L13 6 M6.5 8.75 L9.5 8.75");
pub const MUSIC: Icon = Icon("M5.75 12 L5.75 3.25 L13 2 L13 10.75 M5.75 12 A1.75 10 4 4 0 360 M13 10.75 A9 8.75 4 4 0 360");
pub const TABLE: Icon = Icon("M2 3 L14 3 L14 13 L2 13 Z M2 6.35 L14 6.35 M2 9.7 L14 9.7 M6.5 3 L6.5 13");

/// A tab with a plus sign, for menus.
pub const NEW_TAB: Icon = Icon("M2.5 2.5 L13.5 2.5 L13.5 13.5 L2.5 13.5 Z M8 5.25 L8 10.75 M5.25 8 L10.75 8");
pub const NEW_WINDOW: Icon = Icon("M2 2.75 L14 2.75 L14 13.25 L2 13.25 Z M2 5.5 L14 5.5 M8 7.25 L8 11.5 M5.9 9.4 L10.1 9.4");
pub const UNDO: Icon = Icon("M5.5 2.75 L2.5 5.75 L5.5 8.75 M2.5 5.75 L9.75 5.75 C12 5.75 13.5 7.25 13.5 9.4 C13.5 11.5 12 13 9.75 13 L6 13");
pub const REDO: Icon = Icon("M10.5 2.75 L13.5 5.75 L10.5 8.75 M13.5 5.75 L6.25 5.75 C4 5.75 2.5 7.25 2.5 9.4 C2.5 11.5 4 13 6.25 13 L10 13");
pub const TEXT: Icon = Icon("M3.5 5.25 L3.5 3 L12.5 3 L12.5 5.25 M8 3 L8 13 M6 13 L10 13");
pub const SMILE: Icon = Icon("M14.25 8 A1.75 1.75 12.5 12.5 0 360 M5.25 9.5 C6 11.5 10 11.5 10.75 9.5 M5.9 6 L5.9 6.05 M10.1 6 L10.1 6.05");
pub const BOOKMARK: Icon = Icon("M4 2.25 L12 2.25 L12 13.75 L8 10.5 L4 13.75 Z");
pub const TABS: Icon = Icon("M1.75 13.25 L1.75 2.75 L7.25 2.75 L7.25 5.75 L14.25 5.75 L14.25 13.25 Z M7.25 2.75 L12.5 2.75 L12.5 5.75");
pub const LAYERS: Icon = Icon("M8 2 L14 5.25 L8 8.5 L2 5.25 Z M2 8 L8 11.25 L14 8 M2 10.75 L8 14 L14 10.75");
pub const SIDE: Icon = Icon("M2 3 L14 3 L14 13 L2 13 Z M10 3 L10 13");
pub const SPLIT: Icon = Icon("M2 3 L14 3 L14 13 L2 13 Z M8 3 L8 13");
pub const APPS: Icon = Icon("M2.5 2.5 L6.5 2.5 L6.5 6.5 L2.5 6.5 Z M9.5 2.5 L13.5 2.5 L13.5 6.5 L9.5 6.5 Z M2.5 9.5 L6.5 9.5 L6.5 13.5 L2.5 13.5 Z M9.5 9.5 L13.5 9.5 L13.5 13.5 L9.5 13.5 Z");
pub const PERSON: Icon = Icon("A5.25 2.25 5.5 5.5 0 360 M2.5 14 C2.5 11.25 4.9 9.75 8 9.75 C11.1 9.75 13.5 11.25 13.5 14");
pub const PEOPLE: Icon = Icon("A3.4 2.75 5 5 0 360 M1.5 13.5 C1.5 11.1 3.4 9.9 5.9 9.9 C8.4 9.9 10.3 11.1 10.3 13.5 M10.3 2.9 C11.7 3.1 12.7 4 12.7 5.25 C12.7 6.5 11.7 7.4 10.3 7.6 M12 10.2 C13.6 10.7 14.5 11.9 14.5 13.5");
pub const CODE: Icon = Icon("M5.25 4.5 L1.75 8 L5.25 11.5 M10.75 4.5 L14.25 8 L10.75 11.5 M9 3.25 L7 12.75");
pub const SAFE: Icon = Icon("M8 1.75 L13.25 3.75 L13.25 7.75 C13.25 11 11 13.2 8 14.25 C5 13.2 2.75 11 2.75 7.75 L2.75 3.75 Z M5.6 8 L7.3 9.7 L10.4 6.4");
pub const COMMAND: Icon = Icon("M2.75 4 L6.75 8 L2.75 12 M8.25 12.5 L13.5 12.5");
pub const CHECK: Icon = Icon("M3 8.5 L6.5 12 L13 4.5");
pub const NEXT: Icon = Icon("M6 4 L10 8 L6 12");
pub const MINUS: Icon = Icon("M3 8 L13 8");
pub const ZOOM: Icon = Icon("A2.25 2.25 9 9 0 360 M10 10 L13.75 13.75 M6.75 4.75 L6.75 8.75 M4.75 6.75 L8.75 6.75");
pub const FULL: Icon = Icon("M2.75 6 L2.75 2.75 L6 2.75 M10 2.75 L13.25 2.75 L13.25 6 M13.25 10 L13.25 13.25 L10 13.25 M6 13.25 L2.75 13.25 L2.75 10");
pub const PRINTER: Icon = Icon("M4.5 5.5 L4.5 2 L11.5 2 L11.5 5.5 M4.5 11.5 L2 11.5 L2 5.5 L14 5.5 L14 11.5 L11.5 11.5 M4.5 9 L11.5 9 L11.5 14 L4.5 14 Z");
pub const GEAR: Icon = Icon("M6.73 3.42 L6.93 1.74 L9.07 1.74 L9.27 3.42 L10.34 3.87 L11.67 2.81 L13.19 4.33 L12.13 5.66 L12.58 6.73 L14.26 6.93 L14.26 9.07 L12.58 9.27 L12.13 10.34 L13.19 11.67 L11.67 13.19 L10.34 12.13 L9.27 12.58 L9.07 14.26 L6.93 14.26 L6.73 12.58 L5.66 12.13 L4.33 13.19 L2.81 11.67 L3.87 10.34 L3.42 9.27 L1.74 9.07 L1.74 6.93 L3.42 6.73 L3.87 5.66 L2.81 4.33 L4.33 2.81 L5.66 3.87 Z M10 8 A6 6 4 4 0 360");
pub const TRASH: Icon = Icon("M2.5 4.25 L13.5 4.25 M6 4.25 L6 2.25 L10 2.25 L10 4.25 M3.9 4.25 L4.5 13.75 L11.5 13.75 L12.1 4.25 M6.75 6.9 L6.75 11.1 M9.25 6.9 L9.25 11.1");
pub const PIN_ON: Icon = Icon("F M5.5 2.25 L10.5 2.25 L10 6.75 L12.25 9.25 L3.75 9.25 L6 6.75 Z M8 9.25 L8 14");
pub const PIN_OFF: Icon = Icon("M5.5 2.25 L10.5 2.25 L10 6.75 L12.25 9.25 L3.75 9.25 L6 6.75 Z M8 9.25 L8 14 M2.5 2.5 L13.5 13.5");
pub const PIN: Icon = Icon("M5.5 2.25 L10.5 2.25 L10 6.75 L12.25 9.25 L3.75 9.25 L6 6.75 Z M8 9.25 L8 14");
pub const PENCIL: Icon = Icon("M2.75 13.25 L3.5 10 L10.75 2.75 L13.25 5.25 L6 12.5 Z");
pub const COPY: Icon = Icon("M5.5 5.5 L13.5 5.5 L13.5 13.5 L5.5 13.5 Z M10.5 2.5 L2.5 2.5 L2.5 10.5");
pub const CAMERA: Icon = Icon("M2 4.75 L5 4.75 L6.25 2.75 L9.75 2.75 L11 4.75 L14 4.75 L14 13 L2 13 Z M10.5 8.5 A5.5 6 5 5 0 360");
pub const PICTURE: Icon = Icon("M2 3 L14 3 L14 13 L2 13 Z M2 11 L5.5 7.5 L8.5 10.5 L10.5 8.75 L14 11.75 M10.5 6 L10.5 6.05");
pub const PLAY: Icon = Icon("M4.5 2.75 L13 8 L4.5 13.25 Z");
pub const SHARE: Icon = Icon("M8 10 L8 2 M5 4.75 L8 2 L11 4.75 M5 7.25 L3 7.25 L3 14 L13 14 L13 7.25 L11 7.25");
pub const LINK: Icon = Icon("M6.5 9.5 L9.5 6.5 M7.25 4.5 L8.75 3 C9.9 1.9 11.7 1.9 12.9 3.1 C14.1 4.3 14.1 6.1 13 7.25 L11.5 8.75 M8.75 11.5 L7.25 13 C6.1 14.1 4.3 14.1 3.1 12.9 C1.9 11.7 1.9 9.9 3 8.75 L4.5 7.25");
pub const QR: Icon = Icon("M2.25 2.25 L6.5 2.25 L6.5 6.5 L2.25 6.5 Z M9.5 2.25 L13.75 2.25 L13.75 6.5 L9.5 6.5 Z M2.25 9.5 L6.5 9.5 L6.5 13.75 L2.25 13.75 Z M9.75 9.75 L9.75 9.8 M13.5 9.75 L13.5 9.8 M11.6 11.6 L11.6 11.65 M9.75 13.5 L9.75 13.55 M13.5 13.5 L13.5 13.55");
pub const INFO: Icon = Icon("M14.25 8 A1.75 1.75 12.5 12.5 0 360 M8 7.5 L8 11 M8 5 L8 5.05");
pub const BELL: Icon = Icon("M3.25 11.5 L12.75 11.5 C11.75 10.5 11.75 9 11.75 7 C11.75 4.5 10.25 2.75 8 2.75 C5.75 2.75 4.25 4.5 4.25 7 C4.25 9 4.25 10.5 3.25 11.5 Z M6.75 13.75 L9.25 13.75");
pub const WRENCH: Icon = Icon("M13.5 4.5 L11 7 L9 5 L11.5 2.5 C9.5 1.75 7 3 7 5.75 L7 6.5 L2.5 11 C1.5 12 3.9 14.5 5 13.5 L9.5 9 L10.25 9 C13 9 14.25 6.5 13.5 4.5 Z");
pub const OUT: Icon = Icon("M9 2.5 L13.5 2.5 L13.5 7 M13.5 2.5 L7.5 8.5 M11.5 9.5 L11.5 13.5 L2.5 13.5 L2.5 4.5 L6.5 4.5");
pub const GLOBE: Icon = Icon("M14.25 8 A1.75 1.75 12.5 12.5 0 360 M1.75 8 L14.25 8 M8 1.75 C4.75 5 4.75 11 8 14.25 C11.25 11 11.25 5 8 1.75");
pub const SORT: Icon = Icon("M2.5 4 L13.5 4 M2.5 8 L10 8 M2.5 12 L6.5 12");
pub const CHIP: Icon = Icon("M4 4 L12 4 L12 12 L4 12 Z M6.5 1.75 L6.5 4 M9.5 1.75 L9.5 4 M6.5 12 L6.5 14.25 M9.5 12 L9.5 14.25 M1.75 6.5 L4 6.5 M1.75 9.5 L4 9.5 M12 6.5 L14.25 6.5 M12 9.5 L14.25 9.5");
pub const LOCK: Icon = Icon("M3.5 7 L12.5 7 L12.5 13.75 L3.5 13.75 Z M5.25 7 L5.25 5 C5.25 3.25 6.25 2.25 8 2.25 C9.75 2.25 10.75 3.25 10.75 5 L10.75 7");
pub const UP: Icon = Icon("M4 10 L8 6 L12 10");
pub const PASTE: Icon = Icon("M5.5 3.25 L3.25 3.25 L3.25 14 L12.75 14 L12.75 3.25 L10.5 3.25 M5.5 2 L10.5 2 L10.5 4.75 L5.5 4.75 Z");
pub const CUT: Icon = Icon("M4 2.25 L10 10.4 M12 2.25 L6 10.4 M6.75 12 A2.75 10 4 4 0 360 M13.25 12 A9.25 10 4 4 0 360");

/// Each letter with its numbers.
fn parse(icon: &str) -> Vec<(char, Vec<f32>)> {
    let mut out: Vec<(char, Vec<f32>)> = vec![];
    for word in icon.split(' ') {
        let number = word.trim_start_matches(|c: char| c.is_ascii_uppercase());
        out.extend(word.chars().next().filter(char::is_ascii_uppercase).map(|c| (c, vec![])));
        if let (Ok(n), Some(last)) = (number.parse(), out.last_mut()) {
            last.1.push(n);
        }
    }
    out
}

/// Add the lines of `shape` to a path.
pub fn trace(path: *mut GpPath, shape: &str) {
    unsafe {
        let (mut x, mut y) = (0., 0.);
        for (step, n) in &parse(shape) {
            match (step, &n[..]) {
                ('M', &[a, b]) => {
                    GdipStartPathFigure(path);
                    (x, y) = (a, b);
                }
                ('L', &[a, b]) => {
                    GdipAddPathLine(path, x, y, a, b);
                    (x, y) = (a, b);
                }
                ('C', &[a, b, c, d, e, f]) => {
                    GdipAddPathBezier(path, x, y, a, b, c, d, e, f);
                    (x, y) = (e, f);
                }
                ('A', &[a, b, w, h, from, by]) => {
                    GdipAddPathArc(path, a, b, w, h, from, by);
                    let end = (from + by).to_radians();
                    (x, y) = (a + w / 2. * (1. + end.cos()), b + h / 2. * (1. + end.sin()));
                }
                ('Z', _) => drop(GdipClosePathFigure(path)),
                _ => {}
            }
        }
    }
}

impl App {
    /// In the middle of `r`, 16 px wide and with 1.5 px lines at 100% scaling.
    pub fn icon(&self, dc: HDC, icon: Icon, color: u32, r: RECT) {
        self.icon_of(dc, icon, color, r, self.px(16));
    }

    pub fn icon_of(&self, dc: HDC, icon: Icon, color: u32, r: RECT, size: i32) {
        let (left, top) = ((r.left + r.right - size) / 2, (r.top + r.bottom - size) / 2);
        let (mut g, mut path, mut pen, mut brush) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
        unsafe {
            GdipCreateFromHDC(dc, &mut g);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf); // whole numbers are the edges of pixels
            GdipTranslateWorldTransform(g, left as f32, top as f32, MatrixOrderPrepend);
            GdipScaleWorldTransform(g, size as f32 / 16., size as f32 / 16., MatrixOrderPrepend);
            GdipCreatePath(FillModeAlternate, &mut path);
            trace(path, icon.0);
            if icon.0.starts_with('F') {
                GdipCreateSolidFill(0xff000000 | color, &mut brush);
                GdipFillPath(g, brush as _, path);
                GdipDeleteBrush(brush as _);
            }
            // GDI+ draws anything up to 1.5 px as a hairline
            GdipCreatePen1(0xff000000 | color, 1.55, UnitWorld, &mut pen);
            GdipSetPenLineCap197819(pen, LineCapRound, LineCapRound, DashCapRound);
            GdipSetPenLineJoin(pen, LineJoinRound);
            GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
            GdipDeletePath(path);
            GdipDeleteGraphics(g);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_are_well_formed() {
        for icon in [BACK, FORWARD, RELOAD, CLOSE, PLUS, SEARCH, MENU, DOWN, LOADING, STAR, STAR_ON, SHIELD, SHIELD_ON, PUZZLE, SPEAKER, MUTED, HOME, WARNING, DOWNLOAD, FOLDER, HELP, NOTE, CLOCK, EYE, EYE_OFF, MOON, MOON_ON, SUN, DOTS, SLIDERS, FILE,
            NEW_TAB, NEW_WINDOW, UNDO, REDO, TEXT, SMILE, BOOKMARK, TABS, LAYERS, SIDE, SPLIT, APPS, PERSON, PEOPLE, CODE, SAFE, COMMAND, CHECK, NEXT, MINUS, ZOOM, FULL, PRINTER, GEAR, TRASH, PIN, PIN_ON, PIN_OFF, PENCIL, COPY, CAMERA, PICTURE, PLAY, SHARE, LINK, QR, INFO, BELL, WRENCH, OUT, GLOBE, SORT, CHIP, LOCK, UP, PASTE, CUT] {
            for (step, n) in parse(icon.0) {
                let want = match step { 'M' | 'L' => 2, 'C' | 'A' => 6, 'Z' | 'F' => 0, _ => panic!("{step} in {}", icon.0) };
                assert_eq!(n.len(), want, "{step} in {}", icon.0);
                assert!(step == 'A' || n.iter().all(|v| (0.75..=15.25).contains(v)), "{}", icon.0);
            }
        }
    }
}
