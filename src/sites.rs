//! What the user chose for single sites, apart from ad blocking. One line for each: `site<TAB>word word`.
use crate::store::{host, read_file, save_file, unread};
use std::{cell::RefCell, collections::{BTreeMap, BTreeSet}, path::{Path, PathBuf}};

/// May open windows nobody clicked for.
pub const POPUPS: &str = "popups";
/// Is never paused or unloaded.
pub const AWAKE: &str = "awake";
pub const NO_SCRIPTS: &str = "noscripts";
pub const MUTED: &str = "muted";
/// Its cookies stay when the others are deleted.
pub const STAY: &str = "stay";
/// Loads without pictures.
pub const NO_PICTURES: &str = "nopictures";
/// Articles open in reader view.
pub const READER: &str = "reader";
/// Gets the pages it makes for phones.
pub const PHONE: &str = "phone";
/// Is told that this is Chrome.
pub const CHROME: &str = "chrome";
/// Everything it kept goes when its last tab closes.
pub const FORGET: &str = "forget";
/// Has no secure address, and the user was told.
pub const HTTP: &str = "http";

#[derive(Default)]
pub struct Sites {
    file: Option<PathBuf>,
    list: BTreeMap<String, BTreeSet<String>>,
}

thread_local!(static SITES: RefCell<Sites> = RefCell::default());

/// The WebView2 event handlers call in here; nothing inside may call back into WebView2.
pub fn with<R>(f: impl FnOnce(&mut Sites) -> R) -> R {
    SITES.with_borrow_mut(f)
}

impl Sites {
    /// A private window reads the choices, but must not write down where the user has been.
    pub fn init(&mut self, dir: &Path, private: bool) {
        let file = dir.join("sites.txt");
        self.load(&file);
        self.file = (!private).then_some(file);
    }

    fn load(&mut self, file: &Path) {
        self.list = read_file(file).unwrap_or_default().lines().filter_map(|l| l.split_once('\t'))
            .map(|(h, words)| (h.into(), words.split(' ').filter(|w| !w.is_empty()).map(Into::into).collect())).collect();
    }

    /// `at` is an address or just the site.
    fn key(at: &str) -> &str {
        // "about:blank" and the like are no site
        if at.contains("://") { host(at) } else if at.contains(':') && !at.starts_with('[') { "" } else { at }
    }

    pub fn has(&self, at: &str, word: &str) -> bool {
        self.list.get(Self::key(at)).is_some_and(|w| w.contains(word))
    }

    pub fn set(&mut self, at: &str, word: &str, on: bool) {
        let key = Self::key(at);
        if key.is_empty() {
            return;
        }
        if let Some(file) = self.file.clone().filter(|f| unread(f)) {
            self.load(&file);
        }
        let words = self.list.entry(key.into()).or_default();
        if on { words.insert(word.into()) } else { words.remove(word) };
        self.list.retain(|_, w| !w.is_empty());
        self.save();
    }

    /// Add the choices of a backup. `word` tells what one is called here, if it can be used. Of those that
    /// `single` is true for, a site has one, and that it has here stays.
    pub fn add(&mut self, from: &Path, word: impl Fn(&str) -> Option<&str>, single: impl Fn(&str) -> bool) {
        if let Some(file) = self.file.clone().filter(|f| unread(f)) {
            self.load(&file);
        }
        let mut other = Self::default();
        other.init(from, true);
        for (site, words) in other.list {
            let mine = self.list.entry(site).or_default();
            for w in &words {
                if !(single(w) && mine.iter().any(|m| single(m))) {
                    mine.extend(word(w).map(Into::into));
                }
            }
        }
        self.list.retain(|_, w| !w.is_empty());
        self.save();
    }

    /// Every site with this choice.
    pub fn all(&self, word: &str) -> Vec<String> {
        self.list.iter().filter(|(_, w)| w.contains(word)).map(|(h, _)| h.clone()).collect()
    }

    fn save(&self) {
        if let Some(file) = &self.file {
            let text: String = self.list.iter().map(|(h, w)| format!("{h}\t{}\n", w.iter().map(String::as_str).collect::<Vec<_>>().join(" "))).collect();
            save_file(file, &text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_file_that_cannot_be_read() {
        let dir = std::env::temp_dir().join(format!("aqualite-sites-held-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (file, mut s) = (dir.join("sites.txt"), Sites::default());
        fs::write(&file, "a.com\tpopups\n").unwrap();
        let hold = crate::store::held(&file);
        s.init(&dir, false);
        s.set("b.com", STAY, true);
        drop(hold);
        assert_eq!(fs::read_to_string(&file).unwrap(), "a.com\tpopups\n");
        s.set("b.com", STAY, true);
        assert_eq!(fs::read_to_string(&file).unwrap(), "a.com\tpopups\nb.com\tstay\n");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn choices_are_kept() {
        let dir = std::env::temp_dir().join(format!("aqualite-sites-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut s = Sites::default();
        s.init(&dir, false);
        s.set("https://a.com/x", POPUPS, true);
        s.set("a.com", AWAKE, true);
        s.set("https://b.com/", STAY, true);
        s.set("b.com", STAY, false);
        s.set("about:blank", STAY, true);
        let mut p = Sites::default();
        p.init(&dir, true);
        assert!(p.has("https://a.com/y", POPUPS) && p.has("a.com", AWAKE) && !p.has("b.com", STAY));
        assert_eq!(p.all(AWAKE), ["a.com"]);
        p.set("secret.com", MUTED, true);
        assert!(p.has("secret.com", MUTED) && !fs::read_to_string(dir.join("sites.txt")).unwrap().contains("secret"));
        [POPUPS, AWAKE].into_iter().for_each(|w| s.set("a.com", w, false));
        assert_eq!(fs::read_to_string(dir.join("sites.txt")).unwrap(), "");
        fs::remove_dir_all(dir).unwrap();
    }
}
