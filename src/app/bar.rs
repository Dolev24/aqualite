//! What the address bar knows besides visited pages: suggestions from the search engine, addresses that look
//! like another one, a site's own search, and what can be done with the page that opened.
use super::{menus::Item, pages::{Act, Badge, Row}, *};
use crate::{in_background, settings::ENGINES, store::{SHORT_SEARCH, search}, update::fetch};

/// What a thread of its own found out.
pub enum News {
    /// Suggestions for these words.
    Words(String, Vec<String>),
    /// Followed pages, and a number for the words on each.
    Followed(Vec<(String, Option<u64>)>),
    /// The words in a picture.
    Read(Option<String>),
    Say(&'static str),
    /// Whether the engine has ended, so that the newer one can start. For `frames`.
    EngineGone(bool),
    /// Newer versions of extensions, and whether the user asked.
    Extensions(Vec<(ext::Offer, bool)>, bool),
    /// Whether Windows knows who is at the PC.
    Who(bool),
    /// The picture of a site, or nothing.
    Face(String, Vec<u8>),
    /// What DeepL made of the words selected in this tab.
    Translated(u32, std::result::Result<String, &'static str>),
    /// What language the words in this box have, or nothing.
    Language(u32, &'static str),
    /// Whether the download of a language for this translation worked.
    LanguageHere(String, std::result::Result<(), &'static str>),
    /// The same two for the page in a tab, with the number of its translation.
    PageLanguage(u32, u32, &'static str),
    PageLanguageHere(u32, u32, std::result::Result<(), &'static str>),
}

/// Where each of `ENGINES` answers with suggestions, as `["words",["one","two"]]`. Bing and Startpage gave no answer (December 2026).
const ASK: [&str; ENGINES.len()] = ["https://suggestqueries.google.com/complete/search?client=firefox&ie=utf-8&oe=utf-8&q=", "https://duckduckgo.com/ac/?type=list&q=",
    "https://search.brave.com/api/suggest?q=", "", "", "", "https://ac.ecosia.org/autocomplete?type=list&q="];

/// The name as people see it: letters that look the same are the same.
fn looks(site: &str) -> String {
    site.to_lowercase().chars().map(|c| match c {
        'а' | 'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ạ' | 'ɑ' => 'a',
        'ь' => 'b',
        'с' | 'ç' | 'ć' | 'ċ' => 'c',
        'ԁ' | 'đ' => 'd',
        'е' | 'ё' | 'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ẹ' => 'e',
        'ɡ' | 'ġ' | 'ğ' => 'g',
        'һ' => 'h',
        'і' | 'ї' | 'ì' | 'í' | 'î' | 'ï' | 'ı' | 'ị' | '1' | 'i' | 'ӏ' => 'l',
        'ј' => 'j',
        'к' | 'ķ' => 'k',
        'м' => 'm',
        'п' | 'ñ' | 'ń' => 'n',
        'о' | 'ο' | 'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ọ' | '0' => 'o',
        'р' | 'ρ' => 'p',
        'г' => 'r',
        'ѕ' | 'ş' | 'š' => 's',
        'т' => 't',
        'υ' | 'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ѵ' | 'ν' => 'v',
        'ѡ' => 'w',
        'х' => 'x',
        'у' | 'ý' | 'ÿ' => 'y',
        'ž' | 'ż' => 'z',
        c => c,
    }).collect::<String>().replace("rn", "m").replace("vv", "w")
}

/// Whether one slip of the finger makes the one out of the other.
fn one_slip(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (x, y) = (&a[same..], &b[same..]);
    match a.len() as i32 - b.len() as i32 {
        0 => x.get(1..) == y.get(1..) || x.len() > 1 && (x[0], x[1]) == (y[1], y[0]) && x[2..] == y[2..],
        1 => x[1..] == *y,
        -1 => *x == y[1..],
        _ => false,
    }
}

/// The site that this one is easily mistaken for, and whether it only differs in letters that look the same.
fn mistaken<'a>(site: &str, known: impl Iterator<Item = &'a str>) -> Option<(&'a str, bool)> {
    let (seen, end) = (looks(site), site.rsplit_once('.')?);
    let mut near = None;
    for k in known {
        let Some(e) = k.rsplit_once('.') else { continue };
        if k == site || site.strip_suffix(k).is_some_and(|s| s.ends_with('.')) {
            return None;
        }
        if looks(k) == seen {
            return Some((k, true));
        }
        // short names are too close to each other
        if e.1 == end.1 && e.0.len() >= 6 && one_slip(e.0, end.0) {
            near = near.or(Some((k, false)));
        }
    }
    near
}

/// "xn--..." in the letters it stands for.
fn readable(site: &str) -> String {
    let (from, mut to) = (site.encode_utf16().collect::<Vec<_>>(), [0u16; 256]);
    let n = unsafe { windows::Win32::Globalization::IdnToUnicode(0, &from, Some(&mut to)) };
    if n > 0 { String::from_utf16_lossy(&to[..n as usize]) } else { site.into() }
}

/// The words of a search, when `url` is a page of results from `engine`.
fn searched(url: &str, engine: &str) -> Option<String> {
    let (page, key) = engine.split("%s").next()?.rsplit_once(['?', '&'])?;
    let query = url.strip_prefix(page.split('?').next()?)?.strip_prefix('?')?.split('#').next()?;
    let raw = query.split('&').find_map(|p| p.strip_prefix(key))?;
    store::unescape(raw, true).filter(|w| !w.trim().is_empty() && !w.contains(char::is_control))
}

/// ":w whale": the name of the engine, its address, and the words. `own` are the ones the user added.
fn short_search<'a>(text: &'a str, own: &'a [Entry]) -> Option<(&'a str, &'a str, &'a str)> {
    let (key, words) = text.strip_prefix(':')?.split_once(' ')?;
    let mut all = own.iter().map(|e| (&*e.place, &*e.title, &*e.url)).chain(SHORT_SEARCH);
    all.find(|s| s.0 == key).map(|s| (s.1, s.2, words.trim())).filter(|s| !s.2.is_empty())
}

/// Finds the search box of a site, and answers with the address it leads to.
const FIND_SEARCH: &str = r#"(()=>{
  const i=[...document.querySelectorAll('input[type=search],[role=search] input,input[name=q],input[name=query],input[name=search],input[name=s],input[name=k],input[name=search_query],input[name=keyword]')].find(i=>i.name&&i.form&&i.form.method=='get'&&i.type!='hidden');
  if(!i)return'';
  const u=new URL(i.form.getAttribute('action')||location.pathname,location.href),e=encodeURIComponent;
  const more=[...i.form.querySelectorAll('input[type=hidden]')].filter(h=>h.name&&h.value.length<40).map(h=>e(h.name)+'='+e(h.value)+'&').join('');
  return u.origin+u.pathname+'?'+more+e(i.name)+'=%s'})()"#;

/// Whether the page is an article, and whether its language is not one of the user's.
const OFFERS: &str = r#"(()=>{
  const big=[...document.querySelectorAll('article,[itemprop=articleBody]')].filter(a=>a.textContent.length>1500);
  const l=(document.documentElement.lang||'').slice(0,2).toLowerCase(),mine=navigator.languages.map(x=>x.slice(0,2).toLowerCase());
  return[big.length==1||big.length>0&&!!document.querySelector('meta[property="og:type"][content=article i]'),!!l&&!mine.includes(l)]})()"#;

/// What to show of the last answer: all of it for the same words, and until the next answer comes what begins with the new ones.
fn still_fit<'a>((asked, list): &'a (String, Vec<String>), typed: &str) -> Vec<&'a str> {
    let typed = typed.to_lowercase();
    let same = asked.to_lowercase() == typed;
    list.iter().filter(|w| Some(w.to_lowercase()).is_some_and(|w| w != typed && (same || w.starts_with(&typed)))).map(String::as_str).collect()
}

/// How many bytes at the start of `words` are what was `typed`: all of it, or none.
fn typed_part(words: &str, typed: &str) -> usize {
    let mut left = words.chars();
    let same = typed.chars().all(|t| left.next().is_some_and(|c| c.to_lowercase().eq(t.to_lowercase())));
    if same { words.len() - left.as_str().len() } else { 0 }
}

impl App {
    pub(super) fn short_search<'a>(&'a self, text: &'a str) -> Option<(&'a str, &'a str, &'a str)> {
        short_search(text, &self.store.engines)
    }

    // ---- from the search engine ----

    /// Ask for suggestions while typing. Only for words: nothing more is sent once it looks like an address.
    /// One question at a time, and its answer sets off the next, so fast typing doesn't start a program for each letter.
    pub(super) fn ask_engine(&mut self, typed: &str) {
        let words = typed.trim();
        let fit = self.on(Setting::Ask) && !self.store.private && words.len() < 100 && !words.contains([':', '/', '@', '.', '\\']);
        self.asked = if fit { words.into() } else { String::new() };
        let at = ENGINES.iter().position(|e| *e == self.store.engine()).map_or("", |i| ASK[i]);
        // AQUALITE_SUGGEST is only for testing
        let at = std::env::var("AQUALITE_SUGGEST").unwrap_or_else(|_| at.into());
        if self.asking || self.asked.is_empty() || at.is_empty() || self.engine_words.0 == self.asked {
            return;
        }
        self.asking = true;
        let words = self.asked.clone();
        in_background(self.hwnd, move || {
            let list = || {
                let json: serde_json::Value = serde_json::from_slice(&fetch(&search(&words, &at), 3)?).ok()?;
                Some(json[1].as_array()?.iter().filter_map(|w| w.as_str()).map(|w| w.chars().filter(|c| !c.is_control()).take(100).collect()).collect())
            };
            // also when it failed: the next question waits for this
            let list = list().unwrap_or_default();
            Some(News::Words(words, list))
        });
    }

    pub(super) fn news_came(&mut self, news: News) {
        match news {
            News::Followed(found) => self.followed(found),
            News::Read(text) => self.words_read(text),
            News::Say(text) => self.say(text.into()),
            News::EngineGone(_) => {}
            News::Extensions(found, asked) => self.extensions_found(found, asked),
            News::Who(ok) => self.who_is_there(ok),
            News::Face(name, png) => self.face_came(&name, png),
            News::Translated(id, Ok(text)) => {
                if let Some(p) = self.tab(id).and_then(|t| t.page()) {
                    p.run(&crate::translate::popup(&serde_json::json!({ "n": 0, "text": text, "to": crate::deepl::language(&locale()) })));
                }
            }
            News::Translated(_, Err(why)) => self.say(why.into()),
            News::Language(n, from) => self.language_found(n, from),
            News::LanguageHere(key, res) => self.language_here(key, res),
            News::PageLanguage(id, n, from) => self.live_language(id, n, from),
            News::PageLanguageHere(id, n, res) => self.live_here(id, n, res),
            News::Words(words, list) => {
                self.asking = false;
                self.engine_words = (words, list);
                // `asked` is empty when the list was closed; a row that was picked must not move
                if !self.asked.is_empty() && self.selected_drop().is_none() {
                    self.suggest();
                }
            }
        }
    }

    pub(super) fn engine_rows(&self, typed: &str) -> Vec<Row> {
        let (name, at) = self.store.engine();
        let list = if self.asked.is_empty() { vec![] } else { still_fit(&self.engine_words, typed.trim()) };
        list.into_iter().map(|w| Row { known: Some(typed_part(w, typed.trim())), badge: Some(Badge::Icon(icons::SEARCH)), ..Row::new(w, format!("Search with {name}"), Act::Open(search(w, at))) }).collect()
    }

    // ---- searching elsewhere ----

    /// What is typed, or what the page in front was searched for.
    fn wanted_words(&self) -> String {
        let on_page = self.front().and_then(|t| searched(&t.url, self.store.engine().1));
        on_page.filter(|_| unsafe { GetFocus() } != self.edit).unwrap_or_else(|| if unsafe { GetFocus() } == self.edit { window_text(self.edit) } else { String::new() })
    }

    /// Every engine for these words, just this once.
    pub(super) fn search_menu(&mut self, words: Option<String>) {
        let words = words.unwrap_or_else(|| self.wanted_words());
        if words.trim().is_empty() {
            return self.type_address(":");
        }
        let how = if unsafe { GetFocus() } == self.edit { How::Here } else { How::Tab };
        let all = ENGINES.iter().filter(|e| !e.1.is_empty()).map(|e| (e.0, e.1)).chain(SHORT_SEARCH[3..].iter().map(|s| (s.1, s.2)));
        let own = self.store.engines.iter().map(|e| (&*e.title, &*e.url));
        let items = own.chain(all).map(|(name, at)| Item::Do(Ev::OpenAt(search(&words, at), how), name.into())).collect();
        self.menu_at_mouse(items);
    }

    pub(super) fn add_search(&mut self) {
        if let Some((id, p)) = self.front().and_then(|t| Some((t.id, t.page()?))) {
            p.ask(id, Tool::Search, FIND_SEARCH);
        }
    }

    /// The page says so, so it has to lead to the same site.
    pub(super) fn found_search(&mut self, id: u32, at: &str) {
        let site = self.tab(id).map_or(String::new(), |t| host(&t.url).trim_start_matches("www.").to_string());
        if !(at.starts_with("http") && at.contains("%s") && at.len() < 500 && !site.is_empty() && host(at).ends_with(&site)) {
            return self.say("This page has no search box that can be used from here.".into());
        }
        let (at, name) = (at.to_string(), site.clone());
        ask(Ask::Text {
            label: format!("A short word for searching {site}. Later, type a colon, the word, and what you look for"), text: site.chars().take(2).collect(),
            fits: |t| !t.trim().is_empty() && !t.trim().contains([' ', ':']), rule: "One word, without spaces.", then: Box::new(move |key| Ev::AddEngine(Entry { place: key.trim().into(), ..Entry::new(at, name) })),
        });
    }

    /// False when nothing changed, because they can't be read.
    pub(super) fn change_engines(&mut self, f: impl FnOnce(&mut Vec<Entry>)) -> bool {
        let Some((_, new)) = self.store.change("engines.txt", f) else { return false };
        self.store.engines = new;
        self.refill();
        true
    }

    /// What to show in place of the address of a page of results.
    pub(super) fn words_of(&self, url: &str) -> Option<String> {
        searched(url, self.store.engine().1).filter(|_| self.on(Setting::KeepWords))
    }

    // ---- the page that opened ----

    /// Before it is written in the history: is this a site that only looks like one the user goes to? The engine
    /// warns about famous ones itself, but doesn't know their bank or school.
    pub(super) fn look_alike(&mut self, id: u32) {
        let Some(url) = self.tab(id).map(|t| t.url.clone()).filter(|u| u.starts_with("http") && self.is_active(id) && self.on(Setting::Lookalike)) else { return };
        let bare = |u: &str| host(u).trim_start_matches("www.").to_string();
        let site = bare(&url);
        if web::at_home(&url) || self.store.history.iter().chain(&self.store.bookmarks).any(|e| bare(&e.url) == site) {
            return;
        }
        let own: Vec<String> = self.store.bookmarks.iter().chain(self.store.most_visited(20)).map(|e| bare(&e.url)).collect();
        if let Some((k, same)) = mistaken(&readable(&site), own.iter().map(String::as_str)) {
            let text = if same { format!("Careful: this address only looks like {k}.") } else { format!("Did you mean {k}?") };
            self.say_with(text, "Go there", Ev::OpenAt(format!("https://{k}/"), How::Here));
        }
    }

    pub(super) fn ask_offers(&self, id: u32) {
        if let Some(p) = self.tabs.iter().find(|t| t.id == id && t.is_site() && self.on(Setting::Offers)).and_then(Tab::page) {
            p.ask(id, Tool::Offers, OFFERS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_alikes() {
        // the engine itself knows the famous ones
        let known = ["google.com", "paypal.com", "microsoft.com", "facebook.com", "youtube.com", "apple.com"];
        let m = |s: &str| mistaken(s, known.into_iter());
        for (bad, good, same) in [("gооgle.com", "google.com", true), ("paypa1.com", "paypal.com", true), ("rnicrosoft.com", "microsoft.com", true), ("goggle.com", "google.com", false), ("gogle.com", "google.com", false),
            ("facebok.com", "facebook.com", false), ("faceboko.com", "facebook.com", false), ("youutube.com", "youtube.com", false)] {
            assert_eq!(m(bad), Some((good, same)), "{bad}");
        }
        for fine in ["google.com", "mail.google.com", "apply.com", "example.com", "google.de", "localhost", "", "applemusic.com"] {
            assert_eq!(m(fine), None, "{fine}");
        }
        assert_eq!((readable("xn--ggle-55da.com").as_str(), readable("example.com").as_str()), ("gооgle.com", "example.com"));
    }

    #[test]
    fn typed_words_are_paler() {
        assert_eq!([typed_part("Tide times", "tide"), typed_part("how tides", "tide"), typed_part("ti", "tide"), typed_part("\u{130}zmir x", "\u{130}z")], [4, 0, 0, 3]);
    }

    #[test]
    fn suggestions_between_answers() {
        let last = ("blue w".to_string(), ["Blue whale", "blue wall", "blew whale", "blue w"].map(String::from).to_vec());
        assert_eq!(still_fit(&last, "Blue w"), ["Blue whale", "blue wall", "blew whale"]);
        assert_eq!(still_fit(&last, "blue wh"), ["Blue whale"]);
        assert!(still_fit(&last, "red").is_empty() && still_fit(&last, "blue whale").is_empty());
    }

    #[test]
    fn short_searches() {
        let own = [Entry { place: "w".into(), ..Entry::new("https://my.wiki/?s=%s", "Mine") }];
        assert_eq!(short_search(":w blue whale", &[]).map(|s| (s.0, s.2)), Some(("Wikipedia", "blue whale")));
        assert_eq!(short_search(":w blue whale", &own).map(|s| s.0), Some("Mine"));
        assert!([":x a", ":w ", "w a", ":w"].iter().all(|t| short_search(t, &own).is_none()));
    }

    #[test]
    fn words_of_a_search() {
        let g = ENGINES[0].1;
        assert_eq!(searched("https://www.google.com/search?hl=en&q=blue+whale%21&x=1#a", g).as_deref(), Some("blue whale!"));
        assert_eq!(searched("https://a.b/find?s=%C3%A9", "https://a.b/find?s=%s&x=1").as_deref(), Some("é"));
        for other in ["https://www.google.com/search?hl=en", "https://www.google.com/maps?q=a", "https://evil.com/?q=a", "https://www.google.com/search?q=%zz", "https://www.google.com/search?q=%", "https://www.google.com/search?q=+"] {
            assert_eq!(searched(other, g), None, "{other}");
        }
    }
}
