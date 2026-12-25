//! The selected words in another language, in a small box on the page. See `crate::translate` for where that comes from.
use super::*;
use crate::{in_background, translate::{self, LANGS}};
use serde_json::json;

/// The box that was opened last.
pub(super) struct Translating {
    n: u32,
    tab: u32,
    words: String,
    from: String,
    to: String,
}

impl Translating {
    /// Which words, from what into what: an answer to anything else came too late.
    fn key(&self) -> String {
        format!("{} {} {}", self.n, self.from, self.to)
    }
}

impl App {
    pub(super) fn languages(&self) -> PathBuf {
        self.dir.join("translate")
    }

    pub(super) fn translate_words(&mut self, words: String) {
        let Some(t) = self.front() else { return };
        let (n, tab) = (next_id(), t.id);
        let Some(p) = t.page() else { return };
        p.show_translation(tab, n, &translate::popup(&json!({ "n": n, "note": "Translating..." })));
        self.translating = Some(Translating { n, tab, words, from: String::new(), to: String::new() });
    }

    /// The box is there. `page` is the language the page says it has, `around` the text near the words.
    pub(super) fn translation_shown(&mut self, n: u32, page: String, around: String) {
        let Some(t) = self.translating.as_ref().filter(|t| t.n == n) else { return };
        let (words, to) = (t.words.clone(), translate::target("", self.store.text("translate"), &locale()));
        in_background(self.hwnd, move || Some(News::Language(n, translate::language_of(&words, &around, &page, to).unwrap_or_default())));
    }

    pub(super) fn language_found(&mut self, n: u32, from: &str) {
        let to = translate::target(from, self.store.text("translate"), &locale()).unwrap_or_default();
        let Some(t) = self.translating.as_mut().filter(|t| t.n == n) else { return };
        (t.from, t.to) = (from.into(), to.into());
        self.translate_now();
    }

    /// Other languages, chosen in the box. The page could send this too, so it can only ask for its own open box.
    pub(super) fn translate_as(&mut self, tab: u32, asked: &str) {
        let mut w = asked.split(' ');
        let (n, from, to) = (w.next().and_then(|n| n.parse().ok()), w.next().unwrap_or_default(), w.next().unwrap_or_default());
        if !LANGS.contains(&from) || !LANGS.contains(&to) {
            return;
        }
        let Some(t) = self.translating.as_mut().filter(|t| t.tab == tab && Some(t.n) == n) else { return };
        let other = t.to != to;
        (t.from, t.to) = (from.into(), to.into());
        if other {
            self.store.set_text("translate", to);
        }
        self.translate_now();
    }

    fn translate_now(&mut self) {
        let Some(t) = &self.translating else { return };
        let (dir, key, from, to) = (self.languages(), t.key(), t.from.clone(), t.to.clone());
        if from.is_empty() {
            return self.translation_says("Which language is this? Choose it above.");
        }
        if to.is_empty() || from == to {
            return self.translation_says("These words are in this language already. Choose another one above.");
        }
        if !translate::missing(&dir, &from, &to) {
            return self.run_translation();
        }
        self.translation_says("Downloading this language, only the first time...");
        // one at a time, because a page can ask as often as it likes. `language_here` goes on with the one chosen last
        if std::mem::replace(&mut self.fetching, true) {
            return;
        }
        in_background(self.hwnd, move || Some(News::LanguageHere(key, translate::download(&dir, &from, &to))));
    }

    pub(super) fn language_here(&mut self, key: String, res: std::result::Result<(), &'static str>) {
        self.fetching = false;
        let Some(t) = &self.translating else { return };
        match res {
            _ if t.key() != key => {
                // chosen in the meantime, and waiting: what came may be enough for it
                if !t.from.is_empty() {
                    self.translate_now();
                }
            }
            Ok(()) => self.run_translation(),
            Err(why) => self.translation_says(why),
        }
    }

    /// In the hidden page, which is there only for as long as this takes.
    fn run_translation(&mut self) {
        let Some(t) = &self.translating else { return };
        let dir = self.languages();
        let work = translate::work(&dir, &t.key(), json!([t.words.chars().take(5000).collect::<String>()]), &t.from, &t.to);
        self.translation_says("Translating...");
        translate::lay_out(&dir);
        self.panel_job(Job::Run(Box::new(move |p| p.translate(&dir, &work))));
    }

    /// The hidden page is done, or could not even open.
    pub(super) fn translated(&mut self, answer: &str) {
        self.job_done();
        let v: serde_json::Value = serde_json::from_str(answer).unwrap_or_default();
        let Some(t) = &self.translating else { return };
        if v["key"].as_str().is_some_and(|k| k != t.key()) {
            return;
        }
        match v["texts"][0].as_str() {
            Some(text) => self.change_translation(json!({ "text": text })),
            None => self.translation_says("This could not be translated. Try again."),
        }
    }

    fn translation_says(&mut self, note: &str) {
        self.change_translation(json!({ "note": note }));
    }

    fn change_translation(&mut self, mut what: serde_json::Value) {
        let Some(t) = &self.translating else { return };
        (what["n"], what["from"], what["to"], what["langs"]) = (t.n.into(), t.from.as_str().into(), t.to.as_str().into(), json!(&LANGS[..]));
        let (tab, js) = (t.tab, translate::change(&what));
        if let Some(p) = self.tab(tab).and_then(|t| t.page()) {
            p.run(&js);
        }
    }
}
