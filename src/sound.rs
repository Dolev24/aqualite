//! How loud the browser is right now, as Windows measures it. Windows only knows the browser as a
//! whole: all pages play through one audio process.
use windows::{
    Win32::{
        Foundation::CloseHandle,
        Media::Audio::{Endpoints::IAudioMeterInformation, *},
        System::{Com::*, Diagnostics::ToolHelp::*},
    },
    core::{HSTRING, Interface, Ref, Result, implement, w},
};
use std::sync::{LazyLock, mpsc::{Sender, channel}};

/// Ticks between looking for sessions again. That also finds a new output device.
const RESCAN: u32 = 30;

#[derive(Default)]
pub struct Meter {
    sessions: Vec<IAudioMeterInformation>,
    wait: u32,
}

impl Meter {
    /// How loud it is now, 0 to 1. `browser` is the id of the engine's main process.
    pub fn peak(&mut self, browser: u32) -> f32 {
        if self.wait == 0 {
            self.sessions = sessions(browser).unwrap_or_default();
            self.wait = if self.sessions.is_empty() { RESCAN / 6 } else { RESCAN };
        }
        self.wait -= 1;
        let mut top = 0f32;
        for s in &self.sessions {
            match unsafe { s.GetPeakValue() } {
                Ok(v) => top = top.max(v),
                Err(_) => self.wait = 0, // its device or process is gone
            }
        }
        top
    }
}

/// What the meter shows for a peak: rises at once, falls slowly enough to follow.
pub fn shown(peak: f32, before: f32) -> f32 {
    peak.clamp(0., 1.).sqrt().max(before - 0.1)
}

/// Volume mixers call the sound "Microsoft Edge WebView2" or "msedgewebview2" unless it is told a name. Pages can have a
/// session without playing anything, so every new one is named as soon as Windows has it.
/// On a thread of its own, because looking for the sessions can take longer than a picture on the screen.
pub fn name_sessions(browser: u32) {
    static NAMER: LazyLock<Sender<u32>> = LazyLock::new(|| {
        let (to, from) = channel();
        std::thread::spawn(move || unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                return;
            }
            let mut watched: Vec<(IAudioSessionManager2, IAudioSessionNotification)> = vec![];
            for browser in from {
                for (m, namer) in watched.drain(..) {
                    let _ = m.UnregisterSessionNotification(&namer);
                }
                for m in managers().unwrap_or_default() {
                    let namer: IAudioSessionNotification = Namer(browser).into();
                    if m.RegisterSessionNotification(&namer).is_ok() {
                        // Windows only reports new sessions to a manager that was asked for the ones there are
                        sessions_of(&m, &family(browser).unwrap_or_default()).iter().for_each(name);
                        watched.push((m, namer));
                    }
                }
            }
        });
        to
    });
    let _ = NAMER.send(browser);
}

fn name(s: &IAudioSessionControl) {
    let icon = HSTRING::from(format!("{},-1", std::env::current_exe().unwrap_or_default().display()));
    unsafe {
        let _ = s.SetDisplayName(w!("Aqualite"), std::ptr::null());
        let _ = s.SetIconPath(&icon, std::ptr::null());
    }
}

/// Holds the id of the engine's main process.
#[implement(IAudioSessionNotification)]
struct Namer(u32);

impl IAudioSessionNotification_Impl for Namer_Impl {
    fn OnSessionCreated(&self, new: Ref<IAudioSessionControl>) -> Result<()> {
        let s = new.ok()?;
        if family(self.0)?.contains(&unsafe { s.cast::<IAudioSessionControl2>()?.GetProcessId()? }) {
            name(s);
        }
        Ok(())
    }
}

/// One for every output device.
fn managers() -> Result<Vec<IAudioSessionManager2>> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        // one broken device must not hide the others
        Ok((0..devices.GetCount()?).filter_map(|i| devices.Item(i).ok()?.Activate(CLSCTX_ALL, None).ok()).collect())
    }
}

/// Every audio session of this browser, on every output device. Matched by process, because other
/// programs run the same engine under the same name.
pub fn sessions<T: Interface>(browser: u32) -> Result<Vec<T>> {
    let ours = family(browser)?;
    Ok(managers()?.iter().flat_map(|m| sessions_of(m, &ours)).collect())
}

fn sessions_of<T: Interface>(m: &IAudioSessionManager2, ours: &[u32]) -> Vec<T> {
    let mut out = vec![];
    unsafe {
        let Ok(list) = m.GetSessionEnumerator() else { return out };
        for n in 0..list.GetCount().unwrap_or(0) {
            let Ok(s) = list.GetSession(n).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            if s.GetProcessId().is_ok_and(|p| ours.contains(&p)) {
                out.extend(s.cast::<T>());
            }
        }
    }
    out
}

/// The engine's main process and its children; the sound comes from one of those.
fn family(browser: u32) -> Result<Vec<u32>> {
    let mut out = vec![browser];
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut p).is_ok();
        while more {
            if p.th32ParentProcessID == browser {
                out.push(p.th32ProcessID);
            }
            more = Process32NextW(all, &mut p).is_ok();
        }
        let _ = CloseHandle(all);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meter_moves() {
        assert_eq!(shown(0.25, 0.), 0.5); // up at once
        assert!((shown(0., 0.5) - 0.4).abs() < 1e-6); // down in steps
        assert_eq!(shown(0., 0.05), 0.);
        assert_eq!(shown(7., 0.), 1.);
    }
}
