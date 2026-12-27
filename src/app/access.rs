//! For screen readers: the tabs, buttons and bookmarks that we draw ourselves, as things with a name, a place and
//! something to press. The boxes, the list and the page are windows of their own, and Windows knows those already.
//! Nothing of this is made, or even loaded, before somebody asks for it.
#![allow(non_upper_case_globals, non_snake_case)]
use super::*;
use crate::frames;
use windows::Win32::{
    System::{Com::SAFEARRAY, Ole::{SafeArrayCreateVector, SafeArrayPutElement}, Variant::{VARIANT, VT_I4}},
    UI::Accessibility::*,
};

thread_local! {
    /// The windows that somebody asked about.
    static ASKED: RefCell<Vec<HWND>> = const { RefCell::new(vec![]) };
}

/// The whole window.
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot, Agile = false)]
struct Whole(HWND);

/// One part of it, as `App::lasting` names it.
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IInvokeProvider, ISelectionItemProvider, Agile = false)]
struct Piece(HWND, Part);

/// "Nothing", which isn't a failure.
fn none<T>() -> Result<T> {
    Err(Error::empty())
}

fn gone() -> Error {
    HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32).into()
}

/// Always asked on the thread of the windows, where the `App` is.
fn options() -> ProviderOptions {
    ProviderOptions(ProviderOptions_ServerSideProvider.0 | ProviderOptions_UseComThreading.0)
}

/// WM_GETOBJECT, when it is about this.
pub fn answer(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let new = ASKED.with_borrow_mut(|l| if l.contains(&hwnd) { false } else { l.push(hwnd); true });
    if let Some((edit, find)) = frames::read_at(hwnd, |a| (a.edit, a.find)).filter(|_| new) {
        // a box has the name of the label before it, also of one that nobody sees
        for (h, name) in [(edit, w!("Address and search")), (find, w!("Search this list"))] {
            unsafe {
                if let Ok(label) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), name, WS_CHILD, 0, 0, 0, 0, Some(hwnd), None, None, None) {
                    let _ = SetWindowPos(label, Some(h), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    let _ = SetWindowPos(h, Some(label), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
    }
    let whole: IRawElementProviderSimple = Whole(hwnd).into();
    unsafe { UiaReturnRawElementProvider(hwnd, wp, lp, &whole) }
}

/// The window goes: Windows can let go of what it was given.
pub fn over(hwnd: HWND) {
    if ASKED.with_borrow_mut(|l| l.extract_if(.., |h| *h == hwnd).count()) > 0 {
        unsafe { UiaReturnRawElementProvider(hwnd, WPARAM(0), LPARAM(0), None) };
    }
}

/// Say that the keyboard went to another part. No `App` may be busy: this asks for its name straight away.
pub(super) fn moved(hwnd: HWND) {
    if let Some(Some(part)) = frames::read_at(hwnd, |a| a.focus) {
        let piece: IRawElementProviderSimple = Piece(hwnd, part).into();
        let _ = unsafe { UiaRaiseAutomationEvent(&piece, UIA_AutomationFocusChangedEventId) };
    }
}

impl App {
    /// The same part with the number of a tab in place of where it is now, which changes.
    pub(super) fn lasting(&self, part: Part) -> Part {
        let id = |i: usize| self.tabs.get(i).map_or(0, |t| t.id as usize);
        match part {
            Part::Tab(i) => Part::Tab(id(i)),
            Part::CloseTab(i) => Part::CloseTab(id(i)),
            Part::Mute(i) => Part::Mute(id(i)),
            p => p,
        }
    }

    /// Where the part with the keyboard is now.
    pub(super) fn focused(&self) -> Option<Part> {
        let at = |id: usize| self.place(id as u32);
        Some(match self.focus? {
            Part::Tab(id) => Part::Tab(at(id)?),
            Part::CloseTab(id) => Part::CloseTab(at(id)?),
            Part::Mute(id) => Part::Mute(at(id)?),
            p => p,
        })
    }

    /// What can be told about, and where: its lasting name first. The address is a box, and the buttons of the frame
    /// have their own names in Windows.
    fn told(&self) -> Vec<(Part, Part, RECT)> {
        self.parts().into_iter().filter(|x| !matches!(x.0, Part::Address | Part::Divider | Part::Divider2 | Part::DockEdge)).map(|(p, r)| (self.lasting(p), p, r)).collect()
    }

    fn told_name(&self, part: Part) -> String {
        match part {
            Part::Min => "Minimise".into(),
            Part::Max => "Maximise".into(),
            Part::Close => "Close window".into(),
            Part::Mute(i) => self.mute_text(i).into(),
            Part::CloseTab(i) => format!("Close {}", self.tabs[i].label()),
            Part::Section(i) => SECTIONS[i].into(),
            p => self.tip_for(p).replace("\r\n", ", "),
        }
    }

    /// Tell a screen reader, if there is one, that the keyboard is on another part.
    pub(super) fn tell_focus(&self) {
        if ASKED.with_borrow(|l| l.contains(&self.hwnd)) {
            self.between(Between::PartFocus);
        }
    }

    /// A screen reader presses this part, or only puts the keyboard on it.
    pub(super) fn reach(&mut self, lasting: Part, press: bool) {
        let Some((_, part, _)) = self.told().into_iter().find(|x| x.0 == lasting) else { return };
        let frame = match part {
            Part::Min => SC_MINIMIZE,
            Part::Max if unsafe { IsZoomed(self.hwnd) }.as_bool() => SC_RESTORE,
            Part::Max => SC_MAXIMIZE,
            Part::Close => SC_CLOSE,
            _ if press => return self.press(part),
            _ => {
                self.focus = Some(lasting);
                let _ = unsafe { SetFocus(Some(self.hwnd)) };
                self.tell_focus();
                return self.repaint();
            }
        };
        if press {
            let _ = unsafe { PostMessageW(Some(self.hwnd), WM_SYSCOMMAND, WPARAM(frame as usize), LPARAM(0)) };
        }
    }
}

impl Whole {
    fn child(&self, pick: impl FnOnce(&App, Vec<(Part, Part, RECT)>) -> Option<Part>) -> Result<IRawElementProviderFragment> {
        match frames::read_at(self.0, |a| pick(a, a.told())).ok_or_else(gone)? {
            Some(p) => Ok(Piece(self.0, p).into()),
            None => none(),
        }
    }
}

impl IRawElementProviderSimple_Impl for Whole_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(options())
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        none()
    }
    fn GetPropertyValue(&self, _: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(VARIANT::default()) // Windows knows the name and the rest of a window
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(self.0) }
    }
}

impl IRawElementProviderFragment_Impl for Whole_Impl {
    fn Navigate(&self, to: NavigateDirection) -> Result<IRawElementProviderFragment> {
        self.child(|_, all| match to {
            NavigateDirection_FirstChild => all.first().map(|x| x.0),
            NavigateDirection_LastChild => all.last().map(|x| x.0),
            _ => None,
        })
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(UiaRect::default())
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Whole(self.0).into())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Whole_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let mut p = POINT { x: x as i32, y: y as i32 };
        let _ = unsafe { ScreenToClient(self.0, &mut p) };
        self.child(|a, all| a.part_at(p).map(|p| a.lasting(p)).filter(|p| all.iter().any(|x| x.0 == *p)))
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        self.child(|a, all| a.focus.filter(|p| all.iter().any(|x| x.0 == *p)))
    }
}

impl Piece {
    /// Ask about this part, if it is still there.
    fn ask<R>(&self, f: impl FnOnce(&App, Part, RECT) -> R) -> Result<R> {
        frames::read_at(self.0, |a| a.told().into_iter().find(|x| x.0 == self.1).map(|(_, p, r)| f(a, p, r))).flatten().ok_or_else(gone)
    }

    fn reach(&self, press: bool) -> Result<()> {
        self.ask(|_, _, _| ())?;
        frames::push_to(self.0, Ev::Reach(self.1, press));
        Ok(())
    }
}

impl IRawElementProviderSimple_Impl for Piece_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(options())
    }
    fn GetPatternProvider(&self, which: UIA_PATTERN_ID) -> Result<IUnknown> {
        match which {
            UIA_InvokePatternId => Ok(self.to_interface::<IInvokeProvider>().into()),
            UIA_SelectionItemPatternId if matches!(self.1, Part::Tab(_) | Part::Section(_)) => Ok(self.to_interface::<ISelectionItemProvider>().into()),
            _ => none(),
        }
    }
    fn GetPropertyValue(&self, which: UIA_PROPERTY_ID) -> Result<VARIANT> {
        self.ask(|a, part, _| match which {
            UIA_NamePropertyId => VARIANT::from(BSTR::from(a.told_name(part))),
            UIA_ControlTypePropertyId => VARIANT::from(if matches!(part, Part::Tab(_) | Part::Section(_)) { UIA_TabItemControlTypeId.0 } else { UIA_ButtonControlTypeId.0 }),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(!matches!(part, Part::Min | Part::Max | Part::Close)),
            UIA_HasKeyboardFocusPropertyId => VARIANT::from(a.focus == Some(self.1) && unsafe { GetFocus() } == a.hwnd),
            UIA_IsEnabledPropertyId => VARIANT::from(match part {
                Part::Back => a.front().is_some_and(Tab::can_go_back),
                Part::Forward => a.front().is_some_and(|t| t.kind == Kind::Web && t.can_forward),
                _ => true,
            }),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        none()
    }
}

impl IRawElementProviderFragment_Impl for Piece_Impl {
    fn Navigate(&self, to: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let next = match to {
            NavigateDirection_Parent => return Ok(Whole(self.0).into()),
            NavigateDirection_NextSibling => 1,
            NavigateDirection_PreviousSibling => -1,
            _ => return none(),
        };
        let all = frames::read_at(self.0, App::told).ok_or_else(gone)?;
        let at = all.iter().position(|x| x.0 == self.1).ok_or_else(gone)?;
        match at.checked_add_signed(next).and_then(|i| all.get(i)) {
            Some(x) => Ok(Piece(self.0, x.0).into()),
            None => none(),
        }
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        self.1.hash(&mut h);
        let n = h.finish();
        let ids = [UiaAppendRuntimeId as i32, n as i32, (n >> 32) as i32];
        unsafe {
            let out = SafeArrayCreateVector(VT_I4, 0, ids.len() as u32);
            for (i, id) in ids.iter().enumerate() {
                SafeArrayPutElement(out, &(i as i32), id as *const _ as _)?;
            }
            Ok(out)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let r = self.ask(|_, _, r| r)?;
        let mut p = POINT { x: r.left, y: r.top };
        let _ = unsafe { ClientToScreen(self.0, &mut p) };
        Ok(UiaRect { left: p.x as f64, top: p.y as f64, width: (r.right - r.left) as f64, height: (r.bottom - r.top) as f64 })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        self.reach(false)
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Whole(self.0).into())
    }
}

impl IInvokeProvider_Impl for Piece_Impl {
    fn Invoke(&self) -> Result<()> {
        self.reach(true)
    }
}

impl ISelectionItemProvider_Impl for Piece_Impl {
    fn Select(&self) -> Result<()> {
        self.reach(true)
    }
    fn AddToSelection(&self) -> Result<()> {
        self.reach(true)
    }
    fn RemoveFromSelection(&self) -> Result<()> {
        Err(HRESULT(UIA_E_INVALIDOPERATION as i32).into()) // one tab is always in front
    }
    fn IsSelected(&self) -> Result<BOOL> {
        self.ask(|a, p, _| (p == Part::Tab(a.active) || a.open_section().map(Part::Section) == Some(p)).into())
    }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        Ok(Whole(self.0).into())
    }
}
