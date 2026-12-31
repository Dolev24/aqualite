//! Everything that talks to WebView2. Handlers only translate what happened into an `Ev`.
use crate::{settings::Setting, app::{Action, Ev, How, Input, Item, JAR_WORDS, Tool, Typed}, commands::{page_first, shortcut}, dark::{Asked, Dark}, ext::{Installed, store_id}, frames::{here, push, push_to}, shield, sites, store::host, tools, twitch};
use std::{cell::{Cell, RefCell}, hash::{BuildHasher, Hasher}, path::{Path, PathBuf}, rc::Rc, sync::LazyLock};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::{E_POINTER, HWND, POINT, RECT},
        Graphics::{Gdi::{ClientToScreen, HBITMAP}, GdiPlus::{GdipCreateBitmapFromFile, GpBitmap, GdipCreateBitmapFromScan0, GdipCreateBitmapFromStream, GdipCreateImageAttributes, GdipDeleteGraphics, GdipDisposeImageAttributes, GdipDrawImageRectRectI, GdipGetImageGraphicsContext, GdipSetImageAttributesWrapMode, GdipSetInterpolationMode, GdipSetPixelOffsetMode, InterpolationModeHighQualityBicubic, PixelOffsetModeHalf, UnitPixel, WrapModeTileFlipXY, GdipCreateHBITMAPFromBitmap, GdipBitmapGetPixel, GdipBitmapSetPixel, GdipCreateHICONFromBitmap, GdipDisposeImage, GdipGetImageHeight, GdipGetImageWidth, Status}},
        System::Com::IStream,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::HICON},
    },
    core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR, Result, w},
};

/// Where the hidden page that translates finds its files: a folder on this PC, not a website.
const TRANSLATOR: &str = "https://translate.aqualite.example/";

/// Every window has a page that shows extension pop-ups. Those are numbered from here on, tabs from 1.
pub const PANELS: u32 = 1 << 31;

pub fn is_panel(id: u32) -> bool {
    id >= PANELS
}

/// Runs in every page, but does nothing outside the store. The button keeps the store's own look;
/// it is known by its place in the page, or by its text in case that changes.
const STORE_BUTTON: &str = r#"(()=>{if(location.host!='chromewebstore.google.com'||window!=top)return;
const find=n=>{const b=n?.closest?.('button');return b&&location.pathname.includes('/detail/')&&(b.getAttribute('jsname')=='wQO0od'||/Chrome/.test(b.innerText))?b:null};
const say=(b,t)=>{const s=b.querySelector('[jsname=V67aGc]');if(s&&s.textContent!=t)s.textContent=t};
const name=()=>{for(const b of document.querySelectorAll('button[jsname=wQO0od]'))if(!b.dataset.busy)say(b,'Add to Aqualite')};
addEventListener('click',e=>{const b=find(e.target);if(!b)return;e.preventDefault();e.stopImmediatePropagation();
if(!e.isTrusted||b.dataset.busy)return;b.dataset.busy=1;say(b,'One moment...');chrome.webview.postMessage('aqualite-add');
setTimeout(()=>{delete b.dataset.busy;name()},4000)},true);
new MutationObserver(name).observe(document,{childList:true,subtree:true})})()"#;

/// Runs in every page and frame. Pages could send these words themselves, so none of them may do more than
/// keep a tab awake, show a notice, or answer a question we asked first.
/// "typed": something was typed into a field. "typed-deep": into one that `check_unsaved` can't look into.
/// "used" and "unused": what the page did with a key it was offered first.
const REPORTS: &str = r#"(()=>{const say=t=>window.chrome?.webview?.postMessage(t);let told;
addEventListener('input',e=>{if(!e.isTrusted)return;const w=window!=top||e.composedPath()[0]!=e.target?'typed-deep':'typed';if(told!=w&&told!='typed-deep')say(told=w)},true);
addEventListener('keydown',e=>{if(e.isTrusted&&e.ctrlKey&&!e.repeat)setTimeout(()=>say(e.defaultPrevented||e.cancelBubble?'used':'unused'))});
addEventListener('pageshow',e=>{if(!e.persisted)return;if(told)say(told);if(window==top)say('kept')});
let last;for(const n of['pointerdown','click','auxclick','keydown'])addEventListener(n,e=>{const key=n=='keydown';if(!e.isTrusted||key&&/^(Control|Shift|Alt|Meta)$/.test(e.key))return;
const how=e.button==1?'middle':e.ctrlKey&&(!key||e.key=='Enter')?e.shiftKey?'both':'ctrl':'plain';if(n=='pointerdown'||e.key=='Enter'||how!=last)say('click-'+(last=how))},true)})()"#;

/// Refuse pop-ups nobody clicked for before they reach WebView2: while it handles one, requests already
/// under way ignore our "blocked" answer and ads get through. The first word is the list of sites that may.
const POPUPS: &str = r#"if(!SITES.includes(location.hostname)){const o=window.open;window.open=function(...a){
if(navigator.userActivation.isActive)return o.apply(this,a);say('popup');return null}}"#;

const NO_AUTOPLAY: &str = r#"if(location.host!='player.twitch.tv'||location.hash!='MARK'){const P=HTMLMediaElement.prototype,p=P.play,ok=()=>navigator.userActivation.hasBeenActive;
P.play=function(){return ok()?p.call(this):Promise.reject(new DOMException('play() needs a click first','NotAllowedError'))};
addEventListener('play',e=>{if(!ok()&&e.target instanceof HTMLMediaElement)e.target.pause()},true)}"#;

/// Pause muted autoplay videos when a tab goes into the background, and resume them on return.
/// Never touches audible videos, audio elements, Picture-in-Picture, the Twitch waiting player, or a camera or call:
/// some sites send on what such a video shows.
const PAUSE_MUTED: &str = r#"document.addEventListener('visibilitychange',()=>{if(location.host=='player.twitch.tv')return;if(document.hidden){for(const v of document.querySelectorAll('video'))if(!v.paused&&!v.srcObject&&(v.muted||v.volume==0)&&document.pictureInPictureElement!=v){v.__aqP=1;v.pause()}}else{for(const v of document.querySelectorAll('video'))if(v.__aqP){delete v.__aqP;v.play().catch(()=>{})}}})"#;

/// Speculative loading on hover: preconnects cross-origin HTTPS links (DNS+TCP+TLS only) on pointer enter,
/// and fetches a page of this site, only its text, once the mouse rests on a link to it: none of its scripts run before the click.
/// Not what does something when it is fetched, or is a file. A site that swaps its pages with a script of its own has no use for it.
const LINKS: &str = r#"(()=>{const orig=location.origin,pc=new Set;
document.addEventListener('pointerenter',ev=>{const a=ev.target?.closest?.('a[href]');if(!a)return;
try{const u=new URL(a.href);if(u.protocol=='https:'&&u.origin!=orig&&!pc.has(u.origin)&&pc.size<6){
pc.add(u.origin);const l=document.createElement('link');l.rel='preconnect';l.href=u.origin;document.head?.append(l);
setTimeout(()=>{l.remove();pc.delete(u.origin)},15000)}}catch{}},true);
if(['x.com','www.twitch.tv','www.youtube.com'].includes(location.host))return;
const own=[...document.scripts].some(s=>s.type=='speculationrules');if(own)return;
const e=document.createElement('script');e.type='speculationrules';
const words='RISKY'.split(',').map(w=>`[href*="${w}" i]`);
const files='zip,7z,rar,gz,exe,msi,iso,dmg,apk,img,bin,pdf,epub,mp3,mp4,mkv,csv,xlsx,docx,pptx,torrent'.split(',').map(w=>`[href$=".${w}" i]`);
e.textContent=JSON.stringify({prefetch:[{source:'document',where:{and:[{href_matches:'/*'},{not:{selector_matches:['[href*="?"]','[download]','[rel~=nofollow]','[onclick]',...words,...files].join()}}]},eagerness:'moderate'}]});
document.head?.append(e);const at=location.pathname;
navigation.addEventListener('currententrychange',c=>{if(c.navigationType=='push'&&location.pathname!=at)e.remove()})})()"#;

const UNDERLINE: &str = "{const s=new CSSStyleSheet;s.replaceSync('a[href]{text-decoration:underline!important}');document.adoptedStyleSheets.push(s)}";

const GPC: &str = "Object.defineProperty(Navigator.prototype,'globalPrivacyControl',{get:()=>true,configurable:true,enumerable:true});";

/// The right button held while the mouse goes one way.
const GESTURES: &str = r#"{let s,stop=0;addEventListener('mousedown',e=>{s=e.isTrusted&&e.button==2?[e.screenX,e.screenY]:null},true);
addEventListener('mouseup',e=>{if(!s||e.button!=2||!e.isTrusted)return;const x=e.screenX-s[0],y=e.screenY-s[1];s=null;if(Math.max(Math.abs(x),Math.abs(y))<80)return;
stop=Date.now();say('gesture-'+(Math.abs(x)>Math.abs(y)?x<0?'left':'right':y<0?'up':'down'))},true);
addEventListener('contextmenu',e=>{if(Date.now()-stop<500){e.preventDefault();e.stopImmediatePropagation()}},true)}"#;

/// The right button held: a click with the left one goes back, the wheel changes tabs. The left one held: a right click goes forward.
/// The menu that the right button brings when it comes up is not wanted then, see `HUSH`.
const ROCKERS: &str = r#"{let k=0,w=0;const end=e=>{e.preventDefault();e.stopImmediatePropagation()};
addEventListener('mousedown',e=>{k=e.isTrusted&&e.buttons==3;if(k){end(e);say(e.button?'rock-right':'rock-left')}},true);
for(const n of['click','auxclick'])addEventListener(n,e=>{if(k)end(e)},true);
addEventListener('wheel',e=>{if(e.isTrusted&&e.buttons==2&&Date.now()-w>150){w=Date.now();say(e.deltaY>0?'wheel-next':'wheel-back')}},{capture:true,passive:true})}"#;

/// Letters that do something while nothing is being typed.
const LETTERS: &str = r#"addEventListener('keydown',e=>{const t=e.composedPath()[0],w={z:'back',x:'forward',1:'previous',2:'next',r:'reload',t:'tab'}[e.key];if(w&&e.isTrusted&&!e.repeat&&!e.ctrlKey&&!e.altKey&&!e.metaKey&&!e.defaultPrevented&&!/^(input|textarea|select)$/i.test(t.tagName)&&!t.isContentEditable&&document.designMode!='on')say('letter-'+w)})"#;

/// A bold line around what the keyboard is on.
const OUTLINE: &str = "{const s=new CSSStyleSheet;s.replaceSync(':focus-visible{outline:3px solid #4cc6c0!important;outline-offset:2px!important;box-shadow:0 0 0 6px #10151d!important}');document.adoptedStyleSheets.push(s)}";

/// JSON on lines of its own and in colours. Only spaces are added: every number and text stays as it was sent.
const JSON: &str = r#"if(window==top&&/[/+]json$/.test(document.contentType))addEventListener('DOMContentLoaded',()=>{const p=document.querySelector('pre');if(!p||p.textContent.length>3e6)return;
const t=p.textContent;try{JSON.parse(t)}catch{return}
const out=document.createElement('pre');let n=0;const add=(s,c)=>{if(c){const b=document.createElement('span');b.style.color=c;b.textContent=s;out.append(b)}else out.append(s)},line=()=>'\n'+'  '.repeat(n);
const all=t.match(/"(?:[^"\\]|\\.)*"|[{}\[\],:]|[^\s{}\[\],:"]+/g)||[];
all.forEach((x,i)=>{const e=all[i+1];if(x=='{'||x=='['){n++;add(x+(e=='}'||e==']'?'':line()))}else if(x=='}'||x==']'){n--;add((all[i-1]=='{'||all[i-1]=='['?'':line())+x)}else if(x==',')add(x+line());else if(x==':')add(': ');else add(x,x[0]!='"'?'light-dark(#a33c00,#ffb37a)':e==':'?'light-dark(#0b5cad,#8cc4ff)':'light-dark(#1a6b2a,#9ad89f)')});
out.style.cssText='white-space:pre-wrap;overflow-wrap:anywhere;font:13px/1.5 Consolas,monospace;margin:12px';document.documentElement.style.colorScheme='light dark';document.body.replaceChildren(out)})"#;

/// The page put something on the clipboard by itself. What it was, we look up there.
const GUARD: &str = r#"{const c=window.Clipboard?.prototype;for(const k of['writeText','write']){const f=c?.[k];if(f)c[k]=function(...a){const r=f.apply(this,a);r.then(()=>say('copied'),()=>{});return r}}
addEventListener('copy',e=>{if(!String(getSelection()))setTimeout(()=>say('copied'),50)},true)}"#;

/// "/" looks for something on the page, unless it is typed in a field or the page uses it itself.
const SLASH: &str = r#"addEventListener('keydown',e=>{const t=e.composedPath()[0];if(e.key=='/'&&!e.ctrlKey&&!e.altKey&&!e.metaKey&&!e.defaultPrevented&&!/^(input|textarea|select)$/i.test(t.tagName)&&!t.isContentEditable){e.preventDefault();say('find')}})"#;

/// A small button that copies, beside words selected with the mouse.
const COPY: &str = include_str!("copy.js");

const FONTS: [&str; 5] = ["", "Segoe UI", "Verdana", "Georgia", "Comic Sans MS"];
/// Not where letters stand for pictures, or have to line up.
const FONT: &str = "{const s=new CSSStyleSheet;s.replaceSync(':not(i,:is(pre,code,kbd,samp),:is(pre,code,kbd,samp) *,svg *,math *,[class*=icon i],[class*=symbol i],[class*=fa-],[class*=glyph i]){font-family:\"FACE\",sans-serif!important}');document.adoptedStyleSheets.push(s)}";

/// Changes with each start, so that two visits can't be told to be from the same PC.
static SEED: LazyLock<u32> = LazyLock::new(|| std::hash::RandomState::new().build_hasher().finish() as u32 >> 1);

/// The same answers as many other PCs give, and pictures drawn by a page a tiny bit different on each site.
const BLEND: &str = include_str!("blend.js");

/// Websites that can write a mail; `%s` is the whole mail link.
const MAIL: [&str; 4] = ["", "https://mail.google.com/mail/?extsrc=mailto&url=%s", "https://outlook.live.com/mail/0/deeplink/compose?mailtouri=%s", "https://compose.mail.yahoo.com/?To=%s"];

thread_local! {
    /// No notifications for now.
    pub static QUIET: Cell<bool> = const { Cell::new(false) };
}

/// The settings that pages need. A copy of what `App` keeps, for the handlers.
#[derive(Clone, Default, PartialEq)]
pub struct Options {
    pub private: bool,
    pub passwords: bool,
    pub forms: bool,
    pub gpc: bool,
    pub no_autoplay: bool,
    pub underline: bool,
    pub gestures: bool,
    pub letters: bool,
    pub outline: bool,
    pub json: bool,
    pub guard: bool,
    pub slash: bool,
    pub copy: bool,
    /// Place in `FONTS`.
    pub font: usize,
    pub hops: bool,
    /// Fewer details for sites to recognise this PC by.
    pub blend: bool,
    /// Whether a page may have keys that mean something to the browser too.
    pub site_keys: bool,
    /// Which website opens mail links, see `MAIL`.
    pub mail: usize,
    pub https: bool,
    pub clean: bool,
    /// Links that open a tab leave the user where they are.
    pub behind: bool,
    /// Fetch what the mouse rests on.
    pub ahead: bool,
    pub notify: bool,
    pub dev_tools: bool,
    pub ask_save: bool,
    /// The dark reader is on, and the version of what was chosen for it.
    pub darken: bool,
    pub dark_version: u32,
    /// All websites without colours.
    pub grey: bool,
    /// From `cursor::for_pages`.
    pub cursor: String,
    pub trim: bool,
    /// Basic, balanced or strict.
    pub tracking: usize,
    /// For sites that have both.
    pub dark: bool,
    /// The colour of the window, for a page that has nothing to draw yet.
    pub bar: u32,
    /// Where files go; empty for Windows' own folder.
    pub downloads: String,
    /// Name of the search engine, for the right-click menu.
    pub engine: String,
}

thread_local! {
    static OPTIONS: RefCell<Options> = RefCell::default();
    /// Goes up when they change.
    static VERSION: Cell<u32> = const { Cell::new(0) };
    /// Last options version synced to each profile jar (avoids repeating profile-wide COM setters on every tab).
    static PROFILE_SYNCED: RefCell<std::collections::HashMap<u8, u32>> = RefCell::default();
    static ENGINE: RefCell<Option<ICoreWebView2Environment>> = const { RefCell::new(None) };
    static STARTING: Cell<bool> = const { Cell::new(false) };
    /// Windows has brought a newer engine than the one that runs.
    pub static NEWER: Cell<bool> = const { Cell::new(false) };
}

/// Combined static scripts registered once per tab instead of four separate COM calls.
static BASE_PANEL: LazyLock<HSTRING> = LazyLock::new(|| {
    let twitch_low = format!("(()=>{{if(location.host!='player.twitch.tv'||location.hash!='{}')return;const g=Storage.prototype.getItem;\
        Storage.prototype.getItem=function(k){{return k=='video-quality'?'{{\"default\":\"160p30\"}}':g.call(this,k)}}}})()", twitch::MARK);
    HSTRING::from(format!("{REPORTS};\n{twitch_low};\n{STORE_BUTTON}"))
});

static BASE_TAB: LazyLock<HSTRING> = LazyLock::new(|| {
    let twitch_low = format!("(()=>{{if(location.host!='player.twitch.tv'||location.hash!='{}')return;const g=Storage.prototype.getItem;\
        Storage.prototype.getItem=function(k){{return k=='video-quality'?'{{\"default\":\"160p30\"}}':g.call(this,k)}}}})()", twitch::MARK);
    let vol = include_str!("volume.js").replace("TOKEN", &TOKEN);
    HSTRING::from(format!("{REPORTS};\n{twitch_low};\n{STORE_BUTTON};\n{PAUSE_MUTED};\n{vol}"))
});

/// The page engine, which all windows share. Empty until it has started.
pub fn engine() -> Option<ICoreWebView2Environment> {
    ENGINE.with_borrow(Clone::clone)
}

/// It has started, or it is gone.
pub fn engine_is(env: Option<ICoreWebView2Environment>) {
    STARTING.set(false);
    if env.is_none() {
        PROFILE_SYNCED.with_borrow_mut(|m| m.clear());
    }
    ENGINE.set(env);
}

/// Nothing may start until `engine_is` is told that the old one has ended: it would only join that one.
pub fn engine_leaves() {
    ENGINE.set(None);
    PROFILE_SYNCED.with_borrow_mut(|m| m.clear());
    STARTING.set(true);
}

pub fn option<R>(f: impl FnOnce(&Options) -> R) -> R {
    OPTIONS.with_borrow(f)
}

/// Returns the version of the options, by which a window knows whether its pages have them.
pub fn set_options(o: Options) -> u32 {
    if option(|old| *old != o) {
        OPTIONS.set(o);
        VERSION.set(VERSION.get() + 1);
    }
    VERSION.get()
}

/// What runs in each page before its own scripts, depending on the settings.
fn prefs(o: &Options) -> String {
    let allowed = serde_json::Value::from(sites::with(|s| s.all(sites::POPUPS))).to_string();
    let parts = [(true, POPUPS.replace("SITES", &allowed)), (o.no_autoplay, NO_AUTOPLAY.replace("MARK", twitch::MARK)), (o.underline, UNDERLINE.into()),
        (o.gpc, GPC.into()), (o.gestures, GESTURES.into()), (o.gestures, ROCKERS.into()), (o.letters, LETTERS.into()), (o.outline, OUTLINE.into()), (o.json, JSON.into()), (o.guard, GUARD.into()), (o.slash, SLASH.into()), (o.copy, COPY.into()), (o.font > 0, FONT.replace("FACE", FONTS[o.font.min(FONTS.len() - 1)])), (o.blend, BLEND.replace("SEED", &(*SEED).to_string()))];
    let on: String = parts.into_iter().filter(|p| p.0).map(|p| format!("try{{{}}}catch{{}}\n", p.1)).collect();
    format!("(()=>{{const say=t=>window.chrome?.webview?.postMessage(t);\n{on}}})()")
}

/// Addresses on this PC or at home, which can't have a certificate.
pub fn at_home(url: &str) -> bool {
    let h = host(url).to_ascii_lowercase();
    !h.contains('.') || h.starts_with('[') || h.parse::<std::net::Ipv4Addr>().is_ok()
        || [".localhost", ".local", ".lan", ".test", ".internal", ".home.arpa"].iter().any(|e| h.ends_with(e))
}

/// The same address over https, if it should be tried first.
pub fn secure(url: &str) -> Option<String> {
    let rest = url.strip_prefix("http://")?;
    let auth = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    (!auth.contains(':') && !at_home(url) && !sites::with(|s| s.has(url, sites::HTTP))).then(|| format!("https://{rest}"))
}

/// Where to go in place of `url`: without tracking codes, and encrypted.
fn better(url: &str, o: &Options) -> Option<String> {
    let hop = if o.hops { tools::skip_hops(url) } else { None };
    let clean = if o.clean { tools::clean_url(hop.as_deref().unwrap_or(url)) } else { hop.unwrap_or_else(|| url.into()) };
    let to = if o.https { secure(&clean) } else { None }.unwrap_or(clean);
    (to != url).then_some(to)
}

/// One running page.
pub struct Page {
    pub id: u32,
    jar: u8,
    pub ctrl: ICoreWebView2Controller,
    pub wv: ICoreWebView2,
    sound: Rc<Sound>,
    /// The registered `prefs` script.
    prefs: Script,
    pub dark: Rc<Dark>,
    pub cursor: crate::cursor::Shown,
}

/// Name of a script that runs in every document to come, so that it can be taken away again.
pub type Script = Rc<RefCell<Option<HSTRING>>>;

/// What it takes to change the volume of a page: a script in each frame (`volume.js`) does the work.
struct Sound {
    factor: Cell<f64>,
    /// Which of the tones in `volume.js`; it goes along as tens.
    tone: Cell<u8>,
    frames: RefCell<Vec<ICoreWebView2Frame2>>,
    /// Sets the volume in documents still to come.
    script: Script,
}

/// Name of the way into `volume.js`, a new one each start so no page can know it.
pub static TOKEN: LazyLock<String> = LazyLock::new(|| format!("{:016x}", std::hash::RandomState::new().build_hasher().finish()));

impl Sound {
    fn js(&self) -> String {
        // in frames from other sites this can run before `volume.js`, which then finds the number
        format!("(s=>{{window[s]?.call?window[s]({0}):window[s]={0}}})(Symbol.for('{1}'))", self.factor.get() + 10. * self.tone.get() as f64, *TOKEN)
    }

    /// Remember a new frame, and those that open inside it later.
    fn add_frame(self: &Rc<Self>, args: Option<ICoreWebView2FrameCreatedEventArgs>, id: u32) -> Result<()> {
        let frame = unsafe { args.ok_or(E_POINTER)?.Frame()? };
        let mut t = 0i64;
        if let Ok(f) = frame.cast::<ICoreWebView2Frame7>() {
            let me = Rc::downgrade(self);
            unsafe {
                f.add_FrameCreated(&FrameChildFrameCreatedEventHandler::create(Box::new(move |_, args| {
                    me.upgrade().map_or(Ok(()), |me| me.add_frame(args, id))
                })), &mut t)?;
            }
        }
        let frame: ICoreWebView2Frame2 = frame.cast()?;
        unsafe {
            frame.add_WebMessageReceived(&FrameWebMessageReceivedEventHandler::create(Box::new(move |frame, args| {
                if let Some(a) = args {
                    let word = text(|p| a.TryGetWebMessageAsString(p));
                    match Asked::read(&word, frame.and_then(|f| f.cast().ok())) {
                        Some(asked) => push(Ev::Dark(id, asked)),
                        None => heard(id, &word),
                    }
                }
                Ok(())
            })), &mut t)?;
        }
        let mut frames = self.frames.borrow_mut();
        frames.retain(|f| !flag(|b| unsafe { f.IsDestroyed(b) }));
        frames.push(frame);
        Ok(())
    }
}

/// A download that waits for a place to be saved in.
pub struct Asking {
    args: ICoreWebView2DownloadStartingEventArgs,
    deferral: ICoreWebView2Deferral,
}

impl Asking {
    /// Without a place the download is called off.
    pub fn answer(self, to: Option<&Path>) {
        unsafe {
            let _ = match to {
                Some(p) => self.args.SetResultFilePath(&HSTRING::from(p)),
                None => self.args.SetCancel(true),
            };
            let _ = self.deferral.Complete();
        }
    }
}

/// What a site was allowed or refused.
#[derive(Clone, PartialEq, Debug)]
pub struct Permit {
    pub kind: i32,
    pub site: String,
    pub allowed: bool,
}

/// The permissions we have words for.
pub const PERMITS: [(COREWEBVIEW2_PERMISSION_KIND, &str); 11] = [
    (COREWEBVIEW2_PERMISSION_KIND_CAMERA, "Camera"),
    (COREWEBVIEW2_PERMISSION_KIND_MICROPHONE, "Microphone"),
    (COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION, "Location"),
    (COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS, "Notifications"),
    (COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ, "Reading the clipboard"),
    (COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS, "Several downloads at once"),
    (COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE, "Changing files"),
    (COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS, "Motion sensors"),
    (COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS, "List of fonts"),
    (COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES, "Music devices"),
    (COREWEBVIEW2_PERMISSION_KIND_WINDOW_MANAGEMENT, "Placing windows"),
];

pub fn permit_name(kind: i32) -> &'static str {
    PERMITS.iter().find(|p| p.0.0 == kind).map_or("Something else", |p| p.1)
}

/// One process of the engine: its id, whether it is a renderer, the top-level pages in it,
/// and the top-level pages that own subframes hosted in it.
pub struct Process {
    pub id: u32,
    pub renderer: bool,
    pub pages: Vec<String>,
    pub owners: Vec<String>,
}

/// A page asked for a new window; WebView2 waits until we give it one.
pub struct Popup {
    pub opener: u32,
    /// The container of the opener.
    pub jar: u8,
    pub url: String,
    /// The page wants it to be a small window: left, top, width and height, as far as it says.
    pub size: Option<[i32; 4]>,
    /// A whole window for it, with tabs: Shift was down.
    pub full: bool,
    args: ICoreWebView2NewWindowRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
}

/// For the window that tab or panel `id` is in, whichever that is by then.
pub fn push_for(id: u32, ev: Ev) {
    push(Ev::For(id, Box::new(ev)));
}

pub fn text(f: impl FnOnce(*mut PWSTR) -> Result<()>) -> String {
    let mut p = PWSTR::null();
    if f(&mut p).is_ok() { take_pwstr(p) } else { String::new() }
}

pub fn flag(f: impl FnOnce(*mut BOOL) -> Result<()>) -> bool {
    let mut b = BOOL(0);
    f(&mut b).is_ok() && b.as_bool()
}

/// Whether this can be the address of a proxy server, such as "socks5://10.0.0.1:1080".
pub fn good_proxy(text: &str) -> bool {
    let (kind, at) = text.split_once("://").unwrap_or(("http", text));
    let (host, port) = at.rsplit_once(':').unwrap_or(("", ""));
    ["http", "https", "socks4", "socks5"].contains(&kind) && port.parse::<u16>().is_ok_and(|p| p > 0) && !host.is_empty() && host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-[]:".contains(&b))
}

/// "de" or "pt-BR".
pub fn good_language(text: &str) -> bool {
    let mut parts = text.split('-');
    parts.next().is_some_and(|p| (2..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphabetic())) && parts.all(|p| (2..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// What can only be chosen before the engine starts.
pub struct Engine { pub gpu: bool, pub extensions: bool, pub proxy: String, pub language: String }

impl Engine {
    pub fn line(&self) -> String {
        format!("{} {} {} {}", self.gpu as u8, self.extensions as u8, if self.proxy.is_empty() { "-" } else { &self.proxy }, if self.language.is_empty() { "-" } else { &self.language })
    }

    pub fn read(line: &str) -> Self {
        let p: Vec<&str> = line.trim().split(' ').collect();
        let word = |i: usize, fits: fn(&str) -> bool| p.get(i).filter(|w| fits(w)).map_or(String::new(), |w| w.to_string());
        Self { gpu: p.first() != Some(&"0"), extensions: p.get(1) != Some(&"0"), proxy: word(2, good_proxy), language: word(3, good_language) }
    }
}

/// Start the engine, unless that is going on already. Reports `Ev::Env`.
pub fn create_env(dir: &std::path::Path, how: Engine) -> Result<()> {
    if STARTING.get() {
        return Ok(());
    }
    let options = CoreWebView2EnvironmentOptions::default();
    unsafe {
        options.set_are_browser_extensions_enabled(how.extensions);
        // Never --process-per-site: a new tab then waits for every busy tab of the same site.
        // Never --enable-low-end-device-mode: a player may then keep only 30 MB of video instead of 150,
        // and Twitch in 1080p stops for good at the hole that leaves (testing/buffer.py).
        // Low-RAM engine flags: compact V8 heaps,
        // aggressive background timer throttling, PartitionAlloc reclamation, and unused Chromium services off.
        // Back-Forward Cache stays on (one entry per tab) with WebView2's inactive eviction disabled.
        let mut more = concat!(
            "--js-flags=--optimize-for-size,--max-semi-space-size=2",
            // the engine's own updates stay on: they bring the lists of revoked certificates and trackers, and what protected video needs
            " --disable-sync --disable-domain-reliability --disable-default-apps --disable-crash-reporter --disable-breakpad",
            " --enable-features=BackForwardCache,BackForwardCacheSize:cache_size/1/foreground_cache_size/1,",
            "QuickIntensiveWakeUpThrottlingAfterLoading,IntensiveWakeUpThrottling,StopInBackground,",
            "PartitionAllocMemoryReclaimer,PartitionAllocUsePoolOffsetFreelists,TrimOnMemoryPressure",
            " --disable-features=msWebView2SimulateMemoryPressureWhenInactive,SpareRendererForSitePerProcess,",
            "MediaRouter,OptimizationHints,OptimizationGuideModelDownloading,OptimizationTargetPrediction,",
            "AutofillServerCommunication,Translate,LiveCaption,InterestFeedContentSuggestions",
        ).to_string();
        if !how.gpu {
            more += " --disable-gpu";
        }
        if good_proxy(&how.proxy) {
            more += &format!(" --proxy-server={}", how.proxy);
        }
        options.set_additional_browser_arguments(more);
        if good_language(&how.language) {
            options.set_language(how.language);
        }
    }
    let options: ICoreWebView2EnvironmentOptions = options.into();
    let done = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|res, env| {
        if let Some(env) = &env {
            let newer = NewBrowserVersionAvailableEventHandler::create(Box::new(|_, _| {
                push(Ev::NewEngine);
                Ok(())
            }));
            let _ = unsafe { env.add_NewBrowserVersionAvailable(&newer, &mut 0) };
            // AQUALITE_NEW_ENGINE is only for testing: as if one came, once
            thread_local!(static CAME: Cell<bool> = const { Cell::new(false) });
            if std::env::var_os("AQUALITE_NEW_ENGINE").is_some() && !CAME.replace(true) {
                push(Ev::NewEngine);
            }
        }
        push(Ev::Env(res.and_then(|_| env.ok_or(E_POINTER.into()))));
        Ok(())
    }));
    unsafe { CreateCoreWebView2EnvironmentWithOptions(None, &HSTRING::from(dir.join("web").as_path()), &options, &done)? };
    STARTING.set(true);
    Ok(())
}

/// What phones say they are, with the version of the engine.
fn phone_agent(own: &str) -> String {
    let version = own.split("Chrome/").nth(1).and_then(|v| v.split('.').next()).unwrap_or("120");
    format!("Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{version}.0.0.0 Mobile Safari/537.36")
}

/// What the engine says it is by itself.
static OWN_AGENT: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// How the next page of this address is told who we are.
/// True when that changed: the engine uses it from the next address on, not for one that is on its way.
fn set_agent(wv: &ICoreWebView2, url: &str) -> bool {
    let Some(own) = OWN_AGENT.get() else { return false };
    let to = if sites::with(|s| s.has(url, sites::PHONE)) { phone_agent(own) }
        else if sites::with(|s| s.has(url, sites::CHROME)) { own.split(" Edg/").next().unwrap_or(own).into() }
        else { own.clone() };
    unsafe { wv.Settings() }.and_then(|s| s.cast::<ICoreWebView2Settings2>()).is_ok_and(|s| unsafe {
        text(|p| s.UserAgent(p)) != to && s.SetUserAgent(&HSTRING::from(to)).is_ok()
    })
}

/// Of the one that runs, or else the one that would start.
pub fn engine_version() -> String {
    text(|p| unsafe { engine().map_or_else(|| GetAvailableCoreWebView2BrowserVersionString(None, p), |e| e.BrowserVersionString(p)) })
}

pub fn create_page(env: &ICoreWebView2Environment, hwnd: HWND, id: u32, private: bool, jar: u8) -> Result<()> {
    // the name of a container in the engine
    let profile = (jar > 0).then(|| format!("box{jar}"));
    let e = env.clone();
    let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |res, ctrl| {
        let page = res.and_then(|_| ctrl.ok_or(E_POINTER.into())).and_then(|ctrl| {
            let wv = unsafe { ctrl.CoreWebView2()? };
            if let Ok(s) = unsafe { wv.Settings() } {
                let _ = unsafe { s.SetAreHostObjectsAllowed(false) };
            }
            let page = Page { id, jar, ctrl, wv, sound: Rc::new(Sound { factor: Cell::new(1.), tone: Cell::new(0), frames: RefCell::default(), script: Script::default() }), prefs: Script::default(), dark: Rc::new(Dark::default()), cursor: Default::default() };
            page.wire(&e, id, private, jar)?;
            page.apply();
            Ok(page)
        });
        push(Ev::PageReady(id, page));
        Ok(())
    }));
    if !private && profile.is_none() {
        return unsafe { env.CreateCoreWebView2Controller(hwnd, &done) };
    }
    // no falling back to a normal page here: that would quietly leave traces
    unsafe {
        let env = env.cast::<ICoreWebView2Environment10>()?;
        let options = env.CreateCoreWebView2ControllerOptions()?;
        match profile {
            Some(name) if !private => options.SetProfileName(&HSTRING::from(name))?,
            _ => options.SetIsInPrivateModeEnabled(true)?,
        }
        env.CreateCoreWebView2ControllerWithOptions(hwnd, &options, &done)
    }
}

impl Popup {
    /// Only while the opener is still running: WebView2 crashes when it is closed.
    pub fn finish(self, page: Option<&Page>) {
        unsafe {
            if let Some(p) = page {
                let _ = self.args.SetNewWindow(&p.wv);
            }
            let _ = self.args.SetHandled(true);
            let _ = self.deferral.Complete();
        }
    }
}

fn kind(c: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
    match c {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "subdocument",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xmlhttprequest",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
        _ => "other",
    }
}

thread_local! {
    /// When a gesture was made that ends with the right button coming up, maybe over another page.
    static HUSH: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
}

#[derive(Clone, Copy, PartialEq)]
enum Click { Plain, Middle, Ctrl, CtrlShift }

thread_local! {
    /// The last click in a page, for what that page opens because of it.
    static CLICK: Cell<Option<(u32, Click, std::time::Instant)>> = const { Cell::new(None) };
}

/// How long a page may take to open something after a click.
const CLICK_MOST: std::time::Duration = std::time::Duration::from_secs(10);

/// A word from `REPORTS` or `prefs`.
fn heard(id: u32, word: &str) {
    let clicked = |c| CLICK.set(Some((id, c, std::time::Instant::now())));
    match word {
        "copied" => push(Ev::Copied(id)),
        "click-plain" => clicked(Click::Plain),
        "click-middle" => clicked(Click::Middle),
        "click-ctrl" => clicked(Click::Ctrl),
        "click-both" => clicked(Click::CtrlShift),
        "find" => push(Ev::Gesture(id, Action::Find, Setting::Slash)),
        "gesture-left" => push(Ev::Gesture(id, Action::Back, Setting::Gestures)),
        "gesture-right" => push(Ev::Gesture(id, Action::Forward, Setting::Gestures)),
        "gesture-up" => push(Ev::Gesture(id, Action::Reload, Setting::Gestures)),
        "gesture-down" => push(Ev::Gesture(id, Action::NewTab, Setting::Gestures)),
        "rock-left" | "rock-right" | "wheel-back" | "wheel-next" => {
            HUSH.set(Some(std::time::Instant::now()));
            let a = match word { "rock-left" => Action::Back, "rock-right" => Action::Forward, "wheel-back" => Action::PrevTab, _ => Action::NextTab };
            push(Ev::Gesture(id, a, Setting::Gestures));
        }
        "letter-back" => push(Ev::Gesture(id, Action::Back, Setting::Letters)),
        "letter-forward" => push(Ev::Gesture(id, Action::Forward, Setting::Letters)),
        "letter-previous" => push(Ev::Gesture(id, Action::PrevTab, Setting::Letters)),
        "letter-next" => push(Ev::Gesture(id, Action::NextTab, Setting::Letters)),
        "letter-reload" => push(Ev::Gesture(id, Action::Reload, Setting::Letters)),
        "letter-tab" => push(Ev::Gesture(id, Action::NewTab, Setting::Letters)),
        "typed" => push(Ev::Typed(id, Typed::Fields)),
        "typed-deep" => push(Ev::Typed(id, Typed::Hidden)),
        "used" => push(Ev::KeyUsed(id, true)),
        "unused" => push(Ev::KeyUsed(id, false)),
        "popup" => push(Ev::PopupRefused(id)),
        "kept" => push(Ev::Kept(id)),
        _ => {}
    }
}

/// What `popfit.js` says, and which extension said it.
fn fits(from: &str, word: &str) -> Option<(String, [i32; 3])> {
    let of = from.strip_prefix("chrome-extension://")?.split('/').next()?;
    let mut all = word.strip_prefix("fit ")?.split(' ').map(|n| n.parse::<u16>().ok().map(i32::from));
    let fit = [all.next()??, all.next()??, all.next()??];
    all.next().is_none().then(|| (of.into(), fit))
}

/// A picture on disk for the clipboard.
pub fn load_picture(file: &Path) -> Option<HBITMAP> {
    let (mut bmp, mut out) = (std::ptr::null_mut(), HBITMAP::default());
    unsafe {
        if GdipCreateBitmapFromFile(&HSTRING::from(file), &mut bmp) != Status(0) {
            return None;
        }
        let ok = GdipCreateHBITMAPFromBitmap(bmp, &mut out, 0xffffffff) == Status(0);
        GdipDisposeImage(bmp as _);
        ok.then_some(out)
    }
}

fn read_all(from: &IStream) -> Vec<u8> {
    let (mut out, mut part) = (vec![], [0u8; 4096]);
    loop {
        let mut n = 0;
        let _ = unsafe { from.Read(part.as_mut_ptr() as _, part.len() as u32, Some(&mut n)) };
        if n == 0 || out.len() > 1 << 20 {
            return out;
        }
        out.extend(&part[..n as usize]);
    }
}

/// The largest PNG inside an .ico file, which GDI+ can't read; else the file as it is.
fn inner(file: &[u8]) -> &[u8] {
    if !file.starts_with(b"\0\0\x01\0") {
        return file;
    }
    let number = |e: &[u8], at: usize| u32::from_le_bytes([e[at], e[at + 1], e[at + 2], e[at + 3]]) as usize;
    let count = file.get(4).map_or(0, |n| *n as usize);
    file[6.min(file.len())..].chunks_exact(16).take(count)
        .filter_map(|e| Some((if e[0] == 0 { 256 } else { e[0] as u32 }, file.get(number(e, 12)..)?.get(..number(e, 8))?)))
        .filter(|(_, data)| data.starts_with(b"\x89PNG")).max_by_key(|x| x.0).map_or(file, |x| x.1)
}

/// A picture file for GDI+, with its width and height; to be disposed of. Its points are only read later, so one that is
/// tiny as a file and huge as a picture is refused here at no cost. The file has to be there as long as the picture is.
fn picture(file: &[u8]) -> Option<(IStream, *mut GpBitmap, u32, u32)> {
    let file = unsafe { windows::Win32::UI::Shell::SHCreateMemStream(Some(inner(file))) }.filter(|_| !file.is_empty())?;
    let (mut bmp, mut w, mut h) = (std::ptr::null_mut(), 0, 0);
    unsafe {
        if GdipCreateBitmapFromStream(&file, &mut bmp) != Status(0) {
            return None;
        }
        GdipGetImageWidth(bmp as _, &mut w);
        GdipGetImageHeight(bmp as _, &mut h);
        if w as u64 * h as u64 > 2048 * 2048 {
            GdipDisposeImage(bmp as _);
            return None;
        }
    }
    Some((file, bmp, w, h))
}

/// Whether a picture file is so dark that it can't be seen on a dark window, and how wide it is. 0: nothing to see.
pub fn look_of(png: &[u8]) -> (bool, u32) {
    let Some((_file, bmp, w, h)) = picture(png) else { return (false, 0) };
    let (mut seen, mut light, mut bright) = (0u32, 0u32, 0u32);
    unsafe {
        for i in 0..256u32 {
            let mut c = 0u32;
            GdipBitmapGetPixel(bmp, ((i % 16) * w / 16) as i32, ((i / 16) * h / 16) as i32, &mut c);
            if c >> 24 > 128 {
                let by = ((c >> 16 & 255) * 3 + (c >> 8 & 255) * 6 + (c & 255)) / 10;
                (seen, light, bright) = (seen + 1, light + by, bright + (by > 130) as u32);
            }
        }
        GdipDisposeImage(bmp as _);
    }
    // a dark square, or something light on one, can be seen well enough
    ((1..240).contains(&seen) && light / seen < 70 && bright * 20 < seen, if seen > 0 { w } else { 0 })
}

/// An icon of `size` pixels from the bytes of a picture file; an invalid one if that is what they are. It has to be
/// drawn at that size: Windows leaves out pixels when it makes an icon smaller, which looks jagged.
/// `light`: turned from dark to light.
pub fn icon_of(png: &[u8], size: i32, light: bool) -> HICON {
    let mut icon = HICON::default();
    let Some((_file, bmp, w, h)) = picture(png) else { return icon };
    unsafe {
        let (mut fit, mut g, mut edge) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
        let (w, h) = (w.max(1) as i32, h.max(1) as i32);
        let (cx, cy) = ((size * w / w.max(h)).max(1), (size * h / w.max(h)).max(1));
        GdipCreateBitmapFromScan0(size, size, 0, 0x26200a, None, &mut fit); // 32 bits with alpha
        GdipGetImageGraphicsContext(fit as _, &mut g);
        GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        // or the edges mix with the nothing around them
        GdipCreateImageAttributes(&mut edge);
        GdipSetImageAttributesWrapMode(edge, WrapModeTileFlipXY, 0, false);
        GdipDrawImageRectRectI(g, bmp as _, (size - cx) / 2, (size - cy) / 2, cx, cy, 0, 0, w, h, UnitPixel, edge, 0, std::ptr::null_mut());
        GdipDisposeImageAttributes(edge);
        GdipDeleteGraphics(g);
        for i in 0..if light { size * size } else { 0 } {
            let mut c = 0u32;
            GdipBitmapGetPixel(fit, i % size, i / size, &mut c);
            GdipBitmapSetPixel(fit, i % size, i / size, c ^ 0xffffff);
        }
        GdipCreateHICONFromBitmap(fit, &mut icon);
        GdipDisposeImage(fit as _);
        GdipDisposeImage(bmp as _);
    }
    icon
}

impl Page {
    fn wire(&self, env: &ICoreWebView2Environment, id: u32, private: bool, jar: u8) -> Result<()> {
        let wv = &self.wv;
        let mut t = 0i64;
        unsafe {
            let wv22 = wv.cast::<ICoreWebView2_22>()?;
            for pat in [w!("http://*"), w!("https://*")] {
                wv22.AddWebResourceRequestedFilterWithRequestSourceKinds(
                    pat, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL)?;
            }
            self.wire_menu(id)?;
            let env = env.clone();
            wv.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut c = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
                args.ResourceContext(&mut c)?;
                let req = args.Request()?;
                if shield::answer(&env, &args, &req, id, kind(c))? {
                    push(Ev::Blocked(id));
                } else if option(|o| o.gpc) {
                    req.Headers()?.SetHeader(w!("Sec-GPC"), w!("1"))?;
                }
                Ok(())
            })), &mut t)?;
            wv.AddScriptToExecuteOnDocumentCreated(if is_panel(id) { &*BASE_PANEL } else { &*BASE_TAB }, None::<&ICoreWebView2AddScriptToExecuteOnDocumentCreatedCompletedHandler>)?;
            wv.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |wv, args| {
                // any page can send messages: only the store may ask, and the user is always asked after that
                if let Some(a) = args {
                    let from = text(|p| a.Source(p));
                    match text(|p| a.TryGetWebMessageAsString(p)).as_str() {
                        "aqualite-add" if store_id(&from).is_some() => push_for(id, Ev::Do(Action::AddFromStore)),
                        word if is_panel(id) && from.starts_with(TRANSLATOR) => if let Some(answer) = word.strip_prefix("translated ") {
                            push(Ev::Translated(id, answer.into()));
                        },
                        word if is_panel(id) && word.starts_with("fit ") => if let Some((of, fit)) = fits(&from, word) {
                            push(Ev::PanelFits(id, of, fit));
                        },
                        word if word.starts_with("live ") => if word.len() < crate::app::LIVE_MOST {
                            push(Ev::LiveTexts(id, word[5..].into()));
                        },
                        word if word.starts_with("translate ") => push(Ev::TranslateAs(id, word[10..].into())),
                        word if word.starts_with("reader ") => push(Ev::ReaderSet(word[7..].into())),
                        word if word.starts_with("hide ") => push(Ev::HidePart(id, from, word[5..].into())),
                        word => match Asked::read(word, None) {
                            Some(asked) => push(Ev::Dark(id, asked)),
                            None => {
                                heard(id, word);
                                shield::message(wv, id, &from, word);
                            }
                        },
                    }
                }
                Ok(())
            })), &mut t)?;
            wv.add_FrameNavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |wv, args| {
                if let (Some(wv), Some(a)) = (wv, args) {
                    shield::starting(&wv, id, &a, true);
                }
                Ok(())
            })), &mut t)?;
            if let Ok(s) = wv.Settings()?.cast::<ICoreWebView2Settings2>() {
                OWN_AGENT.get_or_init(|| text(|p| s.UserAgent(p)));
            }
            let dark = self.dark.clone();
            // stopped here to go on at another address, so it hasn't ended
            let turned = Rc::new(Cell::new(false));
            let turns = turned.clone();
            wv.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |wv, args| {
                let (Some(wv), Some(a)) = (wv, args) else { return Ok(()) };
                let url = text(|p| a.Uri(p));
                let mut posts = BOOL(0);
                // a form that is sent can't be sent again somewhere else
                a.RequestHeaders()?.Contains(w!("Content-Type"), &mut posts)?;
                if let Some(to) = option(|o| better(&url, o)).filter(|_| !is_panel(id) && !posts.as_bool()) {
                    a.SetCancel(true)?;
                    turns.set(true);
                    push(Ev::Instead(id, url, to));
                    return Ok(());
                }
                // a link to a website that always opens in a container; not within a site the user put in another one
                let away = || JAR_WORDS.iter().enumerate().skip(1).any(|(n, w)| n != jar as usize && sites::with(|s| s.has(&url, w)));
                let from = text(|p| wv.Source(p)); // nothing yet in a new tab, whose account is already settled
                if !private && !is_panel(id) && !posts.as_bool() && flag(|b| a.IsUserInitiated(b)) && from.starts_with("http") && host(&from) != host(&url) && away() {
                    a.SetCancel(true)?;
                    push_for(id, Ev::Elsewhere(id, url, How::Tab));
                    return Ok(());
                }
                wv.Settings()?.SetIsScriptEnabled(!sites::with(|s| s.has(&url, sites::NO_SCRIPTS)))?;
                if !is_panel(id) && set_agent(&wv, &url) && !posts.as_bool() {
                    a.SetCancel(true)?;
                    turns.set(true);
                    dark.prepare(&wv, &url);
                    shield::open(&wv, &url);
                    return Ok(());
                }
                if !is_panel(id) {
                    dark.prepare(&wv, &url);
                }
                shield::starting(&wv, id, &a, false);
                push(Ev::Loading(id, true));
                Ok(())
            })), &mut t)?;
            wv.add_ContentLoading(&ContentLoadingEventHandler::create(Box::new(move |wv, _| {
                let Some(wv) = wv else { return Ok(()) };
                push(Ev::NewDocument(id));
                GetAsyncKeyState(VK_MBUTTON.0 as i32); // a middle click before this page is none of its business
                shield::shown(&wv, id);
                Ok(())
            })), &mut t)?;
            wv.cast::<ICoreWebView2_2>()?.add_DOMContentLoaded(&DOMContentLoadedEventHandler::create(Box::new(move |wv, _| {
                if !is_panel(id) {
                    push(Ev::Parsed(id));
                }
                if let Some(wv) = wv.filter(|wv| !is_panel(id) && option(|o| o.ahead) && Some(text(|p| wv.Source(p))).is_some_and(|u| u.starts_with("https://") && !at_home(&u))) {
                    // in a world of its own: many sites only allow their own scripts to add this
                    crate::dark::call(&wv.clone(), w!("Page.getFrameTree"), serde_json::json!({}), move |v| {
                        crate::dark::call(&wv.clone(), w!("Page.createIsolatedWorld"), serde_json::json!({ "frameId": v["frameTree"]["frame"]["id"], "worldName": "aqualite" }), move |v| {
                            crate::dark::call(&wv, w!("Runtime.evaluate"), serde_json::json!({ "expression": LINKS.replace("RISKY", crate::store::RISKY), "contextId": v["executionContextId"] }), |_| {});
                        });
                    });
                }
                Ok(())
            })), &mut t)?;
            wv.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |wv, args| {
                let ok = args.as_ref().is_some_and(|a| flag(|b| a.IsSuccess(b)));
                let (mut why, mut code) = (COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN, 0);
                if let Some(a) = args {
                    let _ = a.WebErrorStatus(&mut why);
                    let _ = a.cast::<ICoreWebView2NavigationCompletedEventArgs2>().and_then(|a| a.HttpStatusCode(&mut code));
                }
                if !turned.take() {
                    push(Ev::Loading(id, false));
                }
                // an address that turned into a download or never answered must not stay above the old page
                if let Some(wv) = wv {
                    let url = text(|p| wv.Source(p));
                    shield::with(|s| s.page_url(id, url.clone()));
                    if !matches!(&*url, "" | "about:blank") {
                        push(Ev::Loaded(id)); // asked here: by the time this is handled another page can be on its way
                    }
                    push(Ev::Url(id, url));
                }
                if ok {
                    push(Ev::Visited(id));
                } else if why != COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
                    push(Ev::Failed(id, code));
                }
                Ok(())
            })), &mut t)?;
            wv.add_SourceChanged(&SourceChangedEventHandler::create(Box::new(move |wv, _| {
                if let Some(wv) = wv {
                    let url = text(|p| wv.Source(p));
                    shield::with(|s| s.page_url(id, url.clone()));
                    push(Ev::Url(id, url));
                }
                Ok(())
            })), &mut t)?;
            wv.add_DocumentTitleChanged(&DocumentTitleChangedEventHandler::create(Box::new(move |wv, _| {
                if let Some(wv) = wv {
                    push(Ev::Title(id, text(|p| wv.DocumentTitle(p))));
                }
                Ok(())
            })), &mut t)?;
            wv.add_HistoryChanged(&HistoryChangedEventHandler::create(Box::new(move |wv, _| {
                if let Some(wv) = wv {
                    push(Ev::CanMove(id, flag(|b| wv.CanGoBack(b)), flag(|b| wv.CanGoForward(b))));
                }
                Ok(())
            })), &mut t)?;
            wv.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(move |wv, args| {
                let Some(args) = args else { return Ok(()) };
                if !is_panel(id) && !flag(|b| args.IsUserInitiated(b)) {
                    let from = wv.map_or(String::new(), |w| text(|p| w.Source(p)));
                    if !sites::with(|s| s.has(&from, sites::POPUPS)) {
                        push(Ev::PopupRefused(id));
                        return args.SetHandled(true); // pop-up nobody clicked for
                    }
                }
                let url = text(|p| args.Uri(p));
                if is_panel(id) {
                    push_for(id, Ev::OpenTab(url)); // the panel closes as the tab opens, so don't tie them together
                    return args.SetHandled(true);
                }
                let held = |k: VIRTUAL_KEY| GetAsyncKeyState(k.0 as i32) != 0;
                // only in a test build: a middle click while this file is there
                #[cfg(debug_assertions)]
                let held = |k| held(k) || std::env::var_os("AQUALITE_MIDDLE").is_some_and(|f| Path::new(&f).exists());
                // The page says which click it was. Windows only knows whether a button was pressed at any time since it was last asked,
                // and an old middle click then counted for the next link. It is for pages without scripts, like a PDF.
                let click = CLICK.get().filter(|c| c.0 == id && c.2.elapsed() < CLICK_MOST).map_or_else(
                    || if held(VK_MBUTTON) { Click::Middle } else if GetKeyState(VK_CONTROL.0 as i32) < 0 { Click::Ctrl } else { Click::Plain }, |c| c.1);
                let (plain, behind) = (click == Click::Plain, option(|o| o.behind));
                let deferral = args.GetDeferral()?;
                let size = args.WindowFeatures().ok().filter(|f| plain && flag(|b| f.HasSize(b))).map(|f| {
                    let one = |get: &dyn Fn(*mut u32) -> Result<()>| { let mut v = 0; if get(&mut v).is_ok() { v as i32 } else { 0 } };
                    let placed = flag(|b| f.HasPosition(b));
                    [if placed { one(&|v| f.Left(v)) } else { -1 }, if placed { one(&|v| f.Top(v)) } else { -1 }, one(&|v| f.Width(v)), one(&|v| f.Height(v))]
                });
                let full = size.is_none() && plain && GetKeyState(VK_SHIFT.0 as i32) < 0;
                let how = match click {
                    Click::Middle => How::End,
                    Click::CtrlShift if behind => How::Tab,
                    Click::Ctrl | Click::CtrlShift => How::Back,
                    Click::Plain if behind && size.is_none() && !full => How::Back,
                    Click::Plain => How::Tab,
                };
                push(Ev::Popup(Popup { opener: id, jar, url, size, full, args, deferral }, how));
                Ok(())
            })), &mut t)?;
            wv.add_WindowCloseRequested(&WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                push(Ev::CloseTab(id));
                Ok(())
            })), &mut t)?;
            wv.add_ContainsFullScreenElementChanged(&ContainsFullScreenElementChangedEventHandler::create(Box::new(move |wv, _| {
                if let Some(wv) = wv {
                    push(Ev::FullScreen(id, flag(|b| wv.ContainsFullScreenElement(b))));
                }
                Ok(())
            })), &mut t)?;
            wv.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(move |_, args| {
                let mut k = COREWEBVIEW2_PROCESS_FAILED_KIND(-1);
                if let Some(a) = args {
                    a.ProcessFailedKind(&mut k)?;
                }
                if k == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                    push(Ev::EngineDied(id));
                }
                // what waits for the hidden page would wait for ever
                if is_panel(id) && matches!(k, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE) {
                    push(Ev::Failed(id, 0));
                }
                Ok(())
            })), &mut t)?;
            wv.cast::<ICoreWebView2_4>()?.add_DownloadStarting(&DownloadStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let op = args.DownloadOperation()?;
                let asking = if option(|o| o.ask_save) { Some(Asking { deferral: args.GetDeferral()?, args }) } else { None };
                push(Ev::Download(id, op, asking));
                Ok(())
            })), &mut t)?;
            wv.cast::<ICoreWebView2>()?.add_PermissionRequested(&PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION;
                args.PermissionKind(&mut kind)?;
                if kind == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS && !option(|o| o.notify) {
                    args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                    args.cast::<ICoreWebView2PermissionRequestedEventArgs3>()?.SetSavesInProfile(false)?;
                }
                Ok(())
            })), &mut t)?;
            wv.cast::<ICoreWebView2_10>()?.add_BasicAuthenticationRequested(&BasicAuthenticationRequestedEventHandler::create(Box::new(move |_, _| {
                push(Ev::ShowNow(id)); // the engine asks, over the page
                Ok(())
            })), &mut t)?;
            wv.cast::<ICoreWebView2_18>()?.add_LaunchingExternalUriScheme(&LaunchingExternalUriSchemeEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let url = text(|p| args.Uri(p));
                let to = MAIL[option(|o| o.mail).min(MAIL.len() - 1)];
                if !to.is_empty() && url.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("mailto:")) {
                    args.SetCancel(true)?;
                    let mail = if to.contains("yahoo") { url[7..].replacen('?', "&", 1) } else { crate::store::escape_query(&url) };
                    push(Ev::OpenAt(to.replace("%s", &mail), How::Tab));
                }
                Ok(())
            })), &mut t)?;
            wv.cast::<ICoreWebView2_24>()?.add_NotificationReceived(&NotificationReceivedEventHandler::create(Box::new(move |_, args| {
                match args {
                    Some(args) if QUIET.get() => args.SetHandled(true),
                    _ => Ok(()),
                }
            })), &mut t)?;
            self.ctrl.add_ZoomFactorChanged(&ZoomFactorChangedEventHandler::create(Box::new(move |c, _| {
                let mut z = 1.;
                if let Some(c) = c {
                    c.ZoomFactor(&mut z)?;
                    push(Ev::Zoomed(id, z));
                }
                Ok(())
            })), &mut t)?;
            wv.cast::<ICoreWebView2_15>()?.add_FaviconChanged(&FaviconChangedEventHandler::create(Box::new(move |wv, _| {
                let Some(wv) = wv else { return Ok(()) };
                wv.cast::<ICoreWebView2_15>()?.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &GetFaviconCompletedHandler::create(Box::new(move |_, png| {
                    let bytes = png.map_or(vec![], |p| read_all(&p));
                    push(Ev::Icon(id, bytes));
                    Ok(())
                })))
            })), &mut t)?;
            if !is_panel(id) {
                self.wire_sound(id)?;
                self.ctrl.add_GotFocus(&FocusChangedEventHandler::create(Box::new(move |_, _| {
                    push(Ev::PageFocus(id));
                    Ok(())
                })), &mut t)?;
            }
            self.ctrl.add_AcceleratorKeyPressed(&AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let (mut k, mut vk) = (COREWEBVIEW2_KEY_EVENT_KIND_KEY_UP, 0u32);
                args.KeyEventKind(&mut k)?;
                args.VirtualKey(&mut vk)?;
                if k != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && k != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
                    return Ok(());
                }
                if is_panel(id) && vk == VK_ESCAPE.0 as u32 {
                    push_for(id, Ev::ClosePanel);
                    return args.SetHandled(true);
                }
                let down = |k: VIRTUAL_KEY| GetKeyState(k.0 as i32) < 0;
                let (key, ctrl, shift, alt) = (VIRTUAL_KEY(vk as u16), down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU));
                if let Some(a) = shortcut(key, ctrl, shift, alt) {
                    if !is_panel(id) && page_first(a) && option(|o| o.site_keys) {
                        // the engine opens its find bar for these itself; doing it again takes the keyboard out of the bar
                        if a == Action::Find && matches!((key, ctrl, shift, alt), (VK_F, true, false, false) | (VK_F3, false, false, false)) {
                            return Ok(());
                        }
                        push(Ev::OfferKey(id, a));
                    } else {
                        args.SetHandled(true)?;
                        push_for(id, Ev::Do(a));
                    }
                }
                Ok(())
            })), &mut t)?;
        }
        Ok(())
    }

    /// A place in the page as one on the screen.
    pub fn on_screen(&self, at: POINT) -> Result<POINT> {
        let (mut r, mut parent) = (RECT::default(), HWND::default());
        unsafe {
            self.ctrl.Bounds(&mut r)?;
            self.ctrl.ParentWindow(&mut parent)?;
            let mut at = POINT { x: at.x + r.left, y: at.y + r.top };
            let _ = ClientToScreen(parent, &mut at);
            Ok(at)
        }
    }

    /// The right-click menu of a page: the engine's items, fewer than it wants, below ours, or above them where nothing is
    /// under the mouse. We show it, to look like the others.
    fn wire_menu(&self, id: u32) -> Result<()> {
        let done = ContextMenuRequestedEventHandler::create(Box::new(move |wv, args| unsafe {
            let (Some(wv), Some(args)) = (wv, args) else { return Ok(()) };
            if HUSH.take().is_some_and(|t| t.elapsed().as_secs() < 3) {
                return args.SetHandled(true);
            }
            let (list, on) = (args.MenuItems()?, args.ContextMenuTarget()?);
            let (engine, dev, private) = option(|o| (o.engine.clone(), o.dev_tools, o.private));
            let mut m: Vec<Item> = vec![];
            let mut add = |label: &str, ev: Ev| m.push(Item::Do(ev, label.into()));
            let web = |u: &String| u.starts_with("http://") || u.starts_with("https://");
            let mut kind = COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_PAGE;
            on.Kind(&mut kind)?;
            let link = flag(|b| on.HasLinkUri(b)).then(|| text(|p| on.LinkUri(p))).filter(web);
            let words = flag(|b| on.HasSelection(b)).then(|| text(|p| on.SelectionText(p))).map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty());
            let edits = flag(|b| on.IsEditable(b));
            let empty = kind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_PAGE && link.is_none() && words.is_none() && !edits;
            if let Some(url) = &link {
                for (label, how) in [("Open link in new tab", How::Back), ("Open link in private window", How::Private), ("Open link side by side", How::Side)] {
                    if how != How::Private || !private {
                        // not `OpenAt`, which "Go to new tabs at once" brings to the front
                        let behind = how == How::Back && option(|o| o.behind);
                        add(label, if behind { Ev::Elsewhere(id, url.clone(), how) } else { Ev::OpenAt(url.clone(), how) });
                    }
                }
                let name = text(|p| on.LinkText(p));
                add("Save link to Read later", Ev::Later(url.clone(), name.clone()));
                add("Copy link with its name", Ev::Copy(format!("{}\r\n{url}", name.trim()), "Link copied"));
                add("Copy link without tracking", Ev::Copy(tools::clean_url(url), "Link copied"));
            }
            if let Some(words) = words.filter(|_| !edits) {
                let short: String = words.chars().take(20).collect();
                let dots = if short.len() < words.len() { "..." } else { "" };
                add(&format!("Search {engine} for \"{short}{dots}\""), Ev::SearchFor(words.clone()));
                add("Search with another engine", Ev::SearchMenu(words.clone()));
                add("Translate", Ev::TranslateText(words.clone()));
                add("Save to Notes", Ev::Note(words, text(|p| on.PageUri(p))));
                add("Read aloud", Ev::Do(Action::ReadAloud));
            }
            if kind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE {
                // `HasSourceUri` says no even when there is one
                let url = text(|p| on.SourceUri(p));
                if web(&url) {
                    add("Open picture in new tab", Ev::OpenAt(url.clone(), How::Back));
                    add("Copy the text in a picture", Ev::Do(Action::ReadPart));
                    add("Use as desktop background", Ev::Wallpaper(url.clone()));
                    add("Search the web for this picture", Ev::OpenAt(crate::store::search(&url, "https://lens.google.com/uploadbyurl?url="), How::Tab));
                }
            }
            if kind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO {
                add("Small video window", Ev::Do(Action::Pip));
            }
            if kind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_PAGE && link.is_none() && !edits && web(&text(|p| wv.Source(p))) {
                for (label, a) in [("Save to Read later", Action::Later), ("Take a screenshot", Action::Shot), ("Hide a part of this page", Action::HidePart)] {
                    add(label, Ev::Do(a));
                }
            }
            let mut at = POINT::default();
            args.Location(&mut at)?;
            let choice = Rc::new(Choice { wait: args.GetDeferral()?, args });
            choice.args.SetHandled(true)?;
            let mut theirs = vec![];
            engine_items(&wv, &list, &choice, dev, &mut theirs)?;
            let (mut all, rest) = if empty { (theirs, m) } else { (m, theirs) };
            all.push(Item::Line);
            all.extend(rest);
            push_for(id, Ev::PageMenu(id, all, at));
            Ok(())
        }));
        let mut t = 0i64;
        if !is_panel(id) {
            unsafe { self.wv.cast::<ICoreWebView2_11>()?.add_ContextMenuRequested(&done, &mut t)? };
        }
        Ok(())
    }

    /// Have a script run in every document from now on, in place of the one that `slot` names.
    pub fn keep_script(&self, slot: &Script, js: String) {
        let (wv, slot) = (self.wv.clone(), slot.clone());
        let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, id| {
            if let Some(old) = slot.replace(Some(HSTRING::from(id))) {
                let _ = unsafe { wv.RemoveScriptToExecuteOnDocumentCreated(&old) };
            }
            Ok(())
        }));
        let _ = unsafe { self.wv.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(js), &done) };
    }

    /// Remove a script previously registered with `keep_script` without adding an empty replacement.
    pub fn clear_script(&self, slot: &Script) {
        if let Some(old) = slot.replace(None) {
            let _ = unsafe { self.wv.RemoveScriptToExecuteOnDocumentCreated(&old) };
        }
    }

    /// Bring the page in line with `Options`. Some of it shows only once the page is loaded again.
    pub fn apply(&self) {
        let o = option(Options::clone);
        let ver = VERSION.get();
        self.trim(o.trim);
        self.keep_script(&self.prefs, prefs(&o));
        self.darken();
        self.point(&o.cursor);
        let set = || -> Result<()> {
            unsafe {
                let s = self.wv.Settings()?;
                s.SetIsStatusBarEnabled(true)?;
                let s = s.cast::<ICoreWebView2Settings4>()?;
                // the engine keeps passwords itself, encrypted for this Windows user, and asks before saving one
                s.SetIsPasswordAutosaveEnabled(o.passwords && !o.private)?;
                s.SetIsGeneralAutofillEnabled(o.forms && !o.private)?;
                let need_profile = PROFILE_SYNCED.with_borrow(|m| m.get(&self.jar) != Some(&ver));
                if need_profile {
                    let p = self.profile()?;
                    p.SetPreferredColorScheme(if o.dark { COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK } else { COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT })?;
                    if !o.downloads.is_empty() {
                        p.SetDefaultDownloadFolderPath(&HSTRING::from(&o.downloads))?;
                    }
                    p.cast::<ICoreWebView2Profile3>()?.SetPreferredTrackingPreventionLevel([COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC, COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED, COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT][o.tracking.min(2)])?;
                    PROFILE_SYNCED.with_borrow_mut(|m| { m.insert(self.jar, ver); });
                }
                Ok(())
            }
        };
        let _ = set();
    }

    pub fn zoom(&self, to: f64) {
        let _ = unsafe { self.ctrl.SetZoomFactor(to) };
    }

    /// Run a script that may answer later or needs a click, then hand on what it said.
    pub fn ask(&self, id: u32, what: Tool, js: &str) {
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, json| {
            let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
            push(Ev::Answer(id, what, v["result"]["value"].clone()));
            Ok(())
        }));
        let _ = unsafe { self.wv.CallDevToolsProtocolMethod(w!("Runtime.evaluate"), &HSTRING::from(tools::evaluate(js)), &done) };
    }

    /// A picture of this box on the page: left, top, width, height. Without a file it is for reading the words in it.
    pub fn shot_part(&self, [x, y, width, height]: [f64; 4], to: Option<PathBuf>) {
        let id = self.id;
        let scale = if to.is_some() { 1 } else { 2 };
        let args = serde_json::json!({ "format": "png", "clip": { "x": x, "y": y, "width": width, "height": height, "scale": scale } }).to_string();
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, json| {
            let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
            let png = v["data"].as_str().and_then(|d| base64::Engine::decode(&base64::prelude::BASE64_STANDARD, d).ok()).unwrap_or_default();
            push_for(id, match to {
                Some(to) => Ev::Saved((!png.is_empty() && std::fs::write(&to, png).is_ok()).then_some(to), true),
                None => Ev::ReadPicture(png),
            });
            Ok(())
        }));
        let _ = unsafe { self.wv.CallDevToolsProtocolMethod(w!("Page.captureScreenshot"), &HSTRING::from(args), &done) };
    }

    /// A picture of what is on screen, or of the whole page, as a PNG file. Reports `Ev::Saved`.
    pub fn shot(&self, whole: bool, to: PathBuf) {
        let id = self.id;
        let take = move |wv: &ICoreWebView2, args: String, to: PathBuf| {
            let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, json| {
                use base64::Engine;
                let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
                let png = v["data"].as_str().and_then(|d| base64::engine::general_purpose::STANDARD.decode(d).ok());
                let ok = png.is_some_and(|b| std::fs::write(&to, b).is_ok());
                push_for(id, Ev::Saved(ok.then_some(to), true));
                Ok(())
            }));
            let _ = unsafe { wv.CallDevToolsProtocolMethod(w!("Page.captureScreenshot"), &HSTRING::from(args), &done) };
        };
        if !whole {
            return take(&self.wv, r#"{"format":"png"}"#.into(), to);
        }
        let wv = self.wv.clone();
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, json| {
            let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
            let size = &v["cssContentSize"];
            // shortcut: a picture can't be higher than 16,384 dots, so very long pages are cut off there
            let (w, h) = (size["width"].as_f64().unwrap_or(1280.), size["height"].as_f64().unwrap_or(800.).min(16_000.));
            take(&wv, serde_json::json!({ "format": "png", "captureBeyondViewport": true, "clip": { "x": 0, "y": 0, "width": w, "height": h, "scale": 1 } }).to_string(), to);
            Ok(())
        }));
        let _ = unsafe { self.wv.CallDevToolsProtocolMethod(w!("Page.getLayoutMetrics"), w!("{}"), &done) };
    }

    pub fn save_pdf(&self, to: PathBuf) {
        let id = self.id;
        let file = HSTRING::from(to.as_path());
        let done = PrintToPdfCompletedHandler::create(Box::new(move |res, ok| {
            push_for(id, Ev::Saved((res.is_ok() && ok).then_some(to), false));
            Ok(())
        }));
        if let Ok(w) = self.wv.cast::<ICoreWebView2_7>() {
            let _ = unsafe { w.PrintToPdf(&file, None::<&ICoreWebView2PrintSettings>, &done) };
        }
    }

    pub fn save_page(&self) {
        if let Ok(w) = self.wv.cast::<ICoreWebView2_25>() {
            let _ = unsafe { w.ShowSaveAsUI(&ShowSaveAsUICompletedHandler::create(Box::new(|_, _| Ok(())))) };
        }
    }

    /// The whole page in one file. Reports `Ev::CopyKept`.
    pub fn keep_copy(&self, to: PathBuf) {
        let id = self.id;
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, json| {
            let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
            push_for(id, Ev::CopyKept(v["data"].as_str().is_some_and(|d| std::fs::write(&to, d).is_ok())));
            Ok(())
        }));
        let _ = unsafe { self.wv.CallDevToolsProtocolMethod(w!("Page.captureSnapshot"), w!("{}"), &done) };
    }

    /// The engine's own find bar.
    pub fn find(&self, env: &ICoreWebView2Environment) {
        let open = || -> Result<()> {
            unsafe {
                let options = env.cast::<ICoreWebView2Environment15>()?.CreateFindOptions()?;
                let find = self.wv.cast::<ICoreWebView2_28>()?.Find()?;
                find.Stop()?; // a bar that is open already would not get the keyboard
                find.Start(&options, &FindStartCompletedHandler::create(Box::new(|_| Ok(()))))
            }
        };
        let _ = open();
    }

    pub fn dev_tools(&self) {
        let _ = unsafe { self.wv.OpenDevToolsWindow() };
    }

    pub fn engine_tasks(&self) {
        if let Ok(w) = self.wv.cast::<ICoreWebView2_6>() {
            let _ = unsafe { w.OpenTaskManagerWindow() };
        }
    }

    /// Reports `Ev::Permits`.
    pub fn permits(&self) {
        let id = self.id;
        let done = GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(move |_, list| {
            let mut out = vec![];
            if let Some(list) = list {
                unsafe {
                    let mut n = 0;
                    list.Count(&mut n)?;
                    for i in 0..n {
                        let s = list.GetValueAtIndex(i)?;
                        let (mut kind, mut state) = (COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION, COREWEBVIEW2_PERMISSION_STATE_DEFAULT);
                        s.PermissionKind(&mut kind)?;
                        s.PermissionState(&mut state)?;
                        out.push(Permit { kind: kind.0, site: text(|p| s.PermissionOrigin(p)), allowed: state == COREWEBVIEW2_PERMISSION_STATE_ALLOW });
                    }
                }
            }
            push_for(id, Ev::Permits(out));
            Ok(())
        }));
        if self.profile().and_then(|p| unsafe { p.cast::<ICoreWebView2Profile4>()?.GetNonDefaultPermissionSettings(&done) }).is_err() {
            push_for(id, Ev::Permits(vec![]));
        }
    }

    /// `site` with its scheme. `None` makes it ask again.
    pub fn permit(&self, kind: i32, site: &str, allowed: Option<bool>) {
        let state = match allowed {
            None => COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
            Some(true) => COREWEBVIEW2_PERMISSION_STATE_ALLOW,
            Some(false) => COREWEBVIEW2_PERMISSION_STATE_DENY,
        };
        let id = self.id;
        let done = SetPermissionStateCompletedHandler::create(Box::new(move |_| {
            push_for(id, Ev::PermitSet);
            Ok(())
        }));
        let _ = self.profile().and_then(|p| unsafe { p.cast::<ICoreWebView2Profile4>()?.SetPermissionState(COREWEBVIEW2_PERMISSION_KIND(kind), &HSTRING::from(site), state, &done) });
    }

    /// Everything a site keeps here: cookies, stored files, databases.
    pub fn forget_site(&self, origin: &str) {
        self.command("Storage.clearDataForOrigin", &serde_json::json!({ "origin": origin, "storageTypes": "all" }).to_string());
        // cookies also belong to the site's other names
        let site = host(origin).to_string();
        if let Ok(m) = self.cookie_manager() {
            let id = self.id;
            self.cookies(move |list| {
                list.iter().filter(|c| belongs(c, &site)).for_each(|c| drop(unsafe { m.DeleteCookie(c) }));
                done(id);
            });
        }
    }

    /// The id of the engine's main process.
    pub fn browser(&self) -> u32 {
        let mut id = 0;
        let _ = unsafe { self.wv.BrowserProcessId(&mut id) };
        id
    }

    fn wire_sound(&self, id: u32) -> Result<()> {
        crate::sound::name_sessions(self.browser());
        let (wv, mut t) = (&self.wv, 0i64);
        unsafe {
            wv.cast::<ICoreWebView2_8>()?.add_IsDocumentPlayingAudioChanged(&IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |wv, _| {
                if let Some(wv) = wv.and_then(|w| w.cast::<ICoreWebView2_8>().ok()) {
                    push(Ev::Sound(Input::Playing(id, flag(|b| wv.IsDocumentPlayingAudio(b)))));
                }
                Ok(())
            })), &mut t)?;
            let sound = self.sound.clone();
            wv.cast::<ICoreWebView2_4>()?.add_FrameCreated(&FrameCreatedEventHandler::create(Box::new(move |_, args| sound.add_frame(args, id))), &mut t)?;
        }
        Ok(())
    }

    /// Run something in every frame there is.
    pub fn run_everywhere(&self, js: &HSTRING, done: impl Fn() -> Option<ICoreWebView2ExecuteScriptCompletedHandler>) {
        unsafe {
            let _ = self.wv.ExecuteScript(js, done().as_ref());
            for f in self.sound.frames.borrow().iter() {
                let _ = f.ExecuteScript(js, done().as_ref()); // fails for frames that are gone
            }
        }
    }

    /// `factor`: how much of its own volume the page gets, 1 for all of it. `silent` is done by the
    /// engine, so nothing can get around it.
    pub fn set_sound(&self, factor: f64, tone: u8, silent: bool) {
        let s = &self.sound;
        if (s.factor.replace(factor), s.tone.replace(tone)) != (factor, tone) {
            self.run_everywhere(&HSTRING::from(s.js()), || None);
            self.keep_script(&s.script, s.js());
        }
        if let Ok(w) = self.wv.cast::<ICoreWebView2_8>() {
            let _ = unsafe { w.SetIsMuted(silent) };
        }
    }

    /// Back brought a page as it was: tell it what changed since. New documents get this from `keep_script`.
    pub fn catch_up(&self) {
        self.run_everywhere(&HSTRING::from(self.sound.js()), || None);
        self.darken_again();
        self.point_again();
    }

    /// Ask whether anything that plays here can go above 100%, then report `Input::Limited`.
    pub fn ask_limited(&self, id: u32) {
        /// Reports once the last frame has answered or gone.
        struct Answers(u32, Cell<i32>);
        impl Drop for Answers {
            fn drop(&mut self) {
                if self.1.get() > 0 {
                    push(Ev::Sound(Input::Limited(self.0, self.1.get() == 1)));
                }
            }
        }
        let all = Rc::new(Answers(id, Cell::new(0)));
        self.run_everywhere(&HSTRING::from(format!("window[Symbol.for('{}')]?.call?.()", *TOKEN)), || {
            let all = all.clone();
            Some(ExecuteScriptCompletedHandler::create(Box::new(move |_, json| {
                all.1.set(all.1.get().max(json.parse().unwrap_or(0)));
                Ok(())
            })))
        });
    }

    pub fn open(&self, url: &str) {
        set_agent(&self.wv, url);
        if !is_panel(self.id) {
            self.dark.prepare(&self.wv, url);
        }
        shield::open(&self.wv, url);
    }

    pub fn prepare_dark(&self, url: &str) {
        if !is_panel(self.id) {
            self.dark.prepare(&self.wv, url);
        }
    }

    /// Open an extension's pop-up as if it belonged to the tab showing `site`.
    ///
    /// WebView2 treats every page as a window of its own, so a pop-up that asks for "the current tab"
    /// is told about itself, and its settings page opens in a bare window outside the browser.
    /// Both are put right here, inside the pop-up only.
    pub fn open_popup(&self, url: &str, site: &str) {
        let js = format!("(()=>{{if(location.protocol!='chrome-extension:'||!window.chrome?.tabs)return;
            const site={},t=chrome.tabs,r=chrome.runtime,query=t.query.bind(t);
            const current=async()=>{{const me=await t.getCurrent(),all=(await query({{}})).filter(x=>x.id!=me?.id);
                const hit=all.find(x=>x.url==site)||all.sort((a,b)=>(b.lastAccessed||0)-(a.lastAccessed||0))[0];return hit?[hit]:[]}};
            t.query=(q,done)=>{{const p=q?.active||q?.highlighted?current():query(q);return done?void p.then(done):p}};
            r.openOptionsPage=done=>{{const m=r.getManifest(),p=t.create({{url:r.getURL(m.options_ui?.page||m.options_page)}});return done?void p.then(()=>done()):p.then(()=>{{}})}};
            }})();\n{}", serde_json::Value::from(site), include_str!("popfit.js"));
        let (wv, url) = (self.wv.clone(), HSTRING::from(url));
        let ready = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, _| unsafe { wv.Navigate(&url) }));
        let _ = unsafe { self.wv.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(js), &ready) };
    }

    /// `area`: where to draw it, or `None` to hide it.
    pub fn show(&self, area: Option<RECT>) {
        unsafe {
            if let Some(r) = area {
                let _ = self.ctrl.SetBounds(r);
            }
            let _ = self.ctrl.SetIsVisible(area.is_some());
        }
    }

    /// Drop caches and hand idle memory back to Windows, also in the tab in front: scrolling and
    /// video measured just as smooth.
    pub fn trim(&self, on: bool) {
        if let Ok(w) = self.wv.cast::<ICoreWebView2_19>() {
            let _ = unsafe { w.SetMemoryUsageTargetLevel(if on { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL }) };
        }
    }

    /// Ask the engine to release decoded image, font, and allocator caches at the moderate level,
    /// which keeps Back-Forward Cache intact and avoids scroll stalls.
    pub fn pressure_moderate(&self) {
        self.command("Memory.simulatePressureNotification", r#"{"level":"moderate"}"#);
    }

    pub fn focus(&self) {
        let _ = unsafe { self.ctrl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
    }

    pub fn playing(&self) -> bool {
        self.wv.cast::<ICoreWebView2_8>().is_ok_and(|w| flag(|b| unsafe { w.IsDocumentPlayingAudio(b) }))
    }

    pub fn close(&self) {
        let _ = unsafe { self.ctrl.Close() };
    }

    /// Fast idle check when nothing was typed in form fields: reads scroll position without scanning the DOM.
    pub fn check_scroll(&self, id: u32) {
        let done = ExecuteScriptCompletedHandler::create(Box::new(move |res, json| {
            let y = res.ok().and_then(|_| json.trim().parse::<i64>().ok()).unwrap_or(0);
            push(Ev::Idle(id, false, y));
            Ok(())
        }));
        let _ = unsafe { self.wv.ExecuteScript(w!("Math.round(scrollY)"), &done) };
    }

    /// Ask the page whether its fields hold anything and how far it is scrolled, then report `Ev::Idle`.
    /// It can't compare with what was there at first: React writes what is typed into `defaultValue` too.
    pub fn check_unsaved(&self, id: u32) {
        const JS: PCWSTR = w!("(()=>{const full=[...document.querySelectorAll('input:not([type=hidden]),textarea,[contenteditable]:not([contenteditable=false])')]\
            .some(e=>e.type=='checkbox'||e.type=='radio'?e.checked:e.isContentEditable?e.innerText.trim():e.value);return[!!full,Math.round(scrollY)]})()");
        let done = ExecuteScriptCompletedHandler::create(Box::new(move |res, json| {
            let v: serde_json::Value = res.ok().and_then(|_| serde_json::from_str(&json).ok()).unwrap_or_default();
            push(Ev::Idle(id, v[0].as_bool().unwrap_or(true), v[1].as_i64().unwrap_or(0)));
            Ok(())
        }));
        let _ = unsafe { self.wv.ExecuteScript(JS, &done) };
    }

    /// Ask the website whether closing would lose something, as other browsers do, then report `Ev::Idle`.
    /// shortcut: frames inside the page aren't asked, add them when text in one is lost.
    pub fn check_leaving(&self, id: u32) {
        const JS: PCWSTR = w!("(()=>{const e=document.createEvent('BeforeUnloadEvent');e.initEvent('beforeunload',false,true);dispatchEvent(e);return e.defaultPrevented||!!e.returnValue})()");
        let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, json| {
            push(Ev::Idle(id, json == "true", 0));
            Ok(())
        }));
        let _ = unsafe { self.wv.ExecuteScript(JS, &done) };
    }

    /// Ask a Twitch page how loud the user keeps it, then report `Ev::Volume`.
    pub fn ask_volume(&self, id: u32) {
        let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, json| {
            if let Ok(v) = json.trim_matches('"').parse::<f64>() {
                push(Ev::Volume(id, v.clamp(0., 1.)));
            }
            Ok(())
        }));
        let _ = unsafe { self.wv.ExecuteScript(w!("localStorage.getItem('volume')"), &done) };
    }

    /// Reports `Ev::Frozen` if it worked. The engine refuses while a page uses the camera, for example.
    pub fn suspend(&self, id: u32) {
        if let Ok(w) = self.wv.cast::<ICoreWebView2_3>() {
            let _ = unsafe { w.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(move |res, ok| {
                if res.is_ok() && ok {
                    push(Ev::Frozen(id));
                }
                Ok(())
            }))) };
        }
    }

    pub fn run(&self, js: &str) {
        let _ = unsafe { self.wv.ExecuteScript(&HSTRING::from(js), None::<&ICoreWebView2ExecuteScriptCompletedHandler>) };
    }

    /// Put the box for a translation on the page, then report `Ev::TranslationShown`.
    pub fn show_translation(&self, id: u32, n: u32, js: &str) {
        let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, json| {
            let [page, around]: [String; 2] = serde_json::from_str::<serde_json::Value>(&json).map_or_else(|_| Default::default(), |v| [0, 1].map(|i| v[i].as_str().unwrap_or_default().into()));
            push(Ev::TranslationShown(id, n, page, around));
            Ok(())
        }));
        let _ = unsafe { self.wv.ExecuteScript(&HSTRING::from(js), &done) };
    }

    /// Have this hidden page translate, then report `Ev::Translated`. Only it can see the files in `dir`.
    /// The words aren't in the address, because the engine keeps a history of its own.
    pub fn translate(&self, dir: &Path, work: &str) {
        let (id, wv) = (self.id, self.wv.clone());
        let ready = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |res, _| {
            res.and_then(|_| unsafe { wv.Navigate(&HSTRING::from(format!("{TRANSLATOR}index.html"))) }).inspect_err(|_| push(Ev::Translated(id, String::new())))
        }));
        let start = || unsafe {
            self.wv.cast::<ICoreWebView2_3>()?.SetVirtualHostNameToFolderMapping(&HSTRING::from(host(TRANSLATOR)), &HSTRING::from(dir), COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY)?;
            self.wv.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(format!("var WORK={work};")), &ready)
        };
        if start().is_err() {
            push(Ev::Translated(id, String::new()));
        }
    }

    /// A command of the engine's own debugging interface; no answer wanted.
    pub fn command(&self, method: &str, args: &str) {
        let _ = unsafe { self.wv.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(args), None::<&ICoreWebView2CallDevToolsProtocolMethodCompletedHandler>) };
    }

    pub fn print(&self) {
        if let Ok(w) = self.wv.cast::<ICoreWebView2_16>() {
            let _ = unsafe { w.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER) };
        }
    }

    fn profile(&self) -> Result<ICoreWebView2Profile7> {
        unsafe { self.wv.cast::<ICoreWebView2_13>()?.Profile()?.cast() }
    }

    /// Reports `Ev::ExtensionAdded`.
    pub fn add_extension(&self, dir: PathBuf) {
        let me = self.id;
        let path = HSTRING::from(dir.as_path());
        let report = dir.clone();
        let done = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |res, ext| {
            let res = res.and_then(|_| ext.ok_or(E_POINTER.into()));
            push_for(me, Ev::ExtensionAdded(res.map(|e| Installed { id: text(|p| unsafe { e.Id(p) }), name: text(|p| unsafe { e.Name(p) }), dir, on: true }).map_err(|e| e.message())));
            Ok(())
        }));
        if let Err(e) = self.profile().and_then(|p| unsafe { p.AddBrowserExtension(&path, &done) }) {
            push_for(me, Ev::ExtensionAdded(Err(format!("{} ({})", e.message(), report.display()))));
        }
    }

    /// Look up an installed extension; `None` when it isn't there.
    fn with_extension(&self, id: String, f: impl FnOnce(Result<Option<ICoreWebView2BrowserExtension>>) + 'static) {
        let find = move |list: Option<ICoreWebView2BrowserExtensionList>| unsafe {
            let list = list.ok_or(E_POINTER)?;
            let mut n = 0;
            list.Count(&mut n)?;
            for i in 0..n {
                let e = list.GetValueAtIndex(i)?;
                if text(|p| e.Id(p)) == id {
                    return Ok(Some(e));
                }
            }
            Ok(None)
        };
        let done = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |res, list| Ok(f(res.and_then(|_| find(list))))));
        if self.profile().and_then(|p| unsafe { p.GetBrowserExtensions(&done) }).is_err() {
            push_for(self.id, Ev::ExtensionFailed);
        }
    }

    /// Reports `Ev::ExtensionRemoved` once it is gone, also when it was not there to begin with.
    pub fn remove_extension(&self, id: String) {
        let me = self.id;
        self.with_extension(id.clone(), move |found| match found {
            Ok(Some(e)) => {
                let done = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |res| {
                    push_for(me, if res.is_ok() { Ev::ExtensionRemoved(id) } else { Ev::ExtensionFailed });
                    Ok(())
                }));
                if unsafe { e.Remove(&done) }.is_err() {
                    push_for(me, Ev::ExtensionFailed);
                }
            }
            Ok(None) => push_for(me, Ev::ExtensionRemoved(id)),
            Err(_) => push_for(me, Ev::ExtensionFailed),
        });
    }

    /// Reports `Ev::ExtensionSwitched`.
    pub fn enable_extension(&self, id: String, on: bool) {
        let me = self.id;
        self.with_extension(id.clone(), move |found| {
            let done = BrowserExtensionEnableCompletedHandler::create(Box::new(move |res| {
                push_for(me, if res.is_ok() { Ev::ExtensionSwitched(id, on) } else { Ev::ExtensionFailed });
                Ok(())
            }));
            let asked = matches!(found, Ok(Some(e)) if unsafe { e.Enable(on, &done) }.is_ok());
            if !asked {
                push_for(me, Ev::ExtensionFailed);
            }
        });
    }

    /// Clear these kinds of data kept since `from` (seconds since 1970, 0 is everything). Reports `Ev::Cleared`.
    /// `keep`: sites that may keep their cookies. The engine can't leave them out, so they are put back afterwards.
    pub fn clear_data(&self, from: u64, kinds: i32, keep: Vec<String>) {
        let id = self.id;
        let Ok(profile) = self.profile() else { return push_for(id, Ev::Cleared(false)) };
        if keep.is_empty() || kinds & COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES.0 == 0 && kinds & COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE.0 == 0 {
            return clear(&profile, id, from, kinds, vec![]);
        }
        self.cookies(move |list| clear(&profile, id, from, kinds, list.into_iter().filter(|c| keep.iter().any(|k| belongs(c, k))).collect()));
    }

    /// Delete all that this page's container keeps, and close every page in it.
    pub fn drop_profile(&self) {
        let _ = self.profile().and_then(|p| p.cast::<ICoreWebView2Profile8>()).and_then(|p| unsafe { p.Delete() });
    }

    /// Reports `Ev::Cookies` with the site and the name of each.
    pub fn list_cookies(&self) {
        let id = self.id;
        self.cookies(move |list| push_for(id, Ev::Cookies(list.iter().map(|c| unsafe { (text(|p| c.Domain(p)), text(|p| c.Name(p))) }).collect())));
    }

    /// Those of this site and no other.
    pub fn drop_cookies(&self, site: String) {
        let id = self.id;
        let Ok(m) = self.cookie_manager() else { return };
        self.cookies(move |list| {
            let of = |c: &ICoreWebView2Cookie| text(|p| unsafe { c.Domain(p) }).trim_start_matches('.').trim_start_matches("www.").eq_ignore_ascii_case(&site);
            list.iter().filter(|c| of(c)).for_each(|c| drop(unsafe { m.DeleteCookie(c) }));
            done(id);
        });
    }

    /// The certificate of a site, as Windows shows it. Reports `Ev::Certificate`.
    pub fn certificate(&self, origin: &str) {
        let id = self.id;
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, json| {
            let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
            push_for(id, Ev::Certificate(v["tableNames"][0].as_str().and_then(|c| base64::Engine::decode(&base64::prelude::BASE64_STANDARD, c).ok()).unwrap_or_default()));
            Ok(())
        }));
        let args = HSTRING::from(serde_json::json!({ "origin": origin }).to_string());
        let _ = unsafe { self.wv.CallDevToolsProtocolMethod(w!("Network.getCertificate"), &args, &done) };
    }

    fn cookie_manager(&self) -> Result<ICoreWebView2CookieManager> {
        unsafe { self.profile()?.cast::<ICoreWebView2Profile5>()?.CookieManager() }
    }

    /// The cookies of all sites.
    pub fn cookies(&self, then: impl FnOnce(Vec<ICoreWebView2Cookie>) + 'static) {
        let done = GetCookiesCompletedHandler::create(Box::new(move |_, list| {
            let mut n = 0;
            let _ = list.as_ref().map(|l| unsafe { l.Count(&mut n) });
            then((0..n).filter_map(|i| unsafe { list.as_ref()?.GetValueAtIndex(i) }.ok()).collect());
            Ok(())
        }));
        let _ = self.cookie_manager().and_then(|m| unsafe { m.GetCookies(w!(""), &done) });
    }
}

/// Work in the hidden page is over, so that page can go.
fn done(id: u32) {
    if is_panel(id) {
        push_for(id, Ev::JobDone);
    }
}

/// Whether a cookie is for this site, or for one that this is a part of.
pub fn belongs(c: &ICoreWebView2Cookie, site: &str) -> bool {
    let of = text(|p| unsafe { c.Domain(p) });
    let (of, site) = (of.trim_start_matches('.'), site.trim_start_matches("www."));
    let part = |a: &str, b: &str| a == b || a.strip_suffix(b).is_some_and(|rest| rest.ends_with('.'));
    part(of, site) || part(site, of)
}

fn clear(profile: &ICoreWebView2Profile7, id: u32, from: u64, kinds: i32, back: Vec<ICoreWebView2Cookie>) {
    let again = profile.clone();
    let done = ClearBrowsingDataCompletedHandler::create(Box::new(move |res| {
        if !back.is_empty() {
            let m = unsafe { again.cast::<ICoreWebView2Profile5>()?.CookieManager()? };
            back.iter().for_each(|c| drop(unsafe { m.AddOrUpdateCookie(c) }));
        }
        push_for(id, Ev::Cleared(res.is_ok()));
        Ok(())
    }));
    let kinds = COREWEBVIEW2_BROWSING_DATA_KINDS(kinds);
    let start = |p: ICoreWebView2Profile2| unsafe { if from > 0 { p.ClearBrowsingDataInTimeRange(kinds, from as f64, f64::MAX, &done) } else { p.ClearBrowsingData(kinds, &done) } };
    if profile.cast::<ICoreWebView2Profile2>().and_then(start).is_err() {
        push_for(id, Ev::Cleared(false));
    }
}

/// What "Clear browsing data" can clear, by its place on that page.
pub const CLEAR_KINDS: [i32; 6] = [
    COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY.0,
    COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE.0,
    COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE.0,
    COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY.0,
    COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL.0,
    COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE.0,
];

/// Which process holds which pages. Reports `Ev::Processes`.
pub fn processes(env: &ICoreWebView2Environment) -> Result<()> {
    let to = here();
    let done = GetProcessExtendedInfosCompletedHandler::create(Box::new(move |_, list| {
        let mut out = vec![];
        if let Some(list) = list {
            unsafe {
                let mut n = 0;
                list.Count(&mut n)?;
                for i in 0..n {
                    let p = list.GetValueAtIndex(i)?;
                    let info = p.ProcessInfo()?;
                    let (mut id, mut kind) = (0, COREWEBVIEW2_PROCESS_KIND_BROWSER);
                    info.ProcessId(&mut id)?;
                    let _ = info.Kind(&mut kind);
                    let renderer = kind == COREWEBVIEW2_PROCESS_KIND_RENDERER;
                    let (mut pages, mut owners, mut more) = (vec![], vec![], BOOL(0));
                    let frames = p.AssociatedFrameInfos()?.GetIterator()?;
                    frames.HasCurrent(&mut more)?;
                    while more.as_bool() {
                        let f = frames.GetCurrent()?;
                        if let Ok(f2) = f.cast::<ICoreWebView2FrameInfo2>() {
                            match f2.ParentFrameInfo() {
                                Err(_) => pages.push(text(|p| f.Source(p))),
                                Ok(mut top) if renderer => {
                                    for _ in 0..16 {
                                        let Ok(up) = top.cast::<ICoreWebView2FrameInfo2>().and_then(|x| x.ParentFrameInfo()) else { break };
                                        top = up;
                                    }
                                    let url = text(|p| top.Source(p));
                                    if !url.is_empty() && !owners.contains(&url) {
                                        owners.push(url);
                                    }
                                }
                                Ok(_) => {}
                            }
                        }
                        frames.MoveNext(&mut more)?;
                    }
                    out.push(Process { id: id as u32, renderer, pages, owners });
                }
            }
        }
        push_to(to, Ev::Processes(out));
        Ok(())
    }));
    unsafe { env.cast::<ICoreWebView2Environment13>()?.GetProcessExtendedInfos(&done) }
}

/// The engine waits for what is chosen in the right-click menu it asked for, until the last item of it is gone.
pub struct Choice {
    args: ICoreWebView2ContextMenuRequestedEventArgs,
    wait: ICoreWebView2Deferral,
}

impl Choice {
    pub fn choose(&self, item: i32) {
        let _ = unsafe { self.args.SetSelectedCommandId(item) };
    }
}

impl Drop for Choice {
    fn drop(&mut self) {
        let _ = unsafe { self.wait.Complete() };
    }
}

/// The engine's own items, as ours.
unsafe fn engine_items(wv: &ICoreWebView2, list: &ICoreWebView2ContextMenuItemCollection, choice: &Rc<Choice>, dev: bool, m: &mut Vec<Item>) -> Result<()> {
    unsafe {
        let mut n = 0;
        list.Count(&mut n)?;
        for i in 0..n {
            let item = list.GetValueAtIndex(i)?;
            let name = text(|p| item.Name(p));
            if matches!(name.as_str(), "openLinkInNewWindow" | "share" | "webCapture" | "webSelect" | "createQrCode") || name == "inspectElement" && !dev {
                continue;
            }
            let (mut kind, mut id) = (COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND, 0);
            item.Kind(&mut kind)?;
            if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR {
                m.push(Item::Line);
                continue;
            }
            item.CommandId(&mut id)?;
            let (label, key) = (without_marks(&text(|p| item.Label(p))), text(|p| item.ShortcutKeyDescription(p)));
            let label = if name == "reload" && label == "Refresh" { "Reload".into() } else { label }; // as everywhere else here
            let label = if key.is_empty() { label } else { format!("{label}\t{key}") };
            let ev = Ev::Chosen(choice.clone(), id);
            let mine = if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU {
                let mut inside = vec![];
                engine_items(wv, &item.Children()?, choice, dev, &mut inside)?;
                Item::More(label, inside)
            } else if !flag(|b| item.IsEnabled(b)) || name == "forward" && !flag(|b| wv.CanGoForward(b)) {
                Item::Off(label)
            } else if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND {
                Item::Do(ev, label)
            } else {
                Item::Tick(ev, label, flag(|b| item.IsChecked(b)))
            };
            m.push(match crate::app::engine_icon(&name) {
                Some(icon) => Item::With(icon, mine.into()),
                None => mine,
            });
        }
        Ok(())
    }
}

/// A label without the signs for underlined letters: "Save &as" is "Save as", and "A && B" is "A & B".
fn without_marks(label: &str) -> String {
    let mut out = String::new();
    let mut chars = label.chars();
    while let Some(c) = chars.next() {
        out.extend(if c == '&' { chars.next() } else { Some(c) });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};

    #[test]
    fn pictures_in_icons() {
        let entry = |side: u8, size: u32, at: u32| [&[side, side, 0, 0, 1, 0, 32, 0][..], &size.to_le_bytes(), &at.to_le_bytes()].concat();
        let png = |n: u8| [&b"\x89PNG"[..], &[n]].concat();
        let ico = |entries: Vec<u8>| [&[0, 0, 1, 0, 2, 0][..], &entries, &png(1), &png(2)].concat();
        assert_eq!(inner(&ico([entry(16, 5, 38), entry(0, 5, 43)].concat())), png(2));
        assert_eq!(inner(&ico([entry(16, 5, 38), entry(64, 500, 43)].concat())), png(1));
        for whole in [ico([entry(16, 4, 40), entry(32, 4, u32::MAX)].concat()), b"\0\0\x01\0".to_vec(), png(3), vec![]] {
            assert_eq!(inner(&whole), whole);
        }
    }

    #[test]
    fn no_huge_pictures() {
        let mut token = 0;
        unsafe { GdiplusStartup(&mut token, &GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() }, std::ptr::null_mut()) };
        // one white point on a canvas of `side` by `side`
        let gif = |side: u16| [&b"GIF89a"[..], &side.to_le_bytes(), &side.to_le_bytes(), &[0x80, 0, 0, 255, 255, 255, 0, 0, 0, 0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 1, 0, 0x3b]].concat();
        assert_eq!(picture(&gif(1)).map(|p| (p.2, p.3)), Some((1, 1)));
        assert_eq!(picture(&gif(2048)).map(|p| (p.2, p.3)), Some((2048, 2048)));
        assert!(picture(&gif(16000)).is_none() && icon_of(&gif(16000), 16, false).is_invalid() && look_of(&gif(16000)) == (false, 0));
        assert!(picture(b"").is_none() && picture(b"GIF89a").is_none());
    }

    #[test]
    fn labels_of_the_engine() {
        assert_eq!(without_marks("Save &as..."), "Save as...");
        assert_eq!(without_marks("&Search for \"A && B\""), "Search for \"A & B\"");
    }

    #[test]
    fn sizes_of_pop_ups() {
        assert_eq!(fits("chrome-extension://abc/p.html", "fit 400 210 0"), Some(("abc".into(), [400, 210, 0])));
        for (from, word) in [("https://abc/p.html", "fit 1 2 3"), ("chrome-extension://abc/", "fit 1 2"), ("chrome-extension://abc/", "fit 1 2 3 4"), ("chrome-extension://abc/", "fit -1 2 3"), ("chrome-extension://abc/", "fit 1 2 99999"), ("chrome-extension://abc/", "fit 1  3")] {
            assert_eq!(fits(from, word), None, "{from} {word}");
        }
    }

    #[test]
    fn secure_first() {
        let o = Options { https: true, clean: true, ..Default::default() };
        assert_eq!(better("http://example.com/a?b=1", &o).as_deref(), Some("https://example.com/a?b=1"));
        assert_eq!(better("http://example.com/?utm_source=x", &o).as_deref(), Some("https://example.com/"));
        for u in ["https://example.com/", "http://localhost/", "http://nas/", "http://192.168.1.1/", "http://a.com:8080/", "http://pc.local/", "http://[::1]/", "file:///c:/x", "about:blank"] {
            assert_eq!(better(u, &o), None, "{u}");
        }
        assert_eq!(better("http://example.com/", &Options::default()), None);
    }
}

#[cfg(test)]
mod engine_tests {
    use super::*;

    #[test]
    fn nothing_else_reaches_the_command_line() {
        for ok in ["127.0.0.1:8080", "socks5://proxy.example:1080", "http://[::1]:3128"] {
            assert!(good_proxy(ok), "{ok}");
        }
        for bad in ["", "example.com", "a:0", "a:99999", "a:80 --no-sandbox", "ftp://a:80", "a;b:80", ":80", "\"a:80"] {
            assert!(!good_proxy(bad), "{bad}");
        }
        assert!(good_language("de") && good_language("pt-BR") && good_language("zh-Hans-CN"));
        assert!(!good_language("") && !good_language("german") && !good_language("de --x") && !good_language("d"));
        let e = Engine { gpu: false, extensions: true, proxy: "a:80".into(), language: String::new() };
        assert_eq!(Engine::read(&e.line()).line(), "0 1 a:80 -");
        assert_eq!(Engine::read("").line(), "1 1 - -");
    }
}
