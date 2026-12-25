//! What websites know and may do: their cookies, permissions that end by themselves, sites that are forgotten when
//! their tab closes, the safety check, and hiding or locking the windows.
use super::{pages::{Act, Gone}, *};
use std::cell::Cell;

/// How long "Allow for one hour" is.
const HOUR: u64 = 3600;

thread_local! {
    /// Permissions that end by themselves: site, kind and until when.
    static LENT: RefCell<Vec<Entry>> = RefCell::default();
    /// The private windows open only after Windows has checked who is there.
    static LOCKED: Cell<bool> = const { Cell::new(false) };
    /// Windows is asking right now.
    static ASKING: Cell<bool> = const { Cell::new(false) };
    /// Everything was hidden and silenced at once.
    static HUSHED: Cell<bool> = const { Cell::new(false) };
}

pub fn locked() -> bool {
    LOCKED.get()
}

/// The cookies of one site: how many there are and what they are called.
pub(super) struct Jar {
    site: String,
    names: Vec<String>,
}

/// One entry for each site, the ones with most cookies first.
fn jars(list: Vec<(String, String)>) -> Vec<Jar> {
    let mut all: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for (domain, name) in list {
        all.entry(domain.trim_start_matches('.').trim_start_matches("www.").to_lowercase()).or_default().push(name);
    }
    let mut out: Vec<Jar> = all.into_iter().map(|(site, names)| Jar { site, names }).collect();
    out.sort_by_key(|j| std::cmp::Reverse(j.names.len()));
    out
}

impl App {
    // ---- cookies ----

    pub(super) fn cookies_known(&mut self, list: Vec<(String, String)>) {
        self.jars = jars(list);
        self.job_done();
        self.refill();
    }

    pub(super) fn ask_cookies(&mut self) {
        self.with_page(Page::list_cookies);
    }

    pub(super) fn cookie_rows(&self, w: &[String]) -> Vec<Row> {
        self.jars.iter().filter(|j| pages::matches(w, &j.site, &j.names.join(" "))).map(|j| {
            let stays = sites::with(|s| s.all(sites::STAY)).iter().any(|s| s.trim_start_matches("www.") == j.site);
            let mut note = format!("{}: {}", many(j.names.len(), "cookie"), j.names.iter().take(6).map(|n| menus::clip(n)).collect::<Vec<_>>().join(", "));
            if stays {
                note = format!("Kept when clearing. {note}");
            }
            Row { badge: pages::initial(&j.site), gone: Some(Gone::Cookies(j.site.clone())), ..Row::new(&j.site, note, Act::Site(format!("https://{}/", j.site))) }
        }).collect()
    }

    pub(super) fn drop_cookies(&mut self, site: String) {
        self.jars.retain(|j| j.site != site);
        self.say(format!("Deleted the cookies of {site}."));
        self.with_page(move |p| p.drop_cookies(site));
        self.refill();
    }

    // ---- forgetting ----

    /// The last tab of a site closed that the user wants forgotten.
    pub(super) fn forget_left(&mut self, url: &str, jar: u8) {
        let name = host(url).to_string();
        if self.store.private || name.is_empty() || !sites::with(|s| s.has(url, sites::FORGET)) || self.somewhere(&name, jar) {
            return;
        }
        let at = site::origin(url);
        if !self.brief(jar) {
            self.in_jar(jar, move |p| p.forget_site(&at));
        }
        self.store.change_history(|list| list.retain(|e| host(&e.url) != name));
        self.closed.retain(|e| host(&e.url) != name);
        self.save_closed();
        self.refill();
    }

    /// Whether any window has a tab of this site in this container.
    fn somewhere(&self, name: &str, jar: u8) -> bool {
        let here = |a: &App| a.tabs.iter().any(|t| t.jar == jar && host(&t.url) == name);
        here(self) || frames::find(|_, a| here(a).then_some(())).is_some()
    }

    /// What the last run had no time for: the sites whose tab was closed with the window, and lent permissions.
    pub(super) fn finish_forgetting(&mut self) {
        for name in sites::with(|s| s.all(sites::FORGET)) {
            if self.store.history.iter().any(|e| host(&e.url) == name) {
                // the history doesn't say in which container it was
                for jar in self.all_jars() {
                    self.forget_left(&format!("https://{name}/"), jar);
                }
            }
        }
        LENT.set(self.store.read("lent.txt"));
        self.take_back(u64::MAX);
    }

    // ---- permissions for an hour ----

    pub(super) fn lend(&mut self, site: &str, kind: i32, jar: u8) {
        LENT.with_borrow_mut(|l| l.push(Entry { time: now() + HOUR, place: jar.to_string(), ..Entry::new(site, kind.to_string()) }));
        self.keep_lent();
        self.say("Allowed for one hour, or until Aqualite closes.".into());
    }

    /// End the ones whose time was before `now`.
    pub(super) fn take_back(&mut self, now: u64) {
        let over: Vec<Entry> = LENT.with_borrow_mut(|l| l.extract_if(.., |e| e.time <= now).collect());
        if over.is_empty() {
            return;
        }
        self.keep_lent();
        for jar in self.all_jars() {
            let own: Vec<Entry> = over.iter().filter(|e| e.place.parse().unwrap_or(0) == jar).cloned().collect();
            if !own.is_empty() {
                self.in_jar(jar, move |p| own.iter().for_each(|e| p.permit(e.title.parse().unwrap_or(0), &e.url, None)));
            }
        }
    }

    fn keep_lent(&self) {
        if !self.store.private {
            LENT.with_borrow_mut(|l| {
                self.store.late("lent.txt", l);
                self.store.save("lent.txt", l);
            });
        }
    }

    // ---- the safety check ----

    pub(super) fn check_rows(&self) -> Vec<Row> {
        use Setting::*;
        let mut out = vec![];
        let good = [(Ads, 1), (Trackers, 1), (Https, 1), (CleanLinks, 1), (Hops, 1), (Guard, 1), (Lookalike, 1), (Update, 1)];
        let (fine, not): (Vec<_>, Vec<_>) = good.into_iter().partition(|(s, v)| self.setting(*s) == *v);
        pages::group(&mut out, "Better switched on", not.into_iter().map(|x| self.setting_row(x.0)).collect());
        let lists = std::fs::metadata(self.dir.join("filters.dat")).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map(|a| a.as_secs() / 86_400);
        let lists = match lists {
            None => "Not there yet".into(),
            Some(0) => "From today".into(),
            Some(n) => format!("{} old", many(n as usize, "day")),
        };
        let word = |w| sites::with(|s| s.all(w)).len();
        let risky = [(word(sites::HTTP), "allowed without a secure address"), (word(sites::POPUPS), "may open pop-ups"), (shield::with(|s| s.allowed()).len(), "may show ads")];
        let risky: Vec<String> = risky.into_iter().filter(|r| r.0 > 0).map(|r| format!("{} {}", many(r.0, "site"), r.1)).collect();
        let on = self.store.extensions.iter().filter(|e| e.on).count();
        pages::group(&mut out, "Worth a look", vec![
            Row::button("Site permissions", if risky.is_empty() { "Camera, location, notifications and more".into() } else { risky.join(", ") }, "Show", Action::Permissions),
            Row::button("Cookies", "Which sites keep something here", "Show", Action::CookiesPage),
            Row::button("Extensions", if on == 0 { "None".into() } else { format!("{} can read pages you open", many(on, "extension")) }, "Show", Action::ManageExtensions),
            Row::button("Block lists", lists, "Refresh", Action::RefreshLists),
            Row::button("Engine", format!("WebView2 {}. Windows keeps it up to date", web::engine_version()), "Check now", Action::Update),
        ]);
        pages::group(&mut out, "In order", fine.into_iter().map(|x| self.setting_row(x.0)).collect());
        out
    }

    // ---- hiding and locking ----

    pub(super) fn hushed(&self) -> bool {
        HUSHED.get()
    }

    /// A window is back, so sound may be too.
    pub(super) fn unhush(&mut self) {
        if HUSHED.get() && !self.minimised() {
            HUSHED.set(false);
            self.sound_again();
            frames::push_others(|| Ev::SoundAgain);
        }
    }

    pub(super) fn sound_again(&self) {
        self.tabs.iter().for_each(|t| self.apply_sound(t.id));
    }

    pub(super) fn who_is_there(&mut self, ok: bool) {
        ASKING.set(false);
        if ok && LOCKED.replace(false) {
            self.between(Between::Unlocked);
        }
    }
}

/// All windows out of sight, and nothing to hear.
pub(super) fn hide_all() {
    HUSHED.set(true);
    for h in frames::all() {
        frames::change(h, |a| a.sound_again());
        let _ = unsafe { ShowWindow(h, SW_MINIMIZE) };
    }
}

/// Put the private windows away until Windows has checked who wants them back.
pub(super) fn lock(from: HWND) {
    if !system::can_ask_who() {
        return tell("Windows can't check who you are yet. Set up a PIN, a fingerprint or your face in the Windows settings under \"Sign-in options\" first.".into());
    }
    LOCKED.set(true);
    hide_all();
    for h in frames::all() {
        system::no_preview(h, true);
    }
    frames::push_to(from, Ev::Repaint);
}

pub(super) fn unlock(from: HWND) {
    if !ASKING.replace(true) {
        let to = from.0 as isize;
        crate::in_background(from, move || Some(News::Who(system::ask_who(HWND(to as _)))));
    }
}

pub(super) fn show_all() {
    for h in frames::all() {
        system::no_preview(h, false);
        let _ = unsafe { ShowWindow(h, SW_RESTORE) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_by_site() {
        let c = |a: &str, b: &str| (a.to_string(), b.to_string());
        let j = jars(vec![c(".b.com", "x"), c("www.a.com", "s"), c("a.com", "t"), c("shop.a.com", "u")]);
        let got: Vec<(&str, usize)> = j.iter().map(|j| (&*j.site, j.names.len())).collect();
        assert_eq!(got, [("a.com", 2), ("b.com", 1), ("shop.a.com", 1)]);
    }
}
