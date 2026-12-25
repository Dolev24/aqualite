//! A whole page in another language, in place. `translate/live.js` in the page finds the sentences near what is in view, also
//! those that come later, and a second hidden page translates them on this PC. That one goes when nothing was asked for a while.
use super::{menus::Item, *};
use crate::{in_background, translate::{self, LANGS}};
use serde_json::Value;

/// What a page may ask for at once, in bytes.
pub const MOST: usize = 400_000;
/// The hidden page takes about 200 MB, and is back in half a second.
const IDLE: Duration = Duration::from_secs(15);

/// The translation of the page in a tab.
#[derive(Default)]
pub(super) struct Live {
    /// Another one for each document and each choice of languages: answers to anything else came too late.
    n: u32,
    from: String,
    to: String,
    /// The user said what language the page is in, and knows better than what the text looks like.
    chosen: bool,
    /// Links within this site are translated too.
    site: String,
    /// The page has its script. Not while its language or a download is being waited for.
    on: bool,
    /// It waits for an answer, and may not ask for more.
    busy: bool,
    /// The user has read what is going on.
    told: bool,
    /// Nobody asked: only when the page turns out to be in a language that is always translated.
    pub auto: bool,
}

impl Live {
    /// Translated, or soon. Not on a page of the site that is in the right language already.
    pub fn wanted(&self) -> bool {
        !self.from.is_empty() && !self.to.is_empty() && self.from != self.to
    }
}

/// The hidden page that translates.
pub(super) struct Engine {
    pub id: u32,
    pub view: View,
    waiting: Vec<String>,
    busy: bool,
    fed: bool,
    used: Instant,
}

impl Engine {
    pub fn new() -> Self {
        Self { id: web::PANELS + next_id(), view: View::None, waiting: vec![], busy: false, fed: false, used: Instant::now() }
    }
}

/// The setting with the languages that are translated without being asked, with spaces between them.
const ALWAYS: &str = "always";

fn always(list: &str, lang: &str) -> bool {
    !lang.is_empty() && list.split(' ').any(|l| l == lang)
}

fn site(url: &str) -> &str {
    host(url).trim_start_matches("www.")
}

/// Texts from a page: each is a sentence, or a list of its pieces.
fn read(word: &str) -> Option<(u32, u64, Value)> {
    let mut v: Value = serde_json::from_str(word).ok()?;
    let (n, seq) = (v[0].as_u64()?, v[1].as_u64()?);
    let fits = |t: &Value| t.is_string() || t.as_array().is_some_and(|p| p.iter().all(Value::is_string));
    v[2].as_array().filter(|t| t.iter().all(fits))?;
    Some((n.try_into().ok()?, seq, v[2].take()))
}

impl App {
    fn live_in(&mut self, id: u32, n: u32) -> Option<&mut Live> {
        self.tab(id)?.live.as_mut().filter(|l| l.n == n)
    }

    /// The command: translate this page, or show it as it was.
    pub(super) fn translate_page(&mut self) {
        let Some((id, on)) = self.front().map(|t| (t.id, t.live.as_ref().is_some_and(Live::wanted))) else { return };
        if on { self.live_off(id) } else { self.live_start(id, Live::default()) }
    }

    fn live_start(&mut self, id: u32, how: Live) {
        let Some(t) = self.tab(id) else { return };
        let site = site(&t.url).to_string();
        t.original.take_if(|o| o.0 == site);
        t.live = Some(Live { n: next_id(), site, on: false, busy: false, ..how });
        self.live_ask(id);
        self.layout();
    }

    /// Look whether this page is in a language that is always translated. Not where the user went back to the original.
    pub(super) fn live_auto(&mut self, id: u32) {
        if self.store.text(ALWAYS).is_empty() {
            return;
        }
        let Some(t) = self.tab(id).filter(|t| t.is_site()) else { return };
        match &t.live {
            // it had no text yet
            Some(l) if l.auto => self.live_ask(id),
            None if t.original.as_ref().is_none_or(|o| o.0 != site(&t.url)) => self.live_start(id, Live { auto: true, told: true, ..Live::default() }),
            _ => {}
        }
    }

    /// Ask the page for some of its text, unless its language is known.
    fn live_ask(&mut self, id: u32) {
        let Some(t) = self.tab(id) else { return };
        if let Some((n, from)) = t.live.as_ref().filter(|l| l.chosen).map(|l| (l.n, l.from.clone())) {
            return self.live_language(id, n, &from);
        }
        if let (Some(l), Some(p)) = (&t.live, t.page()) {
            p.ask(id, Tool::Sample, &translate::sample(l.n));
        }
    }

    pub(super) fn live_off(&mut self, id: u32) {
        let Some(t) = self.tab(id) else { return };
        if let Some(l) = t.live.take() {
            t.original = Some((l.site, l.from));
        }
        if let Some(p) = t.page() {
            p.run(translate::BACK);
        }
        self.layout();
    }

    /// Some text of the page came: which language is it?
    pub(super) fn live_sample(&mut self, id: u32, v: &Value) {
        let word = |i: usize| v[i].as_str().unwrap_or_default().to_string();
        let (n, page, text, same) = (v[0].as_u64().unwrap_or(0) as u32, word(1), word(2), word(3));
        let Some(l) = self.live_in(id, n) else { return };
        let (before, to) = (l.from.clone(), Some(l.to.clone()).filter(|t| !t.is_empty()));
        // Back brought a page that is translated already
        if let Some(same) = translate::known(&same) {
            return self.live_language(id, n, same);
        }
        in_background(self.hwnd, move || {
            // a page that makes itself has no text yet
            let from = if text.chars().count() < 40 { translate::known(&before) } else { None };
            Some(News::PageLanguage(id, n, from.or_else(|| translate::language_of(&text, "", &page, to.as_deref())).unwrap_or_default()))
        });
    }

    pub(super) fn live_language(&mut self, id: u32, n: u32, from: &str) {
        let (chosen, windows) = (self.store.text("translate").to_string(), locale());
        let always = always(self.store.text(ALWAYS), from) && translate::target("", &chosen, &windows) != Some(from);
        let Some(l) = self.live_in(id, n).filter(|l| !l.on) else { return };
        if l.auto {
            if from.is_empty() {
                return; // perhaps once it has loaded
            }
            if !always {
                self.tab(id).unwrap().live = None;
                return;
            }
            l.auto = false;
        }
        let first = l.to.is_empty();
        if first {
            l.to = translate::target(from, &chosen, &windows).unwrap_or_default().into();
        }
        l.from = from.into();
        let (to, told) = (l.to.clone(), l.told);
        if from.is_empty() || to.is_empty() || from == to {
            // after a link this only means that there is nothing to do here
            if !told {
                let text = if from.is_empty() { "This page's language could not be told.".into() } else { format!("This page is in {} already.", translate::name(from)) };
                l.to.clear();
                self.say_with(text, "Choose language", Ev::LiveMenu);
            }
            // it may be in another one now
            if let Some(p) = self.tab(id).and_then(|t| t.page()) {
                p.run(translate::BACK);
            }
            return self.layout();
        }
        self.live_run(id, n);
    }

    /// Both languages are known.
    fn live_run(&mut self, id: u32, n: u32) {
        let dir = self.languages();
        let Some(l) = self.live_in(id, n) else { return };
        let (from, to, told) = (l.from.clone(), l.to.clone(), l.told);
        if translate::missing(&dir, &from, &to) {
            self.say(format!("Downloading {}, only the first time...", translate::name(if from == "en" { &to } else { &from })));
            self.layout();
            // one at a time, because a page can load itself again as often as it likes. `live_here` goes on with the others
            if std::mem::replace(&mut self.fetching_page, true) {
                return;
            }
            return in_background(self.hwnd, move || Some(News::PageLanguageHere(id, n, translate::download(&dir, &from, &to))));
        }
        translate::lay_out(&dir);
        l.on = true;
        l.told = true;
        if let Some(p) = self.tab(id).and_then(|t| t.page()) {
            p.run(&translate::live(n, &from, &to));
        }
        if !told {
            self.say_with(format!("Translated from {} to {}.", translate::name(&from), translate::name(&to)), "Show original", Ev::LiveOff(id));
        }
        self.layout();
    }

    pub(super) fn live_here(&mut self, id: u32, n: u32, res: std::result::Result<(), &'static str>) {
        self.fetching_page = false;
        if let Err(why) = res
            && self.live_in(id, n).is_some()
        {
            let url = self.tab(id).map_or(String::new(), |t| t.url.clone());
            self.live_off(id);
            self.say_with(why.into(), "Google Translate", Ev::OpenAt(tools::translate_url(&url, &language()), How::Tab));
        }
        let waiting: Vec<_> = self.tabs.iter().filter_map(|t| t.live.as_ref().filter(|l| l.wanted() && !l.on).map(|l| (t.id, l.n))).collect();
        waiting.into_iter().for_each(|(id, n)| self.live_run(id, n));
    }

    /// A new document in this tab has its text: go on when it is still the same site.
    pub(super) fn live_next(&mut self, id: u32) {
        let Some(t) = self.tab(id) else { return };
        match t.live.take() {
            Some(l) if l.site == site(&t.url) && !l.to.is_empty() => return self.live_start(id, l),
            Some(_) => self.layout(),
            None => {}
        }
        self.live_auto(id);
    }

    /// Back brought a page as it was, perhaps in the other state.
    pub(super) fn live_back(&mut self, id: u32) {
        match self.tab(id) {
            Some(t) if t.live.is_some() => self.live_next(id),
            Some(t) => {
                if let Some(p) = t.page() {
                    p.run(translate::BACK);
                }
                self.live_auto(id);
            }
            None => {}
        }
    }

    /// The tab came from another window, whose hidden page may still have been busy with it.
    pub(super) fn live_moved(&mut self, id: u32) {
        let Some(l) = self.tab(id).and_then(|t| t.live.as_mut()) else { return };
        l.busy = false;
        let (n, on) = (l.n, l.on);
        if !on {
            self.live_ask(id);
        } else if let Some(p) = self.tab(id).and_then(|t| t.page()) {
            p.run(&translate::again(n));
        }
    }

    /// The page wants these texts. It can only ask for its own, in the languages chosen here, and one lot at a time.
    pub(super) fn live_texts(&mut self, id: u32, word: &str) {
        let Some((n, seq, texts)) = read(word) else { return };
        let dir = self.languages();
        let Some(l) = self.live_in(id, n).filter(|l| l.on && !l.busy) else { return };
        l.busy = true;
        let work = translate::work(&dir, &format!("{id} {n} {seq}"), texts, &l.from, &l.to);
        self.engine.waiting.push(work);
        self.engine_next();
    }

    pub(super) fn engine_next(&mut self) {
        let dir = self.languages();
        let e = &mut self.engine;
        if e.busy || e.waiting.is_empty() {
            return;
        }
        match &e.view {
            View::None => {
                e.view = View::Starting(None);
                let id = e.id;
                self.launch(id);
            }
            View::Starting(_) => {}
            View::Live(p) => {
                let work = e.waiting.remove(0);
                e.busy = true;
                // the first one goes along with the files; its answer says that they have loaded
                if std::mem::replace(&mut e.fed, true) { p.run(&format!("work({work})")) } else { p.translate(&dir, &work) }
            }
        }
    }

    /// The hidden page is done with one lot.
    pub(super) fn live_answer(&mut self, answer: &str) {
        let v: Value = serde_json::from_str(answer).unwrap_or_default();
        if !v["texts"].is_array() {
            return self.engine_failed();
        }
        (self.engine.busy, self.engine.used) = (false, Instant::now());
        let key: Vec<u32> = v["key"].as_str().unwrap_or_default().split(' ').filter_map(|w| w.parse().ok()).collect();
        if let [id, n, seq] = key[..]
            && let Some(l) = self.live_in(id, n)
        {
            l.busy = false;
            if let Some(p) = self.tab(id).and_then(|t| t.page()) {
                p.run(&translate::answer(seq, &v["texts"]));
            }
        }
        self.engine_next();
    }

    pub(super) fn engine_failed(&mut self) {
        self.engine_close();
        let ids: Vec<u32> = self.tabs.iter().filter(|t| t.live.as_ref().is_some_and(|l| l.busy)).map(|t| t.id).collect();
        if !ids.is_empty() {
            self.say("This page could not be translated. Try again.".into());
        }
        ids.into_iter().for_each(|id| self.live_off(id));
    }

    pub(super) fn engine_close(&mut self) {
        // with another number, so that nothing of the old one is taken for the next one's
        if let View::Live(p) = std::mem::replace(&mut self.engine, Engine::new()).view {
            p.close();
        }
    }

    pub(super) fn engine_rest(&mut self) {
        let e = &self.engine;
        if matches!(e.view, View::Live(_)) && !e.busy && e.waiting.is_empty() && e.used.elapsed() > IDLE {
            self.engine_close();
        }
    }

    /// A language from the menu: that of the page, or the one to read it in.
    pub(super) fn live_as(&mut self, page: bool, lang: &'static str) {
        let Some(t) = self.front() else { return };
        let id = t.id;
        let (from, to, chosen) = t.live.as_ref().map_or(Default::default(), |l| (l.from.clone(), l.to.clone(), l.chosen));
        if !page {
            self.store.set_text("translate", lang);
        }
        let how = if page { Live { from: lang.into(), to, chosen: true, ..Live::default() } } else { Live { from, to: lang.into(), chosen, ..Live::default() } };
        self.live_start(id, how);
    }

    /// From the menu: always translate this language, or no longer. The page itself comes along when it is still the original.
    pub(super) fn live_always(&mut self, lang: &'static str) {
        let had = always(self.store.text(ALWAYS), lang);
        let mut list: Vec<&str> = self.store.text(ALWAYS).split(' ').filter(|l| !l.is_empty() && *l != lang).collect();
        if !had {
            list.push(lang);
        }
        let list = list.join(" ");
        self.store.set_text(ALWAYS, &list);
        if !had && self.front().is_some_and(|t| t.live.as_ref().is_none_or(|l| !l.wanted())) {
            self.translate_page();
        }
    }

    pub(super) fn live_items(&self) -> Vec<Item> {
        let Some(t) = self.front() else { return vec![] };
        let original = t.original.as_ref().filter(|o| o.0 == site(&t.url)).map_or("", |o| &o.1);
        let (from, to) = t.live.as_ref().map_or((original, ""), |l| (&l.from, &l.to));
        let to = if to.is_empty() { translate::target(from, self.store.text("translate"), &locale()).unwrap_or_default() } else { to };
        let mut all: Vec<(String, &'static str)> = LANGS.iter().map(|l| (translate::name(l), *l)).collect();
        all.sort();
        let list = |page: bool, now: &str| all.iter().map(|(name, l)| Item::Tick(Ev::LiveAs(page, l), name.clone(), *l == now)).collect();
        let label = |what: &str, l: &str| if l.is_empty() { what.to_string() } else { format!("{what}: {}", translate::name(l)) };
        let mut items = vec![self.cmd(Action::Translate), Item::Line, Item::More(label("Translate to", to), list(false, to)), Item::More(label("Page is in", from), list(true, from))];
        // not for the language that everything is translated into
        if let Some(l) = translate::known(from).filter(|l| translate::target("", self.store.text("translate"), &locale()) != Some(l)) {
            items.push(Item::Tick(Ev::LiveAlways(l), format!("Always translate {}", translate::name(l)), always(self.store.text(ALWAYS), l)));
        }
        items.extend([Item::Line, Item::Do(Ev::OpenAt(tools::translate_url(&t.url, &language()), How::Tab), "Open in Google Translate".into())]);
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn always_translated() {
        assert!(always("es zh-Hant", "es") && always("es zh-Hant", "zh-Hant"));
        assert!(!always("es zh-Hant", "zh-Hans") && !always("", "") && !always("es  de", ""));
    }

    #[test]
    fn what_pages_ask() {
        assert_eq!(read(r#"[7,2,["a",["b","c"]]]"#), Some((7, 2, json!(["a", ["b", "c"]]))));
        for bad in ["", "[]", "[7,2]", r#"[7,2,"a"]"#, "[7,2,[1]]", r#"[7,2,[["a",[]]]]"#, "[-1,2,[]]", "[99999999999,2,[]]"] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }
}
