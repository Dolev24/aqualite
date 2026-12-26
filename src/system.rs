//! Small things Windows does for us: clipboard, known folders, power, memory of a process, default browser, taskbar.
use std::{os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        Storage::EnhancedStorage::PKEY_Title,
        System::{Recovery::{RESTART_NO_CRASH, RESTART_NO_HANG, RegisterApplicationRestart}, Com::{StructuredStorage::PROPVARIANT, *}, DataExchange::*, Memory::*, Power::*, ProcessStatus::*, Registry::*, Threading::*},
        UI::{Shell::{Common::*, PropertiesSystem::IPropertyStore, *}, WindowsAndMessaging::*},
    },
    core::*,
};

const TEXT: u32 = 13; // CF_UNICODETEXT
const BITMAP: u32 = 2; // CF_BITMAP

/// A program that comes with Windows, without a black window. Not one of the same name from somewhere else.
pub fn tool(name: &str) -> Command {
    let mut c = Command::new(Path::new(&std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join(name));
    c.creation_flags(0x0800_0000);
    c
}

/// -q has to be the first word: a file with settings for curl on this PC changes nothing here.
pub fn curl() -> Command {
    let mut c = tool("curl.exe");
    c.arg("-q");
    c
}

pub fn copy(hwnd: HWND, text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) else { return false };
        std::ptr::copy_nonoverlapping(wide.as_ptr(), GlobalLock(mem) as *mut u16, wide.len());
        let _ = GlobalUnlock(mem);
        give(hwnd, TEXT, HANDLE(mem.0))
    }
}

pub fn copy_picture(hwnd: HWND, bmp: HBITMAP) -> bool {
    give(hwnd, BITMAP, HANDLE(bmp.0))
}

/// Windows owns the handle afterwards.
fn give(hwnd: HWND, kind: u32, what: HANDLE) -> bool {
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return false;
        }
        let done = EmptyClipboard().is_ok() && SetClipboardData(kind, Some(what)).is_ok();
        let _ = CloseClipboard();
        done
    }
}

pub fn pasted(hwnd: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(hwnd)).ok()?;
        let text = GetClipboardData(TEXT).ok().and_then(|h| {
            let p = GlobalLock(HGLOBAL(h.0)) as *const u16;
            let text = (!p.is_null()).then(|| PCWSTR(p).to_string().ok()).flatten();
            let _ = GlobalUnlock(HGLOBAL(h.0));
            text
        });
        let _ = CloseClipboard();
        text
    }
}

pub fn clear_clipboard(hwnd: HWND) {
    unsafe {
        if OpenClipboard(Some(hwnd)).is_ok() {
            let _ = EmptyClipboard();
            let _ = CloseClipboard();
        }
    }
}

pub fn folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_CREATE, None).ok()?;
        let path = p.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(p.0 as _));
        path
    }
}

/// Come back after Windows restarted for an update.
pub fn restart_with_windows() {
    let _ = unsafe { RegisterApplicationRestart(None, RESTART_NO_CRASH | RESTART_NO_HANG) };
}

/// Hand something to Windows: a folder, a finished download, or an address of Windows itself.
pub fn open(what: &str) -> bool {
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL) }.0 as isize > 32
}

/// Windows' own window about a certificate (DER). Returns when it is closed.
pub fn show_certificate(over: HWND, der: &[u8]) -> bool {
    use windows::Win32::Security::Cryptography::{CERT_STORE_CERTIFICATE_CONTEXT, CertCreateCertificateContext, CertFreeCertificateContext, X509_ASN_ENCODING, UI::CryptUIDlgViewContext};
    unsafe {
        let c = CertCreateCertificateContext(X509_ASN_ENCODING, der);
        if c.is_null() {
            return false;
        }
        let ok = CryptUIDlgViewContext(CERT_STORE_CERTIFICATE_CONTEXT, c as _, Some(over), w!("Certificate"), 0, std::ptr::null()).as_bool();
        let _ = CertFreeCertificateContext(Some(c));
        ok
    }
}

/// Whether Windows can check who is at the PC, with a PIN, a finger or a face.
pub fn can_ask_who() -> bool {
    use windows::Security::Credentials::UI::{UserConsentVerifier, UserConsentVerifierAvailability};
    UserConsentVerifier::CheckAvailabilityAsync().and_then(|a| a.join()).is_ok_and(|a| a == UserConsentVerifierAvailability::Available)
}

/// Have Windows check it. Not on the thread of the windows: this waits for the user.
pub fn ask_who(over: HWND) -> bool {
    use windows::{Security::Credentials::UI::{UserConsentVerificationResult, UserConsentVerifier}, Win32::System::WinRT::IUserConsentVerifierInterop};
    let ask = || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let asking: windows_future::IAsyncOperation<UserConsentVerificationResult> = factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?.RequestVerificationForWindowAsync(over, &HSTRING::from("Open the private windows of Aqualite"))?;
        asking.join()
    };
    ask().is_ok_and(|r| r == UserConsentVerificationResult::Verified)
}

/// Whether the taskbar and Alt+Tab show only the icon of a window in place of what is in it.
pub fn no_preview(hwnd: HWND, on: bool) {
    use windows::Win32::Graphics::Dwm::{DWMWA_FORCE_ICONIC_REPRESENTATION, DwmSetWindowAttribute};
    let on = BOOL::from(on);
    let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_FORCE_ICONIC_REPRESENTATION, &on as *const _ as _, size_of::<BOOL>() as u32) };
}

/// Whether Windows is set to dark. AQUALITE_THEME is only for testing.
pub fn dark() -> bool {
    if let Ok(t) = std::env::var("AQUALITE_THEME") {
        return t != "light";
    }
    let (mut light, mut len) = (1u32, 4u32);
    let _ = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut light as *mut _ as _), Some(&mut len)) };
    light == 0
}

/// The colour the user chose in Windows, as 0xRRGGBB.
pub fn accent() -> u32 {
    let (mut c, mut len) = (0u32, 4u32);
    let _ = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor"), RRF_RT_REG_DWORD, None, Some(&mut c as *mut _ as _), Some(&mut len)) };
    if c == 0 { 0x0078d4 } else { (c & 0xff) << 16 | c & 0xff00 | c >> 16 & 0xff }
}

/// The words in a picture (PNG), one line for each. None if Windows has no language for it.
pub fn read_words(png: &[u8]) -> Option<String> {
    use windows::{Graphics::Imaging::BitmapDecoder, Media::Ocr::OcrEngine, Storage::Streams::{DataWriter, InMemoryRandomAccessStream}};
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let read = || -> Result<String> {
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
        let data = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&data.GetOutputStreamAt(0)?)?;
        writer.WriteBytes(png)?;
        writer.StoreAsync()?.join()?;
        let picture = BitmapDecoder::CreateAsync(&data)?.join()?.GetSoftwareBitmapAsync()?.join()?;
        let lines = engine.RecognizeAsync(&picture)?.join()?.Lines()?;
        Ok(lines.into_iter().filter_map(|l| l.Text().ok()).map(|t| t.to_string_lossy()).collect::<Vec<_>>().join("\r\n"))
    };
    read().ok()
}

pub fn set_wallpaper(file: &Path) -> bool {
    let wide = HSTRING::from(file);
    unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(wide.as_ptr() as _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) }.is_ok()
}

/// Windows' own list of programs and people to send a page to.
pub fn share(hwnd: HWND, title: &str, url: &str) -> Result<()> {
    use windows::{ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager}, Foundation::{TypedEventHandler, Uri}, Win32::UI::Shell::IDataTransferManagerInterop};
    thread_local! {
        /// What answered last time, or it would answer again.
        static LAST: std::cell::Cell<Option<(DataTransferManager, i64)>> = const { std::cell::Cell::new(None) };
    }
    let (title, url) = (HSTRING::from(title), HSTRING::from(url));
    if let Some((old, token)) = LAST.take() {
        let _ = old.RemoveDataRequested(token);
    }
    unsafe {
        let shell = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
        let m: DataTransferManager = shell.GetForWindow(hwnd)?;
        let token = m.DataRequested(&TypedEventHandler::new(move |_, args: windows::core::Ref<DataRequestedEventArgs>| {
            let data = args.ok()?.Request()?.Data()?;
            data.Properties()?.SetTitle(&title)?;
            data.SetWebLink(&Uri::CreateUri(&url)?)
        }))?;
        LAST.set(Some((m, token)));
        shell.ShowShareUIForWindow(hwnd)
    }
}

/// The window lets what is behind it shine through, more with a lower `alpha`.
pub fn see_through(hwnd: HWND, alpha: u8) {
    unsafe {
        let (style, on) = (GetWindowLongPtrW(hwnd, GWL_EXSTYLE), alpha < 255);
        let layered = WS_EX_LAYERED.0 as isize;
        if on != (style & layered != 0) {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style ^ layered);
        }
        if on {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
        }
    }
}

/// Open a picture in the program that changes pictures.
pub fn edit_file(p: &Path) -> bool {
    unsafe { ShellExecuteW(None, w!("edit"), &HSTRING::from(p), None, None, SW_SHOWNORMAL) }.0 as isize > 32
}

/// Let the user drag a file, or an address, to another program. Returns when it is dropped.
pub fn drag(from: HWND, what: &str) {
    unsafe {
        let item: windows::core::Result<IShellItem> = SHCreateItemFromParsingName(&HSTRING::from(what), None);
        if let Ok(data) = item.and_then(|i| i.BindToHandler::<_, windows::Win32::System::Com::IDataObject>(None, &BHID_DataObject)) {
            let _ = SHDoDragDrop(Some(from), &data, None, windows::Win32::System::Ole::DROPEFFECT_COPY | windows::Win32::System::Ole::DROPEFFECT_LINK);
        }
    }
}

/// Open the folder with this file selected.
pub fn show_file(path: &Path) -> bool {
    unsafe {
        let list = ILCreateFromPathW(&HSTRING::from(path));
        if list.is_null() {
            return false;
        }
        let shown = SHOpenFolderAndSelectItems(list, None, 0).is_ok();
        ILFree(Some(list));
        shown
    }
}

pub fn to_bin(path: &Path) -> bool {
    let from: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().chain([0, 0]).collect();
    let mut op = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()), fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16, ..Default::default() };
    unsafe { SHFileOperationW(&mut op) == 0 && !op.fAnyOperationsAborted.as_bool() }
}

/// Windows' own switch for moving things, under Accessibility.
pub fn animates() -> bool {
    #[cfg(debug_assertions)]
    if std::env::var_os("AQUALITE_STILL").is_some() {
        return false;
    }
    let mut on = BOOL(1);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), Default::default()) };
    on.as_bool()
}

/// Running on a battery.
pub fn unplugged() -> bool {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.is_ok() && s.ACLineStatus == 0
}

/// A game has the whole screen.
pub fn playing_game() -> bool {
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
}

/// Megabytes that only this process uses.
pub fn memory(pid: u32) -> u64 {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return 0 };
        let mut c = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
        let known = K32GetProcessMemoryInfo(p, &mut c as *mut _ as _, c.cb).as_bool();
        let _ = CloseHandle(p);
        if known { c.PrivateWorkingSetSize as u64 / 1_048_576 } else { 0 }
    }
}

/// Hand idle physical pages of a process back to Windows without altering its virtual memory.
pub fn trim_process(pid: u32) {
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let _ = SetProcessWorkingSetSize(p, usize::MAX, usize::MAX);
            let _ = CloseHandle(p);
        }
    }
}

/// Hand idle physical pages of Aqualite itself back to Windows.
pub fn trim_self() {
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

/// Whether this process has ended, after waiting that many milliseconds at most.
pub fn wait_for_end(pid: u32, most: u32) -> bool {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return true };
        let ended = WaitForSingleObject(p, most) == WAIT_OBJECT_0;
        let _ = CloseHandle(p);
        ended
    }
}

/// Put Aqualite in Windows' list of browsers, for this user only. `root` is "Software", or something else in a test.
/// Windows lets only the user choose the default, on its own settings page.
pub fn register_browser(root: &str) -> Result<()> {
    let exe = std::env::current_exe().map_err(|_| Error::from(E_FAIL))?;
    let (exe, class) = (exe.display().to_string(), "AqualiteHTML");
    let set = |key: String, name: &str, value: &str| -> Result<()> {
        let wide: Vec<u16> = value.encode_utf16().chain([0]).collect();
        let name = HSTRING::from(name);
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(format!("{root}\\{key}")), &name, REG_SZ.0, Some(wide.as_ptr() as _), wide.len() as u32 * 2) }.ok()
    };
    let start = format!("\"{exe}\" \"%1\"");
    set(format!("Classes\\{class}"), "", "Aqualite page")?;
    set(format!("Classes\\{class}\\DefaultIcon"), "", &format!("{exe},0"))?;
    set(format!("Classes\\{class}\\shell\\open\\command"), "", &start)?;
    let me = "Clients\\StartMenuInternet\\Aqualite";
    set(me.into(), "", "Aqualite")?;
    set(format!("{me}\\DefaultIcon"), "", &format!("{exe},0"))?;
    set(format!("{me}\\shell\\open\\command"), "", &format!("\"{exe}\""))?;
    set(format!("{me}\\Capabilities"), "ApplicationName", "Aqualite")?;
    set(format!("{me}\\Capabilities"), "ApplicationDescription", "A small, low-memory browser")?;
    for scheme in ["http", "https"] {
        set(format!("{me}\\Capabilities\\URLAssociations"), scheme, class)?;
    }
    for ending in [".htm", ".html", ".pdf"] {
        set(format!("{me}\\Capabilities\\FileAssociations"), ending, class)?;
    }
    set("RegisteredApplications".into(), "Aqualite", &format!("{root}\\{me}\\Capabilities"))
}

/// What a right-click on the taskbar button offers.
pub fn jump_list() -> Result<()> {
    unsafe {
        let list: ICustomDestinationList = CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
        let mut slots = 0;
        let _gone: IObjectArray = list.BeginList(&mut slots)?;
        let tasks: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
        for (name, args) in [("New tab", "--new-tab"), ("New window", "--window"), ("New private window", "--private")] {
            tasks.AddObject(&link(name, args)?)?;
        }
        list.AddUserTasks(&tasks)?;
        list.CommitList()
    }
}

fn link(name: &str, args: &str) -> Result<IShellLinkW> {
    let exe = HSTRING::from(std::env::current_exe().unwrap_or_default().as_path());
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&exe)?;
        link.SetArguments(&HSTRING::from(args))?;
        link.SetIconLocation(&exe, 0)?;
        let store: IPropertyStore = link.cast()?;
        store.SetValue(&PKEY_Title, &PROPVARIANT::from(name))?;
        store.Commit()?;
        Ok(link)
    }
}

/// A title as the name of a file.
pub fn file_name(name: &str) -> String {
    let plain: String = name.chars().filter(|c| !"\\/:*?\"<>|".contains(*c) && !c.is_control()).take(60).collect();
    let plain = plain.trim().trim_end_matches('.');
    if plain.is_empty() { "Page".into() } else { plain.into() }
}

/// A site as a program of its own: a shortcut on the desktop that opens it in a small window.
pub fn site_shortcut(name: &str, url: &str) -> Result<()> {
    let file = folder(&FOLDERID_Desktop).ok_or(E_FAIL)?.join(format!("{}.lnk", file_name(name)));
    // a quote in the address would end the argument
    let link = link(name, &format!("--app \"{}\"", url.replace('"', "%22")))?;
    unsafe { link.cast::<IPersistFile>()?.Save(&HSTRING::from(file.as_path()), true) }
}

const RUN: &str = "Microsoft\\Windows\\CurrentVersion\\Run";

/// `root` is "Software", or something else in a test.
pub fn starts_with_windows(root: &str) -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(format!("{root}\\{RUN}")), w!("Aqualite"), RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

pub fn start_with_windows(root: &str, on: bool, profile: &str) -> Result<()> {
    let key = HSTRING::from(format!("{root}\\{RUN}"));
    if !on {
        return unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, w!("Aqualite")) }.ok();
    }
    let exe = std::env::current_exe().map_err(|_| Error::from(E_FAIL))?;
    let own = if profile.is_empty() { String::new() } else { format!(" --profile \"{profile}\"") };
    let wide: Vec<u16> = format!("\"{}\"{own}", exe.display()).encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, w!("Aqualite"), REG_SZ.0, Some(wide.as_ptr() as _), wide.len() as u32 * 2) }.ok()
}

/// A shortcut on the desktop that starts this profile.
pub fn profile_shortcut(name: &str) -> Result<()> {
    let file = folder(&FOLDERID_Desktop).ok_or(E_FAIL)?.join(format!("Aqualite {name}.lnk"));
    unsafe { link(name, &format!("--profile \"{name}\""))?.cast::<IPersistFile>()?.Save(&HSTRING::from(file.as_path()), true) }
}

/// The bar over the taskbar button: none, one without an end, or this many thousandths.
pub fn taskbar(hwnd: HWND, how: Option<Option<u16>>) {
    unsafe {
        let Ok(bar) = CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER) else { return };
        let _ = match how {
            None => bar.SetProgressState(hwnd, TBPF_NOPROGRESS),
            Some(None) => bar.SetProgressState(hwnd, TBPF_INDETERMINATE),
            Some(Some(n)) => bar.SetProgressValue(hwnd, n as u64, 1000),
        };
    }
}

/// How large Windows is asked to make text, in percent.
pub fn text_scale() -> i32 {
    let (mut v, mut len) = (100u32, 4);
    let _ = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Accessibility"), w!("TextScaleFactor"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut len)) };
    v.clamp(100, 225) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_of_windows() {
        let c = curl();
        assert!(c.get_args().next().is_some_and(|a| a == "-q") && Path::new(c.get_program()).is_file() && Path::new(tool("tar.exe").get_program()).is_file());
        // nothing before a program's own words
        assert_eq!(tool("tar.exe").get_args().count(), 0);
    }

    #[test]
    fn registering_stays_in_its_place() {
        let root = format!("Software\\AqualiteTest{}", std::process::id());
        register_browser(&root).unwrap();
        let mut buf = [0u16; 400];
        let mut len = 800;
        let read = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(format!("{root}\\Classes\\AqualiteHTML\\shell\\open\\command")), None, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut len)) };
        assert!(read.is_ok() && String::from_utf16_lossy(&buf).contains("\" \"%1\""));
        for on in [true, false] {
            start_with_windows(&root, on, "").unwrap();
            assert_eq!(starts_with_windows(&root), on);
        }
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(root)) }.ok().unwrap();
    }

    #[test]
    fn own_memory() {
        assert!((1..5000).contains(&memory(std::process::id())));
        assert_eq!(memory(0), 0);
        trim_self();
        trim_process(0);
    }
}
