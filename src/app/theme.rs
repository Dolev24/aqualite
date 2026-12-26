//! The colours of the window and of our own pages.
use super::draw::mix;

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

/// A colour of the theme that the user can choose.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Colour { Back, Tabs, Text, Accent }

impl Colour {
    pub const ALL: [Self; 4] = [Self::Back, Self::Tabs, Self::Text, Self::Accent];

    /// Its name in settings.txt; never change one.
    pub fn key(self) -> &'static str {
        ["owncolour", "owntabs", "owntext", "ownaccent"][self as usize]
    }

    pub fn name(self) -> &'static str {
        ["Background colour", "Colour behind the tabs", "Text colour", "Accent colour"][self as usize]
    }

    /// What is on the screen, which has to be readable and so can differ from what was chosen.
    pub fn of(self, t: &Theme) -> u32 {
        [t.bar, t.strip, t.text, t.accent_text][self as usize]
    }
}

/// "#1a2b3c", with or without the "#".
pub fn read_colour(s: &str) -> Option<u32> {
    let s = s.trim().trim_start_matches('#');
    (s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit())).then(|| u32::from_str_radix(s, 16).ok()).flatten()
}

/// Hue, saturation and brightness, each 0 to 1.
pub fn hsv(c: u32) -> [f32; 3] {
    let [r, g, b] = [16, 8, 0].map(|at| (c >> at & 0xff) as f32 / 255.);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let d = most - least;
    let hue = match () { _ if d == 0. => 0., _ if most == r => (g - b) / d, _ if most == g => (b - r) / d + 2., _ => (r - g) / d + 4. };
    [(hue / 6.).rem_euclid(1.), if most == 0. { 0. } else { d / most }, most]
}

pub fn from_hsv([h, s, v]: [f32; 3]) -> u32 {
    [5., 3., 1.].into_iter().fold(0, |all, n| {
        let k = (n + h * 6.) % 6.;
        all << 8 | ((v - v * s * k.min(4. - k).clamp(0., 1.)) * 255.).round() as u32
    })
}

/// The accent choice that is the user's own colour: after the hues and "Like Windows".
pub const OWN_ACCENT: usize = HUES.len() + 2;

/// `c`, moved towards `to` until it is `good`. `to` itself has to be.
fn until(c: u32, to: u32, good: impl Fn(u32) -> bool) -> u32 {
    (0..=20).map(|part| mix(c, to, part as f32 / 20.)).find(|c| good(*c)).unwrap_or(to)
}

/// `theme` 0 is the dark one, `AS_WINDOWS` follows Windows, otherwise it is a place in `THEMES` plus one. `accent` 0 is the theme's own, the one
/// after `HUES` is `system`, the colour chosen in Windows, and `OWN_ACCENT` the user's. `own` has the user's colours, in the order of `Colour`.
/// All are made lighter or darker until text can be read, except while Windows itself asks for `contrast`: that comes first.
pub fn look(theme: usize, accent: usize, light: bool, contrast: bool, system: u32, own: [Option<u32>; 4]) -> Theme {
    let first = if contrast { 11 } else if light && theme == AS_WINDOWS { 6 } else { 0 };
    let mut t = THEMES[theme.checked_sub(1).filter(|i| *i < THEMES.len()).unwrap_or(first)];
    let [back, tabs, text, own_accent] = if contrast { [None; 4] } else { own };
    let changed = back.or(tabs).or(text).is_some();
    if let Some(c) = back {
        t.recolour(c);
    }
    let (ink, away) = if t.dark { (0xffffff, 0) } else { (0, 0xffffff) };
    if let Some(c) = tabs {
        t.strip = until(c, away, |c| contrast_of(ink, c) >= 5.);
    }
    if let Some(c) = text {
        t.text = c;
    }
    if changed {
        let all = [t.strip, t.private, t.bar, t.page, t.field, t.hover, t.card, t.control];
        let clear = |c: u32, on: &[u32], least| until(c, ink, |c| on.iter().all(|b| contrast_of(c, *b) >= least));
        t.text = clear(t.text, &all, 4.5);
        if back.or(text).is_some() {
            (t.dim, t.off) = (mix(t.text, t.bar, 0.3), mix(t.text, t.bar, 0.5));
        }
        t.dim = clear(t.dim, &all[..7], 4.5);
        t.off = clear(t.off, &all[..3], 3.);
    }
    let wanted = match accent {
        0 => changed.then_some(t.accent_text),
        OWN_ACCENT => own_accent.or(changed.then_some(t.accent_text)),
        i if i <= HUES.len() => Some(t.hue(i - 1)),
        _ => Some(system),
    };
    if let Some(c) = wanted {
        t.accent = until(c, ink, |c| [t.bar, t.page, t.field, t.card].iter().all(|b| contrast_of(c, *b) >= 4.5) && [t.strip, t.private, t.hover].iter().all(|b| contrast_of(c, *b) >= 3.));
        t.accent_text = t.accent;
    }
    t
}

impl Theme {
    /// Everything that is behind something, made from one colour.
    fn recolour(&mut self, c: u32) {
        let was = std::mem::replace(&mut self.dark, contrast_of(0xffffff, c) >= contrast_of(0, c));
        let (ink, away) = if self.dark { (0xffffff, 0) } else { (0, 0xffffff) };
        let bar = until(c, away, |c| contrast_of(ink, c) >= 5.5);
        // towards the text while that leaves enough contrast, else the other way
        let step = |part| Some(mix(bar, ink, part)).filter(|c| contrast_of(ink, *c) >= 5.).unwrap_or_else(|| mix(bar, away, part));
        self.bar = bar;
        (self.hover, self.control) = (step(0.07), step(0.12));
        (self.strip, self.page, self.card) = if self.dark { (mix(bar, 0, 0.5), mix(bar, 0, 0.33), mix(bar, 0, 0.04)) } else { (step(0.11), step(0.03), mix(bar, 0xffffff, 0.5)) };
        self.field = self.page;
        self.text = mix(ink, bar, 0.06);
        let usual = THEMES[if self.dark { 0 } else { 6 }];
        self.private = usual.private;
        if self.dark != was {
            self.accent_text = usual.accent_text; // the old one was made for the other side
        }
    }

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
        (if self.dark { [11, 19, 28] } else { [5, 9, 13] }).map(|most| (0..=most).rev().map(mix).find(|c| contrast_of(self.dim, *c).min(contrast_of(self.text, *c)) >= 4.5).unwrap_or(self.page))
    }

    /// A button under the mouse on something in the colour `back`, `down` while it is pressed: its colour and the one of its icon.
    pub fn button(&self, back: u32, down: bool) -> (u32, u32) {
        if self.plain() {
            return (if down { self.accent } else { self.text }, self.bar);
        }
        // towards the text until it stands out
        let fill = until(back, self.text, |c| contrast_of(c, back) >= if down { 1.5 } else { 1.25 });
        (fill, until(self.text, if self.dark { 0xffffff } else { 0 }, |c| contrast_of(c, fill) >= 3.))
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
        let name = |theme, light, contrast| look(theme, 0, light, contrast, 0, [None; 4]).name;
        assert_eq!([name(0, true, false), name(0, true, true), name(7, false, false)], ["Dark", "High contrast", "Light"]);
        assert_eq!([name(AS_WINDOWS, true, false), name(AS_WINDOWS, false, false)], ["Light", "Dark"]);
    }

    fn check_all(t: Theme, from: &str) {
        let check = |front: u32, backs: &[u32], least: f64| for b in backs {
            assert!(contrast_of(front, *b) >= least, "{from}: {front:06x} on {b:06x}");
        };
        check(t.text, &[t.strip, t.private, t.bar, t.page, t.field, t.hover, t.card, t.control], 4.5);
        check(t.dim, &[t.strip, t.private, t.bar, t.page, t.field, t.hover, t.card], 4.5);
        check(t.accent_text, &[t.bar, t.page, t.field, t.card], 4.5);
        check(t.text, &t.water(), 4.5);
        check(t.dim, &t.water(), 4.5);
        check(t.accent_text, &[t.strip, t.private, t.hover], 3.);
        check(t.accent, &[t.bar, t.card, t.hover], 3.);
        check(t.off, &[t.strip, t.bar], 3.);
        for back in [t.bar, t.hover] {
            let [(up, icon), (down, pressed)] = [t.button(back, false), t.button(back, true)];
            check(icon, &[up], 3.);
            check(pressed, &[down], 3.);
            check(up, &[back], 1.25);
            check(down, &[back], 1.5);
        }
    }

    #[test]
    fn every_theme_has_enough_contrast() {
        for t in 1..=THEMES.len() {
            for (a, system) in (0..=HUES.len()).map(|a| (a, 0)).chain([0x0078d4, 0xffffff, 0, 0xffb900, 0x767676].map(|c| (HUES.len() + 1, c))) {
                let t = look(t, a, false, false, system, [None; 4]);
                check_all(t, t.name);
            }
        }
    }

    #[test]
    fn own_colours_can_always_be_read() {
        let mut some = vec![None];
        some.extend([0, 0xffffff, 0x767676, 0xff0000, 0x00ff00, 0x0000ff, 0xc06030, 0xf4e8d0].map(Some));
        for theme in [1, 7, 12] {
            for back in &some {
                for tabs in &some {
                    for text in &some {
                        for accent in &some {
                            let own = [*back, *tabs, *text, *accent];
                            check_all(look(theme, OWN_ACCENT, false, false, 0, own), &format!("{theme} {own:06x?}"));
                        }
                    }
                }
            }
        }
        // a colour that is fine stays as it is, and Windows' own high contrast comes first
        let t = look(0, OWN_ACCENT, false, false, 0, [Some(0x1d2b53), Some(0x101830), Some(0xffe8c0), Some(0xffb040)]);
        assert_eq!(Colour::ALL.map(|c| c.of(&t)), [0x1d2b53, 0x101830, 0xffe8c0, 0xffb040]);
        assert_eq!(look(0, 0, false, true, 0, [Some(0x1d2b53); 4]).bar, THEMES[11].bar);
    }

    #[test]
    fn colours_there_and_back() {
        for c in [0, 0xffffff, 0x1d2b53, 0xff0000, 0x00ff00, 0x0000ff, 0x123456, 0xfedcba, 0x808080, 0xff00ff] {
            assert_eq!(from_hsv(hsv(c)), c, "{c:06x}");
        }
        assert_eq!([read_colour(" #1A2b3c "), read_colour("1a2b3c"), read_colour("#12345"), read_colour("red"), read_colour("+12345")], [Some(0x1a2b3c), Some(0x1a2b3c), None, None, None]);
    }
}
