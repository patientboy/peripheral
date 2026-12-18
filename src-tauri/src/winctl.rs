//! Claude's windows (Windows only): finding an instance's main window, naming it after the
//! profile, bringing it forward, and remembering where it was. Elsewhere these do nothing.

use crate::profiles::Placement;

/// An instance's main window: the first visible, unowned, titled top-level window of any of
/// its processes.
#[cfg(windows)]
pub fn main_window(pids: &[u32]) -> Option<isize> {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::core::BOOL;
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible, GW_OWNER};

    struct Search<'a> {
        pids: &'a [u32],
        found: Option<isize>,
    }
    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        let s = &mut *(lp.0 as *mut Search);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if s.pids.contains(&pid) && IsWindowVisible(hwnd).as_bool() && !owned && GetWindowTextLengthW(hwnd) > 0 {
            s.found = Some(hwnd.0 as isize);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut s = Search { pids, found: None };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut s as *mut Search as isize));
    }
    s.found
}

#[cfg(windows)]
fn hwnd(h: isize) -> windows::Win32::Foundation::HWND {
    windows::Win32::Foundation::HWND(h as *mut core::ffi::c_void)
}

/// Names the window, if it isn't named that already (Claude renames it as pages change).
#[cfg(windows)]
pub fn retitle(h: isize, title: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowTextW, SetWindowTextW};
    let mut buf = [0u16; 256];
    let n = unsafe { GetWindowTextW(hwnd(h), &mut buf) };
    let current = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    if current != title {
        unsafe {
            let _ = SetWindowTextW(hwnd(h), &HSTRING::from(title));
        }
    }
}

/// Restores the window if it's minimised and brings it forward. Windows can refuse to move a
/// window onto another virtual desktop; that is left as Windows decides.
#[cfg(windows)]
pub fn focus(h: isize) {
    use windows::Win32::UI::WindowsAndMessaging::{BringWindowToTop, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW};
    unsafe {
        let w = hwnd(h);
        let _ = ShowWindow(w, if IsIconic(w).as_bool() { SW_RESTORE } else { SW_SHOW });
        let _ = BringWindowToTop(w);
        let _ = SetForegroundWindow(w);
    }
}

#[cfg(windows)]
pub fn placement(h: isize) -> Option<Placement> {
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowPlacement, SW_SHOWMAXIMIZED, SW_SHOWMINIMIZED, WINDOWPLACEMENT};
    let mut wp = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(hwnd(h), &mut wp).ok()? };
    if wp.showCmd == SW_SHOWMINIMIZED.0 as u32 {
        return None;
    }
    let r = wp.rcNormalPosition;
    Some(Placement { left: r.left, top: r.top, right: r.right, bottom: r.bottom, maximized: wp.showCmd == SW_SHOWMAXIMIZED.0 as u32 })
}

/// Puts the window back where it was. A size that is too small or absurd is ignored, and
/// Windows itself keeps a window that is off every screen on one.
#[cfg(windows)]
pub fn set_placement(h: isize, p: &Placement) {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPlacement, SW_SHOWMAXIMIZED, SW_SHOWNORMAL, WINDOWPLACEMENT};
    let (w, ht) = (p.right - p.left, p.bottom - p.top);
    if !(200..=20000).contains(&w) || !(150..=20000).contains(&ht) {
        return;
    }
    let wp = WINDOWPLACEMENT {
        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
        showCmd: if p.maximized { SW_SHOWMAXIMIZED.0 as u32 } else { SW_SHOWNORMAL.0 as u32 },
        rcNormalPosition: RECT { left: p.left, top: p.top, right: p.right, bottom: p.bottom },
        ..Default::default()
    };
    unsafe {
        let _ = SetWindowPlacement(hwnd(h), &wp);
    }
}

#[cfg(not(windows))]
pub fn main_window(_pids: &[u32]) -> Option<isize> {
    None
}
#[cfg(not(windows))]
pub fn retitle(_h: isize, _title: &str) {}
#[cfg(not(windows))]
pub fn focus(_h: isize) {}
#[cfg(not(windows))]
pub fn placement(_h: isize) -> Option<Placement> {
    None
}
#[cfg(not(windows))]
pub fn set_placement(_h: isize, _p: &Placement) {}
