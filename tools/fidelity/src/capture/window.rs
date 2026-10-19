//! Finding a top-level window by title and class (EnumWindows; no process handle is opened, so
//! nothing touches the game process itself).

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowTextW, IsIconic, IsWindowVisible,
};
use windows_sys::core::BOOL;

/// A visible top-level window.
#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub hwnd: HWND,
    pub title: String,
    pub class: String,
    pub minimized: bool,
}

fn text(hwnd: HWND, f: unsafe extern "system" fn(HWND, *mut u16, i32) -> i32) -> String {
    let mut buf = [0u16; 512];
    // SAFETY: the buffer outlives the call and its length is passed.
    let n = unsafe { f(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

unsafe extern "system" fn collect(hwnd: HWND, out: LPARAM) -> BOOL {
    // SAFETY: `out` is the `&mut Vec<WindowInfo>` `list_windows` passed for this call only.
    let list = unsafe { &mut *(out as *mut Vec<WindowInfo>) };
    // SAFETY: plain queries on a handle EnumWindows just gave us.
    let (visible, minimized) = unsafe { (IsWindowVisible(hwnd) != 0, IsIconic(hwnd) != 0) };
    if visible {
        list.push(WindowInfo {
            hwnd,
            title: text(hwnd, GetWindowTextW),
            class: text(hwnd, GetClassNameW),
            minimized,
        });
    }
    1
}

/// Every visible top-level window.
pub fn list_windows() -> Vec<WindowInfo> {
    let mut out: Vec<WindowInfo> = Vec::new();
    // SAFETY: the callback only runs during this call, while `out` is alive.
    unsafe { EnumWindows(Some(collect), &mut out as *mut Vec<WindowInfo> as LPARAM) };
    out
}

/// The first window whose title equals `title` (or contains it, when no exact match exists) and,
/// if given, whose class equals `class`.
pub fn find_window(title: &str, class: Option<&str>) -> Result<WindowInfo, String> {
    let all = list_windows();
    let class_ok = |w: &WindowInfo| class.is_none_or(|c| w.class.eq_ignore_ascii_case(c));
    all.iter()
        .find(|w| class_ok(w) && w.title == title)
        .or_else(|| all.iter().find(|w| class_ok(w) && w.title.contains(title)))
        .cloned()
        .ok_or_else(|| {
            format!(
                "no visible window titled {title:?}{} ({} windows; `fidelity windows` lists them)",
                class
                    .map(|c| format!(" with class {c}"))
                    .unwrap_or_default(),
                all.len()
            )
        })
}
