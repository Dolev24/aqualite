//! The colours of the window and of our own pages.

/// 0xRRGGBB everywhere. The order is what the settings file stores, so new themes go at the end.
#[derive(Clone, Copy)]
pub struct Theme {
    pub name: &'static str,
    pub dark: bool,
    pub strip: u32,
    /// The toolbar, the active tab and menus.
    pub bar: u32,
    /// Our own pages, a step away from the toolbar.
    pub page: u32,
    pub field: u32,
    pub hover: u32,
    pub text: u32,
    pub dim: u32,
    /// Buttons that can't be used right now.
    pub off: u32,
    /// Behind a group of rows, and tiles.
    pub card: u32,
    /// Buttons inside a row, and hairlines.
    pub control: u32,
    /// Filled things: switches that are on, progress. Never behind text.
    pub accent: u32,
    /// The accent for text, icons, thin lines and focus.
    pub accent_text: u32,
    /// The tab strip of a private window.
    pub private: u32,
}

pub const THEMES: [Theme; 12] = [
    Theme { name: "Dark", dark: true, strip: 0x0e0f12, bar: 0x1d1e22, page: 0x131417, field: 0x131417, hover: 0x2b2d33, text: 0xeff0f3, dim: 0xa0a3ac, off: 0x70737c, card: 0x1c1d21, control: 0x303238, accent: 0x8ab4f8, accent_text: 0x8ab4f8, private: 0x2a1f42 },
    Theme { name: "Navy", dark: true, strip: 0x0c1018, bar: 0x1a2030, page: 0x111621, field: 0x111621, hover: 0x283044, text: 0xecf0f7, dim: 0x9fa8ba, off: 0x6c7689, card: 0x1a2130, control: 0x2e374c, accent: 0x8ab4ff, accent_text: 0x8ab4ff, private: 0x2a1f42 },
    Theme { name: "Forest", dark: true, strip: 0x0c100e, bar: 0x1a211d, page: 0x111613, field: 0x111613, hover: 0x28322c, text: 0xecf1ee, dim: 0x9daaa2, off: 0x6d7971, card: 0x1a201d, control: 0x2f3a34, accent: 0x86d3a6, accent_text: 0x86d3a6, private: 0x2a1f42 },
    Theme { name: "Plum", dark: true, strip: 0x110e14, bar: 0x211d27, page: 0x17141b, field: 0x17141b, hover: 0x312b3a, text: 0xf1edf5, dim: 0xaaa2b4, off: 0x7a7284, card: 0x201c25, control: 0x383142, accent: 0xcbb0ff, accent_text: 0xcbb0ff, private: 0x2a1f42 },
    Theme { name: "Coffee", dark: true, strip: 0x110f0c, bar: 0x221e1a, page: 0x181512, field: 0x181512, hover: 0x332d27, text: 0xf3efea, dim: 0xb0a89e, off: 0x7f776d, card: 0x211d19, control: 0x3a332c, accent: 0xe0b57e, accent_text: 0xe0b57e, private: 0x2a1f42 },
    Theme { name: "Black", dark: true, strip: 0x000000, bar: 0x141416, page: 0x000000, field: 0x000000, hover: 0x242428, text: 0xeeeef1, dim: 0xa0a0a8, off: 0x6c6c74, card: 0x0e0e10, control: 0x2a2a2f, accent: 0x8ab4f8, accent_text: 0x8ab4f8, private: 0x2a1f42 },
    Theme { name: "Light", dark: false, strip: 0xdfe1e6, bar: 0xffffff, page: 0xf6f7f9, field: 0xeff1f5, hover: 0xe9ebef, text: 0x1f2023, dim: 0x555860, off: 0x7a7d86, card: 0xffffff, control: 0xdcdfe5, accent: 0x1a66d2, accent_text: 0x1a62c9, private: 0xd9c9f2 },
    Theme { name: "Sky", dark: false, strip: 0xd6e2ef, bar: 0xfbfdff, page: 0xf2f6fb, field: 0xecf2f9, hover: 0xe1eaf5, text: 0x1b1f24, dim: 0x4f5965, off: 0x737d89, card: 0xffffff, control: 0xd3dfec, accent: 0x0b62b8, accent_text: 0x0b62b8, private: 0xd5c7f2 },
    Theme { name: "Mint", dark: false, strip: 0xd5e5de, bar: 0xfbfefc, page: 0xf1f7f4, field: 0xebf3ef, hover: 0xdfebe5, text: 0x191f1c, dim: 0x4c5a54, off: 0x6f7d77, card: 0xffffff, control: 0xd0dfd8, accent: 0x087557, accent_text: 0x087557, private: 0xd5c7f2 },
    Theme { name: "Rose", dark: false, strip: 0xecdce1, bar: 0xfffcfd, page: 0xfaf3f5, field: 0xf6edf0, hover: 0xf1e4e8, text: 0x221b1d, dim: 0x605358, off: 0x85777c, card: 0xffffff, control: 0xe4d5da, accent: 0xb52c5c, accent_text: 0xb52c5c, private: 0xd5c7f2 },
    Theme { name: "Sand", dark: false, strip: 0xe6e0d5, bar: 0xfefdfa, page: 0xf8f5ee, field: 0xf3efe7, hover: 0xece6db, text: 0x201d18, dim: 0x5c564b, off: 0x7f786b, card: 0xffffff, control: 0xded7ca, accent: 0x8a5a0b, accent_text: 0x8a5a0b, private: 0xd5c7f2 },
    Theme { name: "High contrast", dark: true, strip: 0x5c5c5c, bar: 0x000000, page: 0x000000, field: 0x333333, hover: 0x404040, text: 0xffffff, dim: 0xe8e8e8, off: 0xb0b0b0, card: 0x262626, control: 0x6b6b6b, accent: 0xffd400, accent_text: 0xffe04a, private: 0x5b2e91 },
];

/// The choice "Same as Windows". Up to 0.5.1 that was 0, and 1 a slate theme: both are the dark one now.
pub const AS_WINDOWS: usize = THEMES.len() + 1;

/// Accent choices and tab group colours: the name, on dark themes, on light themes.
pub const HUES: [(&str, u32, u32); 8] = [
    ("Orange", 0xff9365, 0xb44500),
    ("Yellow", 0xecbd3a, 0x826401),
    ("Green", 0x68cb6e, 0x017a1e),
    ("Teal", 0x51cec7, 0x007571),
    ("Blue", 0x69b4ff, 0x116bb5),
    ("Violet", 0xbea0ff, 0x7551b3),
    ("Pink", 0xff8aba, 0xae316e),
    ("Grey", 0xb9bec6, 0x51555c),
];

/// How light it looks, 0 to 1.
fn lum(c: u32) -> f64 {
    [(16, 0.2126), (8, 0.7152), (0, 0.0722)].iter().map(|(at, part)| {
        let x = (c >> at & 0xff) as f64 / 255.;
        part * if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    }).sum()
}

fn contrast_of(a: u32, b: u32) -> f64 {
    let (x, y) = (lum(a) + 0.05, lum(b) + 0.05);
    x.max(y) / x.min(y)
}

/// `theme` 0 is the dark one, `AS_WINDOWS` follows Windows, otherwise it is a place in `THEMES` plus one. `accent` 0 is the theme's own, the last one
/// `system`, the colour chosen in Windows, made lighter or darker until it can be read.
pub fn look(theme: usize, accent: usize, light: bool, contrast: bool, system: u32) -> Theme {
    let own = if contrast { 11 } else if light && theme == AS_WINDOWS { 6 } else { 0 };
    let mut t = THEMES[theme.checked_sub(1).filter(|i| *i < THEMES.len()).unwrap_or(own)];
    if let Some(i) = accent.checked_sub(1).filter(|i| *i < HUES.len()) {
        t.accent = t.hue(i);
        t.accent_text = t.accent;
    } else if accent == HUES.len() + 1 {
        let clear = |c: u32| [t.bar, t.page, t.field, t.card].iter().all(|b| contrast_of(c, *b) >= 4.5) && [t.strip, t.private, t.hover].iter().all(|b| contrast_of(c, *b) >= 3.);
        let to = if t.dark { 0xff } else { 0 };
        let mix = |part: u32| [16, 8, 0].iter().fold(0, |c, at| c | ((system >> at & 0xff) * (20 - part) + to * part) / 20 << at);
        t.accent = (0..=20).map(mix).find(|c| clear(*c)).unwrap_or(t.accent_text);
        t.accent_text = t.accent;
    }
    t
}

impl Theme {
    /// The three layers of water on the home page, the deepest colour in front: the accent, a little of it on the page.
    pub fn water(&self) -> [u32; 3] {
        let parts = |c: u32| [16, 8, 0].map(|at| c >> at & 0xff);
        let (page, mut to) = (parts(self.page), parts(self.accent));
        if self.dark {
            let grey = to.iter().min().unwrap() * 7 / 10;
            to = to.map(|c| c - grey); // else it is mist
        }
        let mix = |n: u32| (0..3).fold(0, |c, i| c << 8 | (page[i] * (100 - n) + to[i] * n) / 100);
        // less of a light accent, so that text on it can be read
        (if self.dark { [11, 19, 28] } else { [5, 9, 13] }).map(|most| (0..=most).rev().map(mix).find(|c| contrast_of(self.dim, *c) >= 4.5).unwrap_or(self.page))
    }

    /// For who needs strong contrasts: nothing just for looks.
    pub fn plain(&self) -> bool {
        self.name == "High contrast"
    }

    pub fn hue(&self, i: usize) -> u32 {
        let (_, dark, light) = HUES[i % HUES.len()];
        if self.dark { dark } else { light }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_unless_something_else_is_chosen() {
        let name = |theme, light, contrast| look(theme, 0, light, contrast, 0).name;
        assert_eq!([name(0, true, false), name(0, true, true), name(7, false, false)], ["Dark", "High contrast", "Light"]);
        assert_eq!([name(AS_WINDOWS, true, false), name(AS_WINDOWS, false, false)], ["Light", "Dark"]);
    }

    #[test]
    fn every_theme_has_enough_contrast() {
        let check = |name: &str, front: u32, backs: &[u32], least: f64| for b in backs {
            assert!(contrast_of(front, *b) >= least, "{name}: {front:06x} on {b:06x}");
        };
        for t in 1..=THEMES.len() {
            for (a, system) in (0..=HUES.len()).map(|a| (a, 0)).chain([0x0078d4, 0xffffff, 0, 0xffb900, 0x767676].map(|c| (HUES.len() + 1, c))) {
                let t = look(t, a, false, false, system);
                check(t.name, t.text, &[t.strip, t.private, t.bar, t.page, t.field, t.hover, t.card, t.control], 4.5);
                check(t.name, t.dim, &[t.strip, t.private, t.bar, t.page, t.field, t.hover, t.card], 4.5);
                check(t.name, t.accent_text, &[t.bar, t.page, t.field, t.card], 4.5);
                check(t.name, t.text, &t.water(), 4.5);
                check(t.name, t.dim, &t.water(), 4.5);
                check(t.name, t.accent_text, &[t.strip, t.private, t.hover], 3.);
                check(t.name, t.accent, &[t.bar, t.card, t.hover], 3.);
                check(t.name, t.off, &[t.strip, t.bar], 3.);
            }
        }
    }
}
