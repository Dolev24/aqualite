//! Fetches the filter lists and turns them into `filters.dat`. Runs in a short-lived child process
//! (`--update-filters`), so the memory needed to parse the lists is given back.
use super::Options;
use crate::update::curl;
use adblock::{Engine, FilterSet, lists::ParseOptions, resources::{MimeType, PermissionMask, Resource, ResourceType}};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use std::{collections::{HashMap, HashSet}, fs, os::windows::{fs::OpenOptionsExt, process::CommandExt}, path::{Path, PathBuf}, process::Command, time::Duration};

/// Addresses of lists the user added, one on each line.
pub const OWN_LISTS: &str = "my-lists.txt";
/// The lists against trackers.
const TRACKERS: [&str; 2] = ["easyprivacy", "ubo-privacy"];

/// Name, address, and whether its rules may use uBlock's stronger scripts ("trusted" ones).
type List = (&'static str, &'static str, bool);
const BASIC: [List; 6] = [
    ("easylist", "https://easylist.to/easylist/easylist.txt", false),
    ("easyprivacy", "https://easylist.to/easylist/easyprivacy.txt", false),
    ("ubo-filters", "https://ublockorigin.github.io/uAssets/filters/filters.min.txt", true),
    ("ubo-privacy", "https://ublockorigin.github.io/uAssets/filters/privacy.min.txt", true),
    ("ubo-quick-fixes", "https://ublockorigin.github.io/uAssets/filters/quick-fixes.min.txt", true),
    ("ubo-unbreak", "https://ublockorigin.github.io/uAssets/filters/unbreak.min.txt", true),
];
const COOKIES: [List; 2] = [
    ("cookies", "https://ublockorigin.github.io/uAssets/thirdparties/easylist-cookies.txt", false),
    ("ubo-cookies", "https://ublockorigin.github.io/uAssets/filters/annoyances-cookies.txt", true),
];
const SOCIAL: [List; 1] = [("social", "https://ublockorigin.github.io/uAssets/thirdparties/easylist-social.txt", false)];
const ANNOYANCES: [List; 5] = [
    ("annoyances", "https://ublockorigin.github.io/uAssets/thirdparties/easylist-annoyances.txt", false),
    ("newsletters", "https://ublockorigin.github.io/uAssets/thirdparties/easylist-newsletters.txt", false),
    ("notifications", "https://ublockorigin.github.io/uAssets/thirdparties/easylist-notifications.txt", false),
    ("chat", "https://ublockorigin.github.io/uAssets/thirdparties/easylist-chat.txt", false),
    ("ubo-annoyances", "https://ublockorigin.github.io/uAssets/filters/annoyances-others.txt", true),
];
pub const MAX_AGE: Duration = Duration::from_secs(4 * 24 * 3600);
/// uBlock's answers to what websites changed today, mostly YouTube.
const QUICK: &str = "ubo-quick-fixes";
const QUICK_AGE: Duration = Duration::from_secs(8 * 3600);

/// uBlock Origin 1.78.0. Its stand-in scripts are GPL-3, so they are not part of this program: each
/// PC fetches them from uBlock's own page. A fixed commit, so nobody can swap them later.
const UBO: &str = "832faa22c8a42c1b580b396c7c6e4d822cc7edbd";
const TRUSTED: PermissionMask = PermissionMask::from_bits(1);

pub fn resources_file(dir: &Path) -> PathBuf {
    dir.join(format!("resources-{}.json", &UBO[..8]))
}

/// What `filters.dat` should have been made from. Another answer than the one written beside it
/// means it has to be made again.
pub fn recipe(dir: &Path, o: &Options) -> String {
    let own = fs::metadata(dir.join("my-filters.txt")).ok().and_then(|m| Some((m.len(), m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs())));
    let more = fs::read_to_string(dir.join(OWN_LISTS)).unwrap_or_default();
    format!("1 {} {} {own:?} {}", &UBO[..8], o.args().join(" "), more.split_whitespace().collect::<Vec<_>>().join(" ")).trim_end().into()
}

fn fresh(f: &Path, age: Duration) -> bool {
    fs::metadata(f).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|a| a < age))
}

/// Whether it is too early to look for newer lists.
pub fn all_fresh(dir: &Path) -> bool {
    fresh(&dir.join("filters.dat"), MAX_AGE) && fresh(&dir.join("lists").join(QUICK).with_extension("txt"), QUICK_AGE)
}

/// Put a list that was fetched in its place. None: it is no list, `Some(false)`: nothing new in it.
fn take(tmp: &Path, file: &Path, is_list: impl Fn(&[u8]) -> bool) -> Option<bool> {
    let new = fs::read(tmp).ok().filter(|t| is_list(t))?;
    let differs = fs::read(file).ok().as_ref() != Some(&new);
    fs::rename(tmp, file).ok()?; // also when it is the same: its date says when we looked
    Some(differs)
}

/// Whether `filters.dat` holds all there is, so that it doesn't have to be made again.
fn made(dir: &Path, recipe: &str) -> bool {
    fresh(&dir.join("filters.dat"), MAX_AGE) && fs::read_to_string(dir.join("filters.txt")).is_ok_and(|t| t.strip_prefix(INCOMPLETE).unwrap_or(&t) == recipe)
}

/// Before the recipe when a list was missing: the next look at the clock tries again.
const INCOMPLETE: &str = "incomplete ";

/// None: it didn't work, or there is nothing new. `again`: make `filters.dat` in any case.
pub fn update(dir: &Path, o: &Options, again: bool) -> Option<()> {
    let folder = dir.join("lists");
    fs::create_dir_all(&folder).ok()?;
    // one at a time; Windows drops the lock when this process ends, however it ends
    let _lock = fs::OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(folder.join("lock")).ok()?;
    let made_from = recipe(dir, o);
    let (mut complete, mut changed) = (true, again || !made(dir, &made_from));
    let extra = |on, l: &'static [List]| if on { l } else { &[] };
    let lists: Vec<_> = BASIC.iter().chain(extra(o.cookies, &COOKIES)).chain(extra(o.social, &SOCIAL)).chain(extra(o.annoyances, &ANNOYANCES)).filter(|l| o.trackers || !TRACKERS.contains(&l.0)).map(|l| (l, folder.join(l.0).with_extension("txt"))).collect();
    let tmp = folder.join("new.tmp");
    for ((name, url, _), file) in &lists {
        if !fresh(file, if *name == QUICK { QUICK_AGE } else { MAX_AGE }) {
            // a login page or proxy error is no list: keep the old one
            let new = curl(url, &tmp).then(|| take(&tmp, file, |t| t.starts_with(b"[Adblock") || t.starts_with(b"! "))).flatten();
            complete &= new.is_some() || *name == QUICK && file.exists(); // its age alone brings us back
            changed |= new == Some(true);
        }
    }
    let own: Vec<_> = fs::read_to_string(dir.join(OWN_LISTS)).unwrap_or_default().split_whitespace().filter(|u| u.starts_with("https://")).map(|url| {
        let name = url.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        let file = folder.join(format!("own-{name:016x}.txt"));
        if !fresh(&file, MAX_AGE) && curl(url, &tmp) {
            changed |= take(&tmp, &file, |t| !t.is_empty() && !t.trim_ascii_start().starts_with(b"<")) == Some(true);
        }
        file
    }).collect();
    if !resources_file(dir).exists() {
        let got = fetch_resources(dir, &folder).is_some();
        (complete, changed) = (complete && got, changed || got);
    }
    if !changed {
        return None;
    }
    // if this one is interrupted, the next one has to know that there is something new
    let _ = fs::write(dir.join("filters.txt"), "");
    let mut set = FilterSet::new(false);
    for (&(name, _, trusted), file) in lists {
        match fs::read_to_string(file) {
            Ok(t) => drop(set.add_filter_list(only_ours(&t), ParseOptions { permissions: if trusted { TRUSTED } else { PermissionMask::default() }, ..Default::default() })),
            Err(_) if name == "easylist" => return None,
            Err(_) => {}
        }
    }
    // these come from anywhere, so they get none of the stronger scripts
    for file in own {
        if let Ok(t) = fs::read(file) {
            set.add_filter_list(only_ours(&String::from_utf8_lossy(&t)), ParseOptions::default());
        }
    }
    if let Ok(t) = fs::read(dir.join("my-filters.txt")) {
        set.add_filter_list(only_ours(String::from_utf8_lossy(&t).trim_start_matches('\u{feff}')), ParseOptions::default());
    }
    let tmp = dir.join("filters.tmp");
    fs::write(&tmp, Engine::new_with_filter_set(set).serialize()).ok()?;
    // the open windows have the old file mapped; where Windows refuses to replace it, `load` does it
    fs::rename(&tmp, dir.join("filters.dat")).or_else(|_| fs::rename(&tmp, dir.join("filters.new"))).ok()?;
    fs::write(dir.join("filters.txt"), if complete { made_from } else { format!("{INCOMPLETE}{made_from}") }).ok()
}

/// uBlock's lists hold parts for other browsers between `!#if` and `!#endif`.
fn only_ours(list: &str) -> String {
    let holds = |cond: &str| cond.split("||").any(|any| any.split("&&").all(|t| {
        let name = t.trim().trim_start_matches('!');
        ["env_chromium", "ext_ublock", "cap_user_stylesheet", "true"].contains(&name) != t.trim().starts_with('!')
    }));
    let (mut out, mut open) = (String::with_capacity(list.len()), vec![]);
    for line in list.lines() {
        match line.trim_end() {
            l if l.starts_with("!#if ") => open.push(holds(&l[5..])),
            "!#else" => if let Some(o) = open.last_mut() { *o = !*o },
            "!#endif" => drop(open.pop()),
            l if open.iter().all(|&o| o) => out.extend([l, "\n"]),
            _ => {}
        }
    }
    out
}

fn fetch_resources(dir: &Path, folder: &Path) -> Option<()> {
    let (pack, to) = (folder.join("ubo.tgz"), folder.join("ubo"));
    let _ = fs::remove_dir_all(&to);
    fs::create_dir_all(&to).ok()?;
    let made = curl(&format!("https://codeload.github.com/gorhill/uBlock/tar.gz/{UBO}"), &pack).then(|| {
        // Windows' own tar refuses paths that point outside the folder
        let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32\\tar.exe");
        Command::new(tar).arg("-xf").arg(&pack).arg("-C").arg(&to).args(["--strip-components=2", "*/src/js/*", "*/src/web_accessible_resources/*"])
            .creation_flags(0x0800_0000).status().ok().filter(|s| s.success())?;
        let all = resources(&to)?;
        let tmp = folder.join("new.tmp");
        fs::write(&tmp, serde_json::to_vec(&all).ok()?).ok()?;
        fs::rename(tmp, resources_file(dir)).ok()
    });
    let _ = fs::remove_file(pack);
    let _ = fs::remove_dir_all(to);
    made?
}

/// All quoted words in `t`.
fn quoted(t: &str) -> Vec<String> {
    t.lines().map(|l| l.split("//").next().unwrap_or(l)).flat_map(|l| l.split('\'').skip(1).step_by(2)).map(Into::into).collect()
}

/// The text of `field: ...` up to the end of the line, or of the list it opens.
fn field<'a>(t: &'a str, name: &str) -> &'a str {
    let Some(at) = t.find(&format!("{name}: ")) else { return "" };
    let t = &t[at + name.len() + 2..];
    &t[..t.find(if t.starts_with('[') { ']' } else { '\n' }).unwrap_or(t.len())]
}

/// Read uBlock's source files: what they define starts at the left edge and ends with a `}` there.
fn resources(src: &Path) -> Option<Vec<Resource>> {
    let mut out = vec![];
    let map = fs::read_to_string(src.join("js/redirect-resources.js")).ok()?;
    for e in map.split("\n    [ '").skip(1) {
        let (name, rest) = e.split_once('\'')?;
        let Ok(body) = fs::read(src.join("web_accessible_resources").join(name)) else { continue };
        if rest.contains("params:") {
            continue;
        }
        out.push(Resource {
            name: name.into(), aliases: quoted(field(rest, "alias")), kind: ResourceType::Mime(if name == "empty" { MimeType::TextPlain } else { MimeType::from_extension(name) }),
            content: BASE64_STANDARD.encode(body), dependencies: vec![], permission: if rest.contains("requiresTrust: true") { TRUSTED } else { PermissionMask::default() },
        });
    }
    let (mut code, mut names, mut cards) = (HashMap::new(), HashMap::new(), vec![]);
    for f in fs::read_dir(src.join("js")).ok()?.chain(fs::read_dir(src.join("js/resources")).ok()?).flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "js")) {
        let text = fs::read_to_string(f).ok()?.replace('\r', "");
        let mut rest = text.as_str();
        while !rest.is_empty() {
            let line = rest.lines().next().unwrap_or("");
            let def = line.strip_prefix("export ").unwrap_or(line);
            let is_def = ["function ", "async function ", "class "].iter().any(|p| def.starts_with(p));
            if is_def || line.starts_with("registerScriptlet(") || line.starts_with("builtinScriptlets.push(") {
                let end = rest.find("\n}").map_or(rest.len(), |e| e + 2);
                let all = &rest[..end];
                if is_def {
                    let name = def.trim_start_matches("async ").split([' ', '(']).nth(1)?;
                    code.insert(name.to_string(), all.strip_prefix("export ").unwrap_or(all).to_string());
                } else {
                    let ident = match all.strip_prefix("registerScriptlet(") {
                        Some(a) => a.split(',').next()?,
                        None => field(all, "fn").trim_end_matches(','),
                    };
                    let name = quoted(field(all, "name")).into_iter().next()?;
                    names.insert(ident.to_string(), name.clone());
                    cards.push((ident.to_string(), name, all.to_string()));
                }
                rest = &rest[end..];
            }
            rest = rest.split_once('\n').map_or("", |r| r.1);
        }
    }
    let mut taken: HashSet<String> = out.iter().flat_map(|r| r.aliases.iter().chain([&r.name])).cloned().collect();
    for (ident, name, card) in cards {
        let Some(body) = code.get(&ident).filter(|_| taken.insert(name.clone())) else { continue };
        let needs = field(&card, "dependencies");
        let mut dependencies = quoted(needs);
        dependencies.extend(needs.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '\'' && c != '.' && c != '-').filter_map(|w| names.get(w)).cloned());
        out.push(Resource {
            kind: ResourceType::Mime(if name.ends_with(".fn") { MimeType::FnJavascript } else { MimeType::ApplicationJavascript }),
            aliases: quoted(field(&card, "aliases")).into_iter().filter(|a| taken.insert(a.clone())).collect(),
            name, content: BASE64_STANDARD.encode(body), dependencies,
            permission: if card.contains("requiresTrust: true") { TRUSTED } else { PermissionMask::default() },
        });
    }
    (out.len() > 100).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_parts_for_this_browser() {
        let t = "a\n!#if env_firefox\nb\n!#else\nc\n!#if !env_mobile && env_chromium\nd\n!#endif\n!#endif\n!#if cap_html_filtering || env_safari\ne\n!#endif\nf";
        assert_eq!(only_ours(t), "a\nc\nd\nf\n");
    }

    #[test]
    fn looks_for_quick_fixes_after_eight_hours() {
        let d = std::env::temp_dir().join(format!("aqualite-ages-{}", std::process::id()));
        fs::create_dir_all(d.join("lists")).unwrap();
        let (dat, quick, tmp) = (d.join("filters.dat"), d.join("lists/ubo-quick-fixes.txt"), d.join("lists/new.tmp"));
        let old = |f: &Path, hours: u64| fs::File::options().write(true).open(f).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(hours * 3600)).unwrap();
        for f in [&dat, &quick] {
            fs::write(f, "! a").unwrap();
        }
        let ages = |a, b| {
            old(&dat, a);
            old(&quick, b);
            all_fresh(&d)
        };
        assert_eq!([ages(7, 7), ages(95, 7), ages(97, 7), ages(1, 9)], [true, true, false, false]);
        // looked, and nothing new: that counts as fresh, and nothing has to be made again
        let is_list = |t: &[u8]| t.starts_with(b"! ");
        fs::write(&tmp, "! a").unwrap();
        assert!(take(&tmp, &quick, is_list) == Some(false) && all_fresh(&d));
        fs::write(&tmp, "! b").unwrap();
        assert!(take(&tmp, &quick, is_list) == Some(true) && fs::read(&quick).unwrap() == b"! b");
        // a page that is no list leaves the old one, and its age, alone
        old(&quick, 9);
        fs::write(&tmp, "<html>").unwrap();
        assert!(take(&tmp, &quick, is_list).is_none() && fs::read(&quick).unwrap() == b"! b" && !all_fresh(&d));
        for (text, same) in [("x", true), ("incomplete x", true), ("y", false)] {
            fs::write(d.join("filters.txt"), text).unwrap();
            assert_eq!(made(&d, "x"), same, "{text}");
        }
        old(&dat, 97);
        assert!(!made(&d, "x"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn reads_ublocks_way_of_writing_resources() {
        let d = std::env::temp_dir().join(format!("aqualite-ubo-{}", std::process::id()));
        fs::create_dir_all(d.join("js/resources")).unwrap();
        fs::write(d.join("js/redirect-resources.js"), "export default new Map([\n]);").unwrap();
        let many: String = (0..100).map(|i| format!("function f{i}() {{\n}}\nregisterScriptlet(f{i}, {{\n    name: 'f{i}.js',\n}});\n")).collect();
        fs::write(d.join("js/resources/a.js"), format!("{many}export function helpFn(\n    a = 1\n) {{\n    return a;\n}}\nregisterScriptlet(helpFn, {{\n    name: 'help.fn',\n}});\n\
            export function setIt(...args) {{\n    helpFn(...args);\n}}\nbuiltinScriptlets.push({{\n    name: 'set-it.js',\n    requiresTrust: true,\n    aliases: [\n        'si.js',\n    ],\n    fn: setIt,\n    dependencies: [\n        helpFn,\n        'f1.js',\n    ],\n}});\n")).unwrap();
        let all = resources(&d).unwrap();
        let _ = fs::remove_dir_all(&d);
        let r = all.iter().find(|r| r.name == "set-it.js").unwrap();
        assert_eq!((&r.aliases, &r.dependencies, r.permission.to_bits()), (&vec!["si.js".into()], &vec!["f1.js".into(), "help.fn".into()], 1));
        let mut set = FilterSet::new(false);
        set.add_filter_list("a.com##+js(si, x'y)".into(), ParseOptions { permissions: TRUSTED, ..Default::default() });
        set.add_filter_list("b.com##+js(si, x)".into(), ParseOptions::default());
        let mut e = Engine::new_with_filter_set(set);
        e.use_resources(all);
        let js = e.url_cosmetic_resources("https://a.com/").injected_script;
        assert!(js.contains("return a;") && js.contains("setIt(\"x'y\")"), "{js}");
        assert_eq!(e.url_cosmetic_resources("https://b.com/").injected_script, ""); // not a trusted list
    }
}
