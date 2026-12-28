#![windows_subsystem = "windows"]
//! A plain Win32 window with tabs and an address bar around Servo.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::Write;
use std::num::NonZeroIsize;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use dpi::PhysicalSize;
use euclid::Scale;
use raw_window_handle::{DisplayHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
use servo::{
    Code, ConsoleLogLevel, ContextMenuAction, ContextMenuItem, CreateNewWebViewRequest, Cursor, DevicePoint, EmbedderControl,
    EventLoopWaker, InputEvent, Key, KeyState, KeyboardEvent, LoadStatus, Location, Modifiers, MouseButton, MouseButtonAction,
    MouseButtonEvent, MouseLeftViewportEvent, MouseMoveEvent, NamedKey, Opts, PrefValue, Preferences, RenderingContext,
    SelectElementOptionOrOptgroup, Servo, ServoBuilder, SimpleDialog, WebView, WebViewBuilder, WebViewDelegate, WheelDelta,
    WheelEvent, WheelMode, WindowRenderingContext,
};
use url::Url;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

/// Servo has something to do
const WAKE: u32 = WM_APP;
/// something in `App::later` waits
const LATER: u32 = WM_APP + 1;

const BACK: usize = 1;
const FORWARD: usize = 2;
const RELOAD: usize = 3;
const NEW_TAB: usize = 4;
const CLOSE_TAB: usize = 5;
const SITE: usize = 100;

const SITES: [(&str, &str); 8] = [
    ("Gmail", "https://mail.google.com/"),
    ("Twitch", "https://www.twitch.tv/"),
    ("X", "https://x.com/"),
    ("YouTube", "https://www.youtube.com/"),
    ("Google", "https://www.google.com/"),
    ("Wikipedia", "https://en.wikipedia.org/wiki/Web_browser"),
    ("Reddit", "https://www.reddit.com/"),
    ("GitHub", "https://github.com/servo/servo"),
];

/// What Servo's own test browser switches on with "experimental web platform features". More websites work with them.
const EXPERIMENTAL: [&str; 20] = [
    "dom_async_clipboard_enabled",
    "dom_entries_api_enabled",
    "dom_exec_command_enabled",
    "dom_fontface_enabled",
    "dom_indexeddb_enabled",
    "dom_intersection_observer_enabled",
    "dom_navigator_protocol_handlers_enabled",
    "dom_notification_enabled",
    "dom_offscreen_canvas_enabled",
    "dom_permissions_enabled",
    "dom_sanitizer_enabled",
    "dom_storage_manager_api_enabled",
    "dom_webgl2_enabled",
    "layout_css_aspect_ratio_enabled",
    "layout_css_backdrop_filter_enabled",
    "layout_css_columns_enabled",
    "layout_css_container_queries_enabled",
    "layout_css_ellipse_corners_enabled",
    "layout_css_font_variations_enabled",
    "layout_css_writing_mode_enabled",
];

/// Shown from the message loop, because a box with its own message loop may not run inside Servo's callbacks.
enum Later {
    Control(EmbedderControl),
    Close(WebView),
    Crashed(String),
}

struct App {
    window: HWND,
    page: HWND,
    address: HWND,
    tab_bar: HWND,
    buttons: Vec<HWND>,
    font: Cell<HFONT>,
    servo: RefCell<Option<Servo>>,
    context: RefCell<Option<Rc<WindowRenderingContext>>>,
    tabs: RefCell<Vec<WebView>>,
    active: Cell<usize>,
    later: RefCell<VecDeque<Later>>,
    mouse_inside: Cell<bool>,
    spinning: Cell<bool>,
    woken: Arc<AtomicBool>,
    log: RefCell<Option<std::fs::File>>,
    start: Instant,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

fn app() -> Option<Rc<App>> {
    APP.with(|a| a.borrow().clone())
}

struct Waker {
    window: isize,
    woken: Arc<AtomicBool>,
}

impl EventLoopWaker for Waker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(Waker { window: self.window, woken: self.woken.clone() })
    }

    fn wake(&self) {
        // one message in the queue is enough
        if !self.woken.swap(true, Ordering::AcqRel) {
            unsafe {
                if PostMessageW(Some(HWND(self.window as *mut _)), WAKE, WPARAM(0), LPARAM(0)).is_err() {
                    self.woken.store(false, Ordering::Release);
                }
            }
        }
    }
}

/// Servo's callbacks. They only note things down or change the toolbar.
struct Delegate;

impl WebViewDelegate for Delegate {
    fn notify_new_frame_ready(&self, _: WebView) {
        if let Some(app) = app() {
            unsafe {
                let _ = InvalidateRect(Some(app.page), None, false);
            }
        }
    }

    fn notify_url_changed(&self, view: WebView, url: Url) {
        let Some(app) = app() else { return };
        app.note(&format!("address {url}"));
        if app.is_active(&view) {
            app.show_address();
        }
    }

    fn notify_page_title_changed(&self, _: WebView, title: Option<String>) {
        let Some(app) = app() else { return };
        app.note(&format!("title {}", title.unwrap_or_default()));
        app.show_titles();
    }

    fn notify_load_status_changed(&self, _: WebView, status: LoadStatus) {
        let Some(app) = app() else { return };
        app.note(&format!("load {status:?}"));
        app.show_buttons();
        app.show_titles();
    }

    fn notify_history_changed(&self, _: WebView, _: Vec<Url>, _: usize) {
        if let Some(app) = app() {
            app.show_buttons();
        }
    }

    fn notify_closed(&self, view: WebView) {
        if let Some(app) = app() {
            app.later(Later::Close(view));
        }
    }

    fn notify_crashed(&self, _: WebView, reason: String, backtrace: Option<String>) {
        if let Some(app) = app() {
            app.note(&format!("crash {reason}\n{}", backtrace.unwrap_or_default()));
            app.later(Later::Crashed(reason));
        }
    }

    fn show_console_message(&self, _: WebView, level: ConsoleLogLevel, message: String) {
        if let (Some(app), ConsoleLogLevel::Error) = (app(), level) {
            app.note(&format!("page error {}", message.replace('\n', " ").chars().take(400).collect::<String>()));
        }
    }

    fn request_create_new(&self, _: WebView, request: CreateNewWebViewRequest) {
        let Some(app) = app() else { return };
        let context = app.context.borrow().clone();
        if let Some(context) = context {
            let view = request.builder(context).hidpi_scale_factor(app.scale()).delegate(Rc::new(Delegate)).build();
            app.add_tab(view);
        }
    }

    fn show_embedder_control(&self, _: WebView, control: EmbedderControl) {
        if let Some(app) = app() {
            app.later(Later::Control(control));
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn text_of(window: HWND) -> String {
    unsafe {
        let mut text = vec![0; GetWindowTextLengthW(window) as usize + 1];
        let n = GetWindowTextW(window, &mut text);
        String::from_utf16_lossy(&text[..n as usize])
    }
}

fn set_text(window: HWND, text: &str) {
    if text_of(window) != text {
        unsafe {
            let _ = SetWindowTextW(window, PCWSTR(wide(text).as_ptr()));
        }
    }
}

/// An address, or a search for anything else.
fn to_url(text: &str) -> Option<Url> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if text.contains("://") || text.starts_with("about:") || text.starts_with("data:") {
        return Url::parse(text).ok();
    }
    if text.contains('.') && !text.contains(' ') {
        return Url::parse(&format!("https://{text}")).ok();
    }
    Url::parse_with_params("https://duckduckgo.com/html/", [("q", text)]).ok()
}

/// What Task Manager shows: memory only this program uses.
fn memory_mb() -> usize {
    unsafe {
        let mut m = PROCESS_MEMORY_COUNTERS_EX2::default();
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        m.cb = size;
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, size).as_bool() {
            // older versions of Windows leave the first one empty
            (if m.PrivateWorkingSetSize > 0 { m.PrivateWorkingSetSize } else { m.PrivateUsage }) >> 20
        } else {
            0
        }
    }
}

impl App {
    fn note(&self, line: &str) {
        if let Some(log) = self.log.borrow_mut().as_mut() {
            let _ = writeln!(log, "{:.1} {line}", self.start.elapsed().as_secs_f32());
        }
    }

    fn later(&self, what: Later) {
        self.later.borrow_mut().push_back(what);
        unsafe {
            let _ = PostMessageW(Some(self.window), LATER, WPARAM(0), LPARAM(0));
        }
    }

    fn dpi(&self) -> i32 {
        unsafe { GetDpiForWindow(self.window) as i32 }
    }

    fn scale<T, U>(&self) -> Scale<f32, T, U> {
        Scale::new(self.dpi() as f32 / 96.0)
    }

    fn view(&self) -> Option<WebView> {
        self.tabs.borrow().get(self.active.get()).cloned()
    }

    fn is_active(&self, view: &WebView) -> bool {
        self.view().is_some_and(|v| v.id() == view.id())
    }

    fn page_size(&self) -> PhysicalSize<u32> {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.page, &mut r);
        }
        PhysicalSize::new((r.right.max(1)) as u32, (r.bottom.max(1)) as u32)
    }

    fn spin(&self) {
        // a box that is open runs the message loop too
        if self.spinning.replace(true) {
            return;
        }
        let servo = self.servo.borrow().clone();
        if let Some(servo) = servo {
            servo.spin_event_loop();
        }
        self.spinning.set(false);
        if self.woken.load(Ordering::Acquire) {
            unsafe {
                let _ = PostMessageW(Some(self.window), WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }

    fn send(&self, event: InputEvent) {
        if let Some(view) = self.view() {
            view.notify_input_event(event);
        }
    }

    fn open(&self, url: Url) {
        let servo = self.servo.borrow().clone();
        let context = self.context.borrow().clone();
        if let (Some(servo), Some(context)) = (servo, context) {
            let view =
                WebViewBuilder::new(&servo, context).url(url).hidpi_scale_factor(self.scale()).delegate(Rc::new(Delegate)).build();
            self.add_tab(view);
        }
    }

    fn add_tab(&self, view: WebView) {
        let i = self.tabs.borrow().len();
        self.tabs.borrow_mut().push(view);
        unsafe {
            let mut text = wide("New tab");
            let item = TCITEMW { mask: TCIF_TEXT, pszText: windows::core::PWSTR(text.as_mut_ptr()), ..Default::default() };
            SendMessageW(self.tab_bar, TCM_INSERTITEMW, Some(WPARAM(i)), Some(LPARAM(&item as *const _ as isize)));
        }
        self.select(i);
    }

    fn select(&self, i: usize) {
        let Some(new) = self.tabs.borrow().get(i).cloned() else { return };
        if let Some(old) = self.view()
            && old.id() != new.id()
        {
            old.set_focused(false);
            old.hide();
        }
        self.active.set(i);
        new.show();
        new.set_focused(true);
        new.resize(self.page_size());
        unsafe {
            SendMessageW(self.tab_bar, TCM_SETCURSEL, Some(WPARAM(i)), None);
            let _ = InvalidateRect(Some(self.page), None, false);
        }
        self.show_address();
        self.show_buttons();
        self.show_titles();
    }

    fn close(&self, i: usize) {
        if self.tabs.borrow().len() <= 1 {
            unsafe {
                let _ = PostMessageW(Some(self.window), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            return;
        }
        if i >= self.tabs.borrow().len() {
            return;
        }
        let active = self.active.get();
        let next = if i < active || active + 1 == self.tabs.borrow().len() { active - 1 } else { active };
        let gone = self.tabs.borrow_mut().remove(i);
        drop(gone);
        unsafe {
            SendMessageW(self.tab_bar, TCM_DELETEITEM, Some(WPARAM(i)), None);
        }
        self.active.set(usize::MAX);
        self.select(next);
    }

    fn show_address(&self) {
        unsafe {
            if GetFocus() == self.address {
                return; // somebody is typing
            }
        }
        set_text(self.address, &self.view().and_then(|v| v.url()).map(|u| u.to_string()).unwrap_or_default());
    }

    fn show_buttons(&self) {
        let view = self.view();
        unsafe {
            let _ = EnableWindow(self.buttons[0], view.as_ref().is_some_and(|v| v.can_go_back()));
            let _ = EnableWindow(self.buttons[1], view.as_ref().is_some_and(|v| v.can_go_forward()));
        }
    }

    fn show_titles(&self) {
        let titles: Vec<String> = self
            .tabs
            .borrow()
            .iter()
            .map(|v| {
                let name = v.page_title().filter(|t| !t.is_empty());
                let name = name.or_else(|| v.url().map(|u| u.host_str().unwrap_or(u.as_str()).to_string()));
                let name = name.unwrap_or_else(|| "New tab".into());
                if matches!(v.load_status(), LoadStatus::Complete | LoadStatus::Stopped) { name } else { format!("… {name}") }
            })
            .collect();
        for (i, title) in titles.iter().enumerate() {
            let mut text = wide(&title.replace('&', "&&").chars().take(28).collect::<String>());
            let item = TCITEMW { mask: TCIF_TEXT, pszText: windows::core::PWSTR(text.as_mut_ptr()), ..Default::default() };
            unsafe {
                SendMessageW(self.tab_bar, TCM_SETITEMW, Some(WPARAM(i)), Some(LPARAM(&item as *const _ as isize)));
            }
        }
        let title = titles.get(self.active.get()).map(String::as_str).unwrap_or_default();
        set_text(self.window, &format!("{} MB in all tabs · {title} · Servo test", memory_mb()));
    }

    fn layout(&self) {
        let d = self.dpi();
        let px = |n: i32| n * d / 96;
        unsafe {
            let mut r = RECT::default();
            let _ = GetClientRect(self.window, &mut r);
            if r.right == 0 {
                return; // minimised
            }
            let (row, gap) = (px(28), px(4));
            let _ = MoveWindow(self.tab_bar, 0, gap, r.right, row, true);
            let y = row + 2 * gap;
            let mut x = gap;
            for (i, &button) in self.buttons.iter().enumerate() {
                if i < 5 {
                    let w = px(if i < 3 { 32 } else { 66 });
                    let _ = MoveWindow(button, x, y, w, row, true);
                    x += w + gap;
                }
            }
            let _ = MoveWindow(self.address, x, y + px(2), r.right - x - gap, row - px(4), true);
            let y = y + row + gap;
            let mut x = gap;
            for &button in &self.buttons[5..] {
                let _ = MoveWindow(button, x, y, px(78), px(24), true);
                x += px(78) + gap;
            }
            let y = y + px(24) + gap;
            let _ = MoveWindow(self.page, 0, y, r.right, (r.bottom - y).max(1), true);
        }
    }

    fn set_font(&self) {
        unsafe {
            let font = CreateFontW(
                -12 * self.dpi() / 96, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY, 0, w!("Segoe UI"),
            );
            for &w in self.buttons.iter().chain([&self.address, &self.tab_bar]) {
                SendMessageW(w, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            }
            let old = self.font.replace(font);
            if !old.is_invalid() {
                let _ = DeleteObject(old.into());
            }
        }
    }

    fn command(&self, id: usize) {
        let view = self.view();
        match (id, view) {
            (BACK, Some(v)) if v.can_go_back() => {
                v.go_back(1);
            }
            (FORWARD, Some(v)) if v.can_go_forward() => {
                v.go_forward(1);
            }
            (RELOAD, Some(v)) => v.reload(),
            (NEW_TAB, _) => {
                self.open(Url::parse("about:blank").unwrap());
                unsafe {
                    let _ = SetFocus(Some(self.address));
                    SendMessageW(self.address, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                }
                return;
            }
            (CLOSE_TAB, _) => self.close(self.active.get()),
            (id, Some(v)) if (SITE..SITE + SITES.len()).contains(&id) => v.load(Url::parse(SITES[id - SITE].1).unwrap()),
            _ => {}
        }
        unsafe {
            let _ = SetFocus(Some(self.page));
        }
    }

    /// Keys of the browser itself. True when the page should not get the key.
    fn shortcut(&self, target: HWND, key: VIRTUAL_KEY) -> bool {
        let (ctrl, alt) = (down(VK_CONTROL), down(VK_MENU));
        match key {
            VK_RETURN if target == self.address => {
                if let (Some(url), Some(view)) = (to_url(&text_of(self.address)), self.view()) {
                    view.load(url);
                    unsafe {
                        let _ = SetFocus(Some(self.page));
                    }
                }
            }
            VK_ESCAPE if target == self.address => unsafe {
                let _ = SetFocus(Some(self.page));
                self.show_address();
            },
            VK_F5 => self.command(RELOAD),
            VK_LEFT if alt && !ctrl => self.command(BACK),
            VK_RIGHT if alt && !ctrl => self.command(FORWARD),
            VK_L if ctrl && !alt => unsafe {
                let _ = SetFocus(Some(self.address));
                SendMessageW(self.address, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            },
            VK_R if ctrl && !alt => self.command(RELOAD),
            VK_T if ctrl && !alt => self.command(NEW_TAB),
            VK_W if ctrl && !alt => self.command(CLOSE_TAB),
            VK_TAB if ctrl => {
                let n = self.tabs.borrow().len();
                let step = if down(VK_SHIFT) { n - 1 } else { 1 };
                self.select((self.active.get() + step) % n);
            }
            _ => return false,
        }
        true
    }

    fn do_later(&self) {
        // taken out first: a box runs the message loop, which may come here again
        loop {
            let Some(what) = self.later.borrow_mut().pop_front() else { return };
            match what {
                Later::Close(view) => {
                    let i = self.tabs.borrow().iter().position(|v| v.id() == view.id());
                    if let Some(i) = i {
                        self.close(i);
                    }
                }
                Later::Crashed(reason) => set_text(self.window, &format!("This page crashed: {reason}")),
                Later::Control(control) => self.control(control),
            }
        }
    }

    fn control(&self, control: EmbedderControl) {
        let ask = |text: &str, style| unsafe {
            MessageBoxW(Some(self.window), PCWSTR(wide(text).as_ptr()), w!("The page says"), style) == IDOK
        };
        match control {
            EmbedderControl::SimpleDialog(SimpleDialog::Alert(d)) => {
                ask(d.message(), MB_OK);
                d.confirm();
            }
            EmbedderControl::SimpleDialog(SimpleDialog::Confirm(d)) => {
                if ask(d.message(), MB_OKCANCEL) { d.confirm() } else { d.dismiss() }
            }
            EmbedderControl::SelectElement(mut select) => {
                let mut items = Vec::new();
                for option in select.options() {
                    match option {
                        SelectElementOptionOrOptgroup::Option(o) => items.push((o.label.clone(), o.id, o.is_disabled)),
                        SelectElementOptionOrOptgroup::Optgroup { label, options } => {
                            items.push((label.clone(), 0, true));
                            items.extend(options.iter().map(|o| (format!("    {}", o.label), o.id, o.is_disabled)));
                        }
                    }
                }
                let at = select.position();
                let labels: Vec<_> = items.iter().map(|(label, _, off)| Some((label.as_str(), !off))).collect();
                if let Some(i) = self.menu(&labels, at.min.x, at.max.y) {
                    select.select(vec![items[i].1]);
                }
                select.submit();
            }
            EmbedderControl::ContextMenu(menu) => {
                let actions: Vec<Option<ContextMenuAction>> = menu
                    .items()
                    .iter()
                    .map(|i| if let ContextMenuItem::Item { action, .. } = i { Some(*action) } else { None })
                    .collect();
                let labels: Vec<_> = menu
                    .items()
                    .iter()
                    .map(|i| if let ContextMenuItem::Item { label, enabled, .. } = i { Some((label.as_str(), *enabled)) } else { None })
                    .collect();
                let at = menu.position();
                let chosen = self.menu(&labels, at.min.x, at.min.y);
                match chosen.and_then(|i| actions[i]) {
                    Some(action) => menu.select(action),
                    None => menu.dismiss(),
                }
            }
            // prompts, files and colours aren't here yet: dropping one tells the page that nothing was chosen
            _ => {}
        }
    }

    /// Shows a menu at a place in the page. `None` in `items` is a line. Gives the number of the chosen one.
    fn menu(&self, items: &[Option<(&str, bool)>], x: i32, y: i32) -> Option<usize> {
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            for (i, item) in items.iter().enumerate() {
                let _ = match item {
                    Some((label, on)) => {
                        let text = wide(&label.replace('&', "&&"));
                        AppendMenuW(menu, if *on { MF_STRING } else { MF_STRING | MF_GRAYED }, i + 1, PCWSTR(text.as_ptr()))
                    }
                    None => AppendMenuW(menu, MF_SEPARATOR, 0, None),
                };
            }
            let mut p = POINT { x, y };
            let _ = ClientToScreen(self.page, &mut p);
            let chosen = TrackPopupMenu(menu, TPM_RETURNCMD, p.x, p.y, None, self.window, None).0;
            let _ = DestroyMenu(menu);
            (chosen > 0).then(|| chosen as usize - 1)
        }
    }

    /// Gives a key to the page. `typed` is the text that Windows made of it.
    fn key(&self, pressed: bool, key: VIRTUAL_KEY, info: isize, typed: Option<String>) {
        let mut modifiers = modifiers();
        let named = named_key(key);
        let letter = (0x30..=0x39).contains(&key.0) || (0x41..=0x5A).contains(&key.0);
        let value = if let Some(named) = named {
            Key::Named(named)
        } else if let Some(typed) = typed.filter(|t| !t.chars().any(char::is_control)) {
            // AltGr counts as Ctrl and Alt, but it only makes another letter
            if modifiers.contains(Modifiers::CONTROL | Modifiers::ALT) {
                modifiers.remove(Modifiers::CONTROL | Modifiers::ALT);
            }
            Key::Character(typed)
        } else if letter {
            // the letter on the key, so that Ctrl+C works with a Hebrew keyboard too
            let c = key.0 as u8 as char;
            Key::Character(if modifiers.contains(Modifiers::SHIFT) { c } else { c.to_ascii_lowercase() }.to_string())
        } else {
            Key::Named(NamedKey::Unidentified)
        };
        let code = match key.0 {
            0x30..=0x39 => format!("Digit{}", key.0 as u8 as char),
            0x41..=0x5A => format!("Key{}", key.0 as u8 as char),
            _ => match key {
                VK_SPACE => "Space".into(),
                VK_CONTROL => "ControlLeft".into(),
                VK_SHIFT => "ShiftLeft".into(),
                VK_MENU => "AltLeft".into(),
                _ => named.map(|n| n.to_string()).unwrap_or_default(),
            },
        };
        self.send(InputEvent::Keyboard(KeyboardEvent::new_without_event(
            if pressed { KeyState::Down } else { KeyState::Up },
            value,
            code.parse().unwrap_or(Code::Unidentified),
            Location::Standard,
            modifiers,
            pressed && info & (1 << 30) != 0,
            false,
        )));
    }
}

fn down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

fn modifiers() -> Modifiers {
    let mut m = Modifiers::empty();
    m.set(Modifiers::CONTROL, down(VK_CONTROL));
    m.set(Modifiers::SHIFT, down(VK_SHIFT));
    m.set(Modifiers::ALT, down(VK_MENU));
    m
}

fn named_key(key: VIRTUAL_KEY) -> Option<NamedKey> {
    Some(match key {
        VK_RETURN => NamedKey::Enter,
        VK_BACK => NamedKey::Backspace,
        VK_TAB => NamedKey::Tab,
        VK_ESCAPE => NamedKey::Escape,
        VK_DELETE => NamedKey::Delete,
        VK_INSERT => NamedKey::Insert,
        VK_HOME => NamedKey::Home,
        VK_END => NamedKey::End,
        VK_PRIOR => NamedKey::PageUp,
        VK_NEXT => NamedKey::PageDown,
        VK_LEFT => NamedKey::ArrowLeft,
        VK_RIGHT => NamedKey::ArrowRight,
        VK_UP => NamedKey::ArrowUp,
        VK_DOWN => NamedKey::ArrowDown,
        VK_SHIFT => NamedKey::Shift,
        VK_CONTROL => NamedKey::Control,
        VK_MENU => NamedKey::Alt,
        VK_CAPITAL => NamedKey::CapsLock,
        _ => return None,
    })
}

fn cursor(cursor: Cursor) -> PCWSTR {
    match cursor {
        Cursor::Pointer | Cursor::Grab | Cursor::Grabbing => IDC_HAND,
        Cursor::Text | Cursor::VerticalText => IDC_IBEAM,
        Cursor::Wait => IDC_WAIT,
        Cursor::Progress => IDC_APPSTARTING,
        Cursor::Crosshair | Cursor::Cell => IDC_CROSS,
        Cursor::Help => IDC_HELP,
        Cursor::Move | Cursor::AllScroll => IDC_SIZEALL,
        Cursor::NotAllowed | Cursor::NoDrop => IDC_NO,
        Cursor::EResize | Cursor::WResize | Cursor::EwResize | Cursor::ColResize => IDC_SIZEWE,
        Cursor::NResize | Cursor::SResize | Cursor::NsResize | Cursor::RowResize => IDC_SIZENS,
        Cursor::NeResize | Cursor::SwResize | Cursor::NeswResize => IDC_SIZENESW,
        Cursor::NwResize | Cursor::SeResize | Cursor::NwseResize => IDC_SIZENWSE,
        _ => IDC_ARROW,
    }
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if let Some(app) = app().filter(|a| a.window == window) {
            match message {
                WAKE => {
                    app.woken.store(false, Ordering::Release);
                    app.spin();
                    return LRESULT(0);
                }
                LATER => {
                    app.do_later();
                    return LRESULT(0);
                }
                WM_SIZE => {
                    app.layout();
                    return LRESULT(0);
                }
                WM_TIMER => {
                    app.show_titles();
                    return LRESULT(0);
                }
                WM_COMMAND if (w.0 >> 16) as u32 == BN_CLICKED => {
                    app.command(w.0 & 0xFFFF);
                    return LRESULT(0);
                }
                WM_NOTIFY => {
                    let about = &*(l.0 as *const NMHDR);
                    if about.hwndFrom == app.tab_bar && about.code == TCN_SELCHANGE {
                        let i = SendMessageW(app.tab_bar, TCM_GETCURSEL, None, None).0;
                        app.select(i as usize);
                        let _ = SetFocus(Some(app.page));
                    }
                }
                WM_SETFOCUS => {
                    let _ = SetFocus(Some(app.page));
                    return LRESULT(0);
                }
                WM_DPICHANGED => {
                    let r = &*(l.0 as *const RECT);
                    let _ = SetWindowPos(window, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                    app.set_font();
                    app.layout();
                    let tabs = app.tabs.borrow().clone();
                    for view in tabs {
                        view.set_hidpi_scale_factor(app.scale());
                    }
                    return LRESULT(0);
                }
                WM_DESTROY => {
                    PostQuitMessage(0);
                    return LRESULT(0);
                }
                _ => {}
            }
        }
        DefWindowProcW(window, message, w, l)
    }
}

unsafe extern "system" fn page_proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let Some(app) = app() else { return DefWindowProcW(window, message, w, l) };
        let (x, y) = ((l.0 & 0xFFFF) as i16 as f32, ((l.0 >> 16) & 0xFFFF) as i16 as f32);
        let button = |action, button| {
            app.send(InputEvent::MouseButton(MouseButtonEvent::new(action, button, DevicePoint::new(x, y).into())));
        };
        let side = || if (w.0 >> 16) & 0xFFFF == 1 { MouseButton::Back } else { MouseButton::Forward };
        match message {
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                BeginPaint(window, &mut paint);
                let context = app.context.borrow().clone();
                if let (Some(view), Some(context)) = (app.view(), context) {
                    view.paint();
                    context.present();
                }
                let _ = EndPaint(window, &paint);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_SIZE => {
                if let Some(view) = app.view() {
                    view.resize(app.page_size());
                }
            }
            WM_MOUSEMOVE => {
                if !app.mouse_inside.replace(true) {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: window,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut track);
                }
                app.send(InputEvent::MouseMove(MouseMoveEvent::new(DevicePoint::new(x, y).into())));
            }
            WM_MOUSELEAVE => {
                app.mouse_inside.set(false);
                app.send(InputEvent::MouseLeftViewport(MouseLeftViewportEvent::default()));
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                let _ = SetFocus(Some(window));
                SetCapture(window);
                button(MouseButtonAction::Down, match message {
                    WM_LBUTTONDOWN => MouseButton::Primary,
                    WM_RBUTTONDOWN => MouseButton::Secondary,
                    _ => MouseButton::Auxiliary,
                });
            }
            WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
                let _ = ReleaseCapture();
                button(MouseButtonAction::Up, match message {
                    WM_LBUTTONUP => MouseButton::Primary,
                    WM_RBUTTONUP => MouseButton::Secondary,
                    _ => MouseButton::Auxiliary,
                });
            }
            WM_XBUTTONDOWN => button(MouseButtonAction::Down, side()),
            WM_XBUTTONUP => {
                button(MouseButtonAction::Up, side());
                app.command(if side() == MouseButton::Back { BACK } else { FORWARD });
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let mut p = POINT { x: x as i32, y: y as i32 };
                let _ = ScreenToClient(window, &mut p);
                let turn = (w.0 >> 16) as u16 as i16 as f64 / 120.0 * 76.0;
                let (x, y) = if message == WM_MOUSEWHEEL { (0.0, turn) } else { (-turn, 0.0) };
                app.send(InputEvent::Wheel(WheelEvent::new(
                    WheelDelta { x, y, z: 0.0, mode: WheelMode::DeltaPixel },
                    DevicePoint::new(p.x as f32, p.y as f32).into(),
                    modifiers(),
                )));
            }
            WM_SETCURSOR if (l.0 & 0xFFFF) as u32 == HTCLIENT => {
                let shape = app.view().map(|v| v.cursor()).unwrap_or_default();
                SetCursor(if shape == Cursor::None { None } else { LoadCursorW(None, cursor(shape)).ok() });
                return LRESULT(1);
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                // TranslateMessage has put the text of this key in the queue already
                let mut text = Vec::new();
                let mut m = MSG::default();
                while PeekMessageW(&mut m, Some(window), WM_CHAR, WM_DEADCHAR, PM_REMOVE).as_bool() {
                    if m.message == WM_CHAR {
                        text.push(m.wParam.0 as u16);
                    }
                }
                let typed = (!text.is_empty()).then(|| String::from_utf16_lossy(&text));
                app.key(true, VIRTUAL_KEY(w.0 as u16), l.0, typed);
                if message == WM_SYSKEYDOWN {
                    return DefWindowProcW(window, message, w, l); // Alt+F4
                }
            }
            WM_KEYUP => app.key(false, VIRTUAL_KEY(w.0 as u16), l.0, None),
            WM_SETFOCUS => {
                if let Some(view) = app.view() {
                    view.set_focused(true);
                }
            }
            _ => return DefWindowProcW(window, message, w, l),
        }
        LRESULT(0)
    }
}

fn main() {
    // aqualite-servo-test.exe [--log file] [address ...]
    let (mut log, mut start) = (None, Vec::new());
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--log" { log = args.next() } else { start.extend(to_url(&arg)) }
    }
    if start.is_empty() {
        start.push(Url::parse(SITES[5].1).unwrap());
    }
    rustls::crypto::aws_lc_rs::default_provider().install_default().expect("no TLS");

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        InitCommonControls();
        let module = GetModuleHandleW(None).unwrap();
        let arrow = LoadCursorW(None, IDC_ARROW).unwrap();
        let class = |name, proc: WNDPROC, background| {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: proc,
                hInstance: module.into(),
                hCursor: arrow,
                hbrBackground: background,
                lpszClassName: name,
                ..Default::default()
            });
        };
        class(w!("AqualiteServoTest"), Some(window_proc), HBRUSH((COLOR_BTNFACE.0 + 1) as *mut _));
        class(w!("AqualiteServoPage"), Some(page_proc), HBRUSH::default());
        let dpi = GetDpiForSystem() as i32;
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0), w!("AqualiteServoTest"), w!("Servo test"), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT,
            CW_USEDEFAULT, 1280 * dpi / 96, 900 * dpi / 96, None, None, Some(module.into()), None,
        )
        .unwrap();
        let child = |class, text: &str, style: u32, id: usize| {
            let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style);
            let text = wide(text);
            CreateWindowExW(
                WINDOW_EX_STYLE(0), class, PCWSTR(text.as_ptr()), style, 0, 0, 100, 100, Some(window), Some(HMENU(id as *mut _)),
                Some(module.into()), None,
            )
            .unwrap()
        };
        let mut buttons: Vec<HWND> = [("←", BACK), ("→", FORWARD), ("↻", RELOAD), ("New tab", NEW_TAB), ("Close", CLOSE_TAB)]
            .map(|(text, id)| child(w!("BUTTON"), text, 0, id))
            .into();
        buttons.extend(SITES.iter().enumerate().map(|(i, (name, _))| child(w!("BUTTON"), name, 0, SITE + i)));
        let woken = Arc::new(AtomicBool::new(false));
        let app = Rc::new(App {
            window,
            page: child(w!("AqualiteServoPage"), "", WS_CLIPSIBLINGS.0, 50),
            address: child(w!("EDIT"), "", WS_BORDER.0 | ES_AUTOHSCROLL as u32, 51),
            tab_bar: child(w!("SysTabControl32"), "", WS_CLIPSIBLINGS.0, 52),
            buttons,
            font: Cell::default(),
            servo: RefCell::default(),
            context: RefCell::default(),
            tabs: RefCell::default(),
            active: Cell::new(0),
            later: RefCell::default(),
            mouse_inside: Cell::new(false),
            spinning: Cell::new(false),
            woken: woken.clone(),
            log: RefCell::new(log.and_then(|path| std::fs::File::create(path).ok())),
            start: Instant::now(),
        });
        APP.with(|a| *a.borrow_mut() = Some(app.clone()));
        app.set_font();
        app.layout();
        let _ = ShowWindow(window, SW_SHOW);

        let handle = Win32WindowHandle::new(NonZeroIsize::new(app.page.0 as isize).unwrap());
        let context = WindowRenderingContext::new(
            DisplayHandle::windows(),
            WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)),
            app.page_size(),
        )
        .expect("no drawing surface");
        let _ = context.make_current();
        *app.context.borrow_mut() = Some(Rc::new(context));

        // cookies and storage stay in a folder beside the program, so that deleting the folder removes everything
        let data = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("data")));
        if let Some(data) = &data {
            let _ = std::fs::create_dir_all(data);
        }
        let mut preferences = Preferences::default();
        for name in EXPERIMENTAL {
            preferences.set_value(name, PrefValue::Bool(true));
        }
        let servo = ServoBuilder::default()
            .opts(Opts { config_dir: data, ..Default::default() })
            .preferences(preferences)
            .event_loop_waker(Box::new(Waker { window: window.0 as isize, woken }))
            .build();
        *app.servo.borrow_mut() = Some(servo);
        for url in start {
            app.open(url);
        }
        SetTimer(Some(window), 1, 2000, None);
        let _ = SetFocus(Some(app.page));

        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if matches!(m.message, WM_KEYDOWN | WM_SYSKEYDOWN) && app.shortcut(m.hwnd, VIRTUAL_KEY(m.wParam.0 as u16)) {
                continue;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        // tabs first, then the engine, which writes the cookies to disk
        app.tabs.borrow_mut().clear();
        app.context.borrow_mut().take();
        let servo = app.servo.borrow_mut().take();
        APP.with(|a| a.borrow_mut().take());
        drop(servo);
    }
}
