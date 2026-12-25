//! Translating the words that are selected, or whole pages, on this PC, with Firefox's open source translator (Bergamot).
//! Its engine and one small model for each language come from Mozilla the first time they are needed. The words go nowhere.
use crate::update::{curl, fetch};
use std::{fs, path::Path, sync::Mutex};
use windows::{Win32::{Globalization::*, Security::Cryptography::*}, core::GUID};

const FILES: &str = "https://firefox-settings-attachments.cdn.mozilla.net/";
const LIST: &str = "https://firefox.settings.services.mozilla.com/v1/buckets/main/collections/translations-models/records";
/// Version 3.0 of Mozilla's build, which goes with `translate/engine.js`. Change them together.
const ENGINE: (&str, &str) = ("main-workspace/translations-wasm/05082c31-aee8-4249-9e01-c1865afd7520.wasm", "a3a89d9ad0a4ed8f27bf3e403701b23f5709816f6376438503f2fa5b0182c2dc");
const PARTS: [&str; 5] = ["lex", "vocab", "srcvocab", "trgvocab", "model"]; // the model last: with it, a folder is complete
/// What Mozilla has models for, to and from English. Anything else goes through English.
pub const LANGS: [&str; 58] = ["en", "af", "ar", "az", "be", "bg", "bn", "bs", "ca", "cs", "da", "de", "el", "es", "et", "eu", "fa", "fi", "fr", "gl", "gu", "he", "hi", "hr", "hu", "id", "is", "it", "ja", "kn",
    "ko", "lt", "lv", "ml", "mr", "ms", "nb", "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sq", "sr", "sv", "ta", "te", "th", "tl", "tr", "ug", "uk", "ur", "vi", "zh-Hans", "zh-Hant"];

/// From this many letters on, Windows can tell the language.
const ENOUGH: usize = 40;
/// Those that aren't written in Latin letters.
const OTHER_LETTERS: [&str; 24] = ["ar", "be", "bg", "bn", "el", "fa", "gu", "he", "hi", "ja", "kn", "ko", "ml", "mr", "ru", "sr", "ta", "te", "th", "ug", "uk", "ur", "zh-Hans", "zh-Hant"];

/// One of `LANGS` for a name such as "pt-BR" or "zh-TW".
pub fn known(name: &str) -> Option<&'static str> {
    let l = name.trim().to_ascii_lowercase().replace('_', "-");
    let base = match l.split('-').next()? {
        "zh" => if ["hant", "tw", "hk", "mo"].iter().any(|p| l.split('-').any(|q| q == *p)) { "zh-Hant" } else { "zh-Hans" },
        "no" | "nn" => "nb",
        "iw" => "he",
        "fil" => "tl",
        "in" => "id",
        other => other,
    };
    LANGS.into_iter().find(|k| *k == base)
}

/// The language to translate into: the one chosen before, else that of Windows, else English. Never the one it is in already.
pub fn target(from: &str, chosen: &str, windows: &str) -> Option<&'static str> {
    [chosen, windows, "en"].into_iter().filter_map(known).find(|l| *l != from)
}

/// The folders it takes, one after the other.
fn steps(from: &str, to: &str) -> Vec<String> {
    if from == "en" || to == "en" { vec![format!("{from}_{to}")] } else { vec![format!("{from}_en"), format!("en_{to}")] }
}

pub fn missing(dir: &Path, from: &str, to: &str) -> bool {
    !dir.join("engine.wasm").exists() || steps(from, to).iter().any(|s| !dir.join(s).join("model").exists())
}

/// What the hidden page needs to know.
pub fn work(dir: &Path, key: &str, texts: serde_json::Value, from: &str, to: &str) -> String {
    let models: Vec<_> = steps(from, to).into_iter().map(|s| serde_json::json!({ "files": PARTS.iter().filter(|p| dir.join(&s).join(p).exists()).collect::<Vec<_>>(), "dir": s })).collect();
    serde_json::json!({ "key": key, "texts": texts, "models": models }).to_string()
}

/// Put our own two files beside the downloaded ones.
pub fn lay_out(dir: &Path) {
    for (name, text) in [("engine.js", include_str!("translate/engine.js")), ("index.html", include_str!("translate/page.html"))] {
        if fs::read(dir.join(name)).ok().as_deref() != Some(text.as_bytes()) {
            crate::store::write_file(&dir.join(name), text);
        }
    }
}

/// The languages Windows finds in a text, the likeliest first. Nothing when it is too short to tell.
fn detect(text: &str) -> Vec<&'static str> {
    let text: Vec<u16> = text.encode_utf16().take(1000).collect();
    if text.is_empty() {
        return vec![];
    }
    let mut id: GUID = ELS_GUID_LANGUAGE_DETECTION;
    let how = MAPPING_ENUM_OPTIONS { Size: size_of::<MAPPING_ENUM_OPTIONS>(), pGuid: &mut id, ..Default::default() };
    let (mut service, mut count, mut found) = (std::ptr::null_mut(), 0, vec![]);
    unsafe {
        if MappingGetServices(Some(&how), &mut service, &mut count).is_err() || count == 0 {
            return found;
        }
        let mut bag = MAPPING_PROPERTY_BAG { Size: size_of::<MAPPING_PROPERTY_BAG>(), ..Default::default() };
        if MappingRecognizeText(service, &text, 0, None, &mut bag).is_ok() {
            if let Some(r) = bag.prgResultRanges.as_ref().filter(|r| bag.dwRangesCount > 0 && !r.pData.is_null()) {
                // names with a zero after each
                let names = String::from_utf16_lossy(std::slice::from_raw_parts(r.pData as *const u16, r.dwDataSize as usize / 2));
                found = names.split('\0').filter(|n| !n.is_empty()).filter_map(known).collect();
            }
            let _ = MappingFreePropertyBag(&bag);
        }
        let _ = MappingFreeServices(service);
    }
    found
}

/// The language of the words. Few words can be several languages, and then the text around them and what the page says decide.
/// `to` is what they will be translated into.
pub fn language_of(words: &str, around: &str, page: &str, to: Option<&str>) -> Option<&'static str> {
    let around = if around.chars().count() < ENOUGH { vec![] } else { detect(around) }; // no wiser than the words themselves
    likeliest(&detect(words), words.chars().count(), around.first().copied(), known(page), to)
}

fn likeliest(found: &[&'static str], letters: usize, around: Option<&'static str>, page: Option<&'static str>, to: Option<&str>) -> Option<&'static str> {
    let hints = || [around, page].into_iter().flatten();
    let Some(&first) = found.first() else { return hints().next() };
    if letters >= ENOUGH {
        return Some(first);
    }
    // for "Hola amigo" Windows finds only Portuguese. A language with other letters can't be it, though
    let near = |h: &&'static str| first != to.unwrap_or_default() && to != Some(*h) && ![first, *h].iter().any(|l| OTHER_LETTERS.contains(l));
    hints().find(|h| found.contains(h)).or_else(|| hints().find(near)).or(Some(first))
}

struct Part { kind: String, at: String, hash: String, size: u64 }

/// The files for one step from Mozilla's list: the smallest finished version.
fn pick(list: &serde_json::Value, step: &str) -> Option<Vec<Part>> {
    let (from, to) = step.split_once('_')?;
    let mut versions: Vec<(&str, Vec<Part>)> = vec![];
    for r in list["data"].as_array()? {
        let (v, a) = (r["version"].as_str().unwrap_or("a"), &r["attachment"]);
        // a letter in the version is a trial
        if r["fromLang"] != from || r["toLang"] != to || v.contains(|c: char| c.is_ascii_alphabetic()) {
            continue;
        }
        let part = Part { kind: r["fileType"].as_str()?.into(), at: a["location"].as_str()?.into(), hash: a["hash"].as_str()?.into(), size: a["size"].as_u64()? };
        if !PARTS.contains(&part.kind.as_str()) {
            continue;
        }
        match versions.iter_mut().find(|w| w.0 == v) {
            Some(w) => w.1.push(part),
            None => versions.push((v, vec![part])),
        }
    }
    let whole = |p: &Vec<Part>| { let has = |k: &str| p.iter().any(|p| p.kind == k); has("model") && has("lex") && (has("vocab") || has("srcvocab") && has("trgvocab")) };
    let mut best = versions.into_iter().map(|v| v.1).filter(whole).min_by_key(|p| p.iter().map(|p| p.size).sum::<u64>())?;
    best.sort_by_key(|p| PARTS.iter().position(|k| *k == p.kind));
    Some(best)
}

fn hash(data: &[u8]) -> String {
    let mut hash = [0; 32];
    let ok = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash).is_ok() };
    if ok { hash.iter().map(|b| format!("{b:02x}")).collect() } else { String::new() }
}

/// A file gets its name only when it is what Mozilla's list says.
fn get(at: &str, sum: &str, to: &Path) -> bool {
    let new = to.with_extension("new");
    let ok = curl(&format!("{FILES}{at}"), &new) && fs::read(&new).is_ok_and(|b| hash(&b) == sum) && fs::rename(&new, to).is_ok();
    if !ok {
        let _ = fs::remove_file(new);
    }
    ok
}

/// Slow. Download what is missing, one download at a time.
pub fn download(dir: &Path, from: &str, to: &str) -> Result<(), &'static str> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    const FAILED: &str = "The language could not be downloaded. Check the internet connection and try again.";
    let engine = dir.join("engine.wasm");
    fs::create_dir_all(dir).map_err(|_| FAILED)?;
    if !engine.exists() && !get(ENGINE.0, ENGINE.1, &engine) {
        return Err(FAILED);
    }
    let steps: Vec<_> = steps(from, to).into_iter().filter(|s| !dir.join(s).join("model").exists()).collect();
    if steps.is_empty() {
        return Ok(());
    }
    let list = fetch(LIST, 30).and_then(|b| serde_json::from_slice(&b).ok()).ok_or(FAILED)?;
    for step in steps {
        let to = dir.join(&step);
        fs::create_dir_all(&to).map_err(|_| FAILED)?;
        if !pick(&list, &step).ok_or("There is no translation for this language.")?.iter().all(|p| get(&p.at, &p.hash, &to.join(&p.kind))) {
            return Err(FAILED);
        }
    }
    Ok(())
}

/// Shows the small box on the page.
pub fn popup(what: &serde_json::Value) -> String {
    include_str!("translate/popup.js").replace("WHAT", &what.to_string())
}

/// Changes what it says, if it is still there.
pub fn change(what: &serde_json::Value) -> String {
    format!("(o=>{{const p=window[Symbol.for('aqualite.translation')];if(p?.n===o.n)p.set(o)}})({what})")
}

/// Has a page show itself in another language; or go on, when it does so already.
pub fn live(n: u32, from: &str, to: &str) -> String {
    let rtl = ["ar", "fa", "he", "ug", "ur"].contains(&to);
    include_str!("translate/live.js").replace("WHAT", &serde_json::json!({ "n": n, "from": from, "to": to, "rtl": rtl }).to_string())
}

/// Some text of a page, to tell its language by.
pub fn sample(n: u32) -> String {
    include_str!("translate/sample.js").replace("WHICH", &n.to_string())
}

pub const BACK: &str = "window[Symbol.for('aqualite.page')]?.off()";

pub fn again(n: u32) -> String {
    format!("window[Symbol.for('aqualite.page')]?.again({n})")
}

pub fn answer(seq: u32, texts: &serde_json::Value) -> String {
    format!("window[Symbol.for('aqualite.page')]?.answer({seq},{texts})")
}

/// "German" for "de".
pub fn name(lang: &str) -> String {
    let mut buf = [0u16; 85];
    let n = unsafe { GetLocaleInfoEx(&windows::core::HSTRING::from(lang), if lang.contains('-') { LOCALE_SENGLISHDISPLAYNAME } else { LOCALE_SENGLISHLANGUAGENAME }, Some(&mut buf)) };
    if n > 1 { String::from_utf16_lossy(&buf[..n as usize - 1]) } else { lang.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages() {
        assert_eq!(["pt-BR", "zh-TW", "zh_CN", "zh-Hant-HK", "iw", "nn-NO", "EN", "tlh", ""].map(known), [Some("pt"), Some("zh-Hant"), Some("zh-Hans"), Some("zh-Hant"), Some("he"), Some("nb"), Some("en"), None, None]);
        assert_eq!(target("es", "", "en-US"), Some("en"));
        assert_eq!(target("en", "", "en-US"), None); // the user has to choose
        assert_eq!(target("en", "he", "en-US"), Some("he"));
        assert_eq!(target("he", "he", "en-US"), Some("en"));
        assert_eq!(target("de", "", "de-DE"), Some("en"));
        assert_eq!((steps("es", "en"), steps("en", "he")), (vec!["es_en".to_string()], vec!["en_he".to_string()]));
        assert_eq!(steps("es", "he"), ["es_en", "en_he"]);
        assert_eq!(["de", "he", "zh-Hans"].map(name), ["German", "Hebrew", "Chinese (Simplified)"]);
    }

    #[test]
    fn which_language() {
        let en = Some("en");
        assert_eq!(likeliest(&[], 5, Some("de"), en, en), Some("de"));
        assert_eq!(likeliest(&["it", "pt"], 4, en, Some("pt"), en), Some("pt"));
        assert_eq!(likeliest(&["es", "pt"], 80, Some("pt"), None, en), Some("es")); // enough words to go by
        assert_eq!(likeliest(&[], 5, None, None, en), None);
        assert_eq!(likeliest(&["pt"], 10, Some("es"), None, en), Some("es")); // "Hola amigo" on a Spanish page
        assert_eq!(likeliest(&["pt"], 10, en, en, en), Some("pt")); // on an English one it is still something else
        assert_eq!(likeliest(&["en"], 11, Some("es"), None, en), en); // an English name on a Spanish page
        assert_eq!(likeliest(&["en"], 11, Some("he"), None, Some("he")), en);
        assert_eq!(likeliest(&["en"], 11, Some("he"), None, Some("de")), en);
        // Windows' own part of it
        assert_eq!(language_of("Los precios de la vivienda subieron un cinco por ciento", "", "", en), Some("es"));
        assert_eq!(language_of("שלום", "", "en", en), Some("he"));
        assert_eq!(language_of("Hola amigo", "Hola amigo", "es", en), Some("es"));
        assert_eq!(language_of("Merhaba dünya", "", "tr", en), Some("tr"));
        assert_eq!(language_of("Guten Morgen", "Guten Morgen, sagte der Mann und ging langsam durch die Straße nach Hause", "en", en), Some("de"));
    }

    #[test]
    fn choosing_files() {
        let r = |v: &str, kind: &str, size: u64| serde_json::json!({ "fromLang": "es", "toLang": "en", "version": v, "fileType": kind, "attachment": { "location": format!("{v}/{kind}"), "hash": "h", "size": size } });
        let list = serde_json::json!({ "data": [r("2.0", "model", 30), r("2.0", "lex", 5), r("2.0", "vocab", 1), r("1.0", "vocab", 1), r("1.0", "model", 17), r("1.0", "lex", 4), r("1.0a1", "model", 1), r("0.9", "model", 1)] });
        let best: Vec<_> = pick(&list, "es_en").unwrap().into_iter().map(|p| p.at).collect();
        assert_eq!(best, ["1.0/lex", "1.0/vocab", "1.0/model"]); // small and whole, and the model comes last
        assert!(pick(&list, "de_en").is_none());
        assert_eq!(hash(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
