//! Smaller helpers around a page: following it for changes, a part of it as a picture or as text, sharing it,
//! which toolbar buttons show, and playing or pausing whatever plays.
use super::{bar::News, menus::Item, *};
use crate::{in_background, system, update::fetch};
use std::cell::Cell;

/// How long after a look at a followed page the next one is.
const EVERY: u64 = 3600;
/// More than this would be a load for the websites and for this PC.
pub(super) const MOST: usize = 50;

thread_local! {
    /// A look at the followed pages is under way.
    static LOOKING: Cell<bool> = const { Cell::new(false) };
    /// The tab that was paused last with "Play or pause".
    static HELD: Cell<u32> = const { Cell::new(0) };
}

/// What a page says, without its code: a number that changes when the words do.
fn words(html: &str) -> u64 {
    let (mut rest, mut hash) = (html, 0xcbf2_9ce4_8422_2325u64);
    let mut add = |t: &str| for w in t.split_whitespace() {
        w.bytes().chain([b' ']).for_each(|b| hash = (hash ^ b as u64).wrapping_mul(0x100_0000_01b3));
    };
    while let Some(i) = rest.find('<') {
        add(&rest[..i]);
        rest = &rest[i..];
        let name: String = rest[1..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        let end = match name.as_str() {
            "script" | "style" | "noscript" | "template" | "svg" | "head" => format!("</{name}"),
            _ if rest.starts_with("<!--") => "-->".into(),
            _ => ">".into(),
        };
        // ASCII only, so the places stay the same
        let at = rest.as_bytes().windows(end.len()).position(|w| w.eq_ignore_ascii_case(end.as_bytes()));
        rest = at.map_or("", |at| &rest[at + if end.starts_with("</") { 0 } else { end.len() }..]);
        if end.starts_with("</") {
            rest = rest.find('>').map_or("", |i| &rest[i + 1..]);
        }
    }
    add(rest);
    hash
}

impl App {
    pub(super) fn ask_deepl(&self) {
        ask(Ask::Text { label: "Your DeepL key, from the API part of your account on deepl.com. Empty to translate on this PC".into(), text: self.store.text("deepl").into(), fits: |t| t.trim().is_empty() || crate::deepl::good_key(t.trim()), rule: "Copy the whole key. A free one ends with :fx", then: Box::new(|t| Ev::SetText("deepl", t)) })
    }

    // ---- following pages ----

    pub(super) fn follow_page(&mut self, url: String, title: String) {
        self.store.again("follow.txt");
        let list = &mut self.store.followed;
        if list.iter().any(|e| e.url == url) {
            list.retain(|e| e.url != url);
            self.say("You no longer follow this page.".into());
        } else if list.len() >= MOST {
            return self.say(format!("You follow {MOST} pages already. Stop following one first."));
        } else {
            list.push(Entry::new(url, title));
            self.say("You will hear when the words on this page change. Aqualite looks once an hour.".into());
        }
        self.store.save("follow.txt", &self.store.followed);
        self.look_at_followed();
    }

    pub(super) fn follow_items(&self) -> Vec<Item> {
        let mut m = vec![self.cmd(Action::Follow)];
        if !self.store.followed.is_empty() {
            m.push(Item::Line);
            m.extend(self.store.followed.iter().map(|e| Item::Do(Ev::OpenAt(e.url.clone(), How::Tab), menus::clip(if e.title.is_empty() { &e.url } else { &e.title }))));
        }
        m
    }

    /// Fetch those that weren't looked at for an hour, without the user's cookies.
    pub(super) fn look_at_followed(&self) {
        let due: Vec<String> = self.store.followed.iter().filter(|e| e.time + EVERY <= now()).map(|e| e.url.clone()).collect();
        if self.store.private || due.is_empty() || LOOKING.replace(true) {
            return;
        }
        in_background(self.hwnd, move || Some(News::Followed(due.into_iter().map(|u| {
            let page = fetch(&u, 20).map(|b| words(&String::from_utf8_lossy(&b)));
            (u, page)
        }).collect())));
    }

    pub(super) fn followed(&mut self, found: Vec<(String, Option<u64>)>) {
        LOOKING.set(false);
        let mut new = vec![];
        for (url, page) in found {
            let Some(e) = self.store.followed.iter_mut().find(|e| e.url == url) else { continue };
            e.time = now();
            if let Some(page) = page.map(|p| format!("{p:016x}")) {
                let old = std::mem::replace(&mut e.place, page);
                if !old.is_empty() && old != e.place {
                    new.push(e.clone());
                }
            }
        }
        self.store.save("follow.txt", &self.store.followed);
        if let [e, more @ ..] = &new[..] {
            let name = menus::clip(if e.title.is_empty() { &e.url } else { &e.title });
            let text = if more.is_empty() { format!("{name} has changed.") } else { format!("{name} and {} have changed.", many(more.len(), "other page")) };
            self.say_with(text, "Open", Ev::OpenPages(new, String::new()));
        }
    }

    // ---- a part of the page ----

    /// The user drew a box: save it as a picture, or read the words in it.
    pub(super) fn part_drawn(&mut self, read: bool, v: &serde_json::Value) {
        let at: Vec<f64> = v.as_array().into_iter().flatten().filter_map(|n| n.as_f64()).filter(|n| n.is_finite()).collect();
        let [x, y, w, h] = at[..] else { return };
        if w < 4. || h < 4. {
            return;
        }
        let to = if read { None } else { self.picture_file() };
        if let Some(p) = self.front().and_then(|t| t.page()).filter(|_| read || to.is_some()) {
            p.shot_part([x, y, w.min(8000.), h.min(8000.)], to);
        }
    }

    pub(super) fn picture_file(&self) -> Option<PathBuf> {
        self.free_name(&system::folder(&FOLDERID_Pictures).map(|f| f.join("Screenshots")), self.tabs[self.active].label(), "png")
    }

    pub(super) fn read_picture(&self, png: Vec<u8>) {
        in_background(self.hwnd, move || Some(News::Read(system::read_words(&png))));
    }

    pub(super) fn words_read(&mut self, text: Option<String>) {
        match text {
            None => self.say("Windows can't read text here. Add a language with text recognition in the Windows settings.".into()),
            Some(t) if t.trim().is_empty() => self.say("No text found there.".into()),
            Some(t) => self.handle(Ev::Copy(t, "Text copied")),
        }
    }

    pub(super) fn wallpaper(&self, url: String) {
        let file = self.dir.join("wallpaper.img");
        in_background(self.hwnd, move || {
            let ok = fetch(&url, 60).is_some_and(|b| std::fs::write(&file, b).is_ok()) && system::set_wallpaper(&file);
            let _ = std::fs::remove_file(&file); // Windows made its own copy
            Some(News::Say(if ok { "This is your desktop background now." } else { "Windows could not use this picture." }))
        });
    }

    // ---- the toolbar ----

    /// Whether the user wants this button.
    pub(super) fn wants(&self, part: Part) -> bool {
        let gone = self.store.text("hidden");
        gone.is_empty() || part_name(part).is_none_or(|n| !gone.split(' ').any(|w| w == n.0))
    }

    pub(super) fn hide_button(&mut self, name: &str) {
        let old = self.store.text("hidden").to_string();
        self.store.set_text("hidden", &format!("{old} {name}"));
        self.layout();
        self.say_with("Button hidden.".into(), "Undo", Ev::SetText("hidden", old));
    }

    /// Under the menu of a button.
    pub(super) fn hide_items(&self, part: Part) -> Vec<Item> {
        let Some((name, text)) = part_name(part) else { return vec![] };
        let mut m = vec![Item::Line, Item::Do(Ev::HideButton(name), format!("Hide the {text} button"))];
        if !self.store.text("hidden").is_empty() {
            m.push(self.cmd(Action::ShowButtons));
        }
        m
    }

    // ---- playing ----

    /// Pause the tab that plays, or go on with the one that was paused.
    pub(super) fn play_pause(&mut self) {
        let plays = |t: &&Tab| t.sound.playing && t.page().is_some();
        let front = self.front().map(|t| t.id);
        let id = self.tabs.iter().filter(plays).min_by_key(|t| Some(t.id) != front).map(|t| t.id)
            .or(Some(HELD.get()).filter(|id| self.is_live(*id))).or(front);
        let Some(t) = id.and_then(|id| self.tab(id)) else { return };
        HELD.set(t.id);
        if let Some(p) = t.page() {
            p.ask(t.id, Tool::Play, &tools::play_pause());
        }
    }
}

/// How a button that can be hidden is kept, and what it is called.
fn part_name(part: Part) -> Option<(&'static str, &'static str)> {
    Some(match part {
        Part::Star => ("star", "bookmark"),
        Part::Sound => ("sound", "volume"),
        Part::Shield => ("shield", "shield"),
        Part::Downloads => ("downloads", "downloads"),
        Part::Extensions => ("extensions", "extensions"),
        Part::Reader => ("reader", "reader"),
        Part::Copy => ("copy", "copy"),
        Part::Dark => ("dark", "moon"),
        Part::Translate => ("translate", "translate"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_words_count() {
        let a = "<html><head><title>x1</title></head><body class=a><script>var t=1</script><p>Price:  <b>10</b> €</p><!-- 1 > 2 --></body>";
        let b = "<html><head><title>x2</title></head><body class=b><SCRIPT>var t=2</SCRIPT>\n<p id=z>Price: <b>10</b>\n€</p><!-- 3 --></body>";
        assert_eq!(words(a), words(b));
        assert_ne!(words(a), words(&b.replace("10", "11")));
        assert_eq!(words("a <script>never ends"), words("a"));
        assert_eq!(words("ä <"), words("ä"));
    }
}
