//! Window capture of another process's window without touching that process (no injection, no
//! handles to it, no memory reads): GDI on the window's client area. Windows only.

mod grab;
mod window;

pub use grab::{Method, all_black, grab_client, use_physical_pixels};
pub use window::{WindowInfo, find_window, list_windows};

/// Finds the window and grabs its client area.
pub fn capture_window(
    title: &str,
    class: Option<&str>,
    method: Method,
) -> Result<image::RgbImage, String> {
    let w = find_window(title, class)?;
    if w.minimized {
        return Err(format!("window {:?} is minimized", w.title));
    }
    let img = grab_client(&w, method)?;
    if all_black(&img) {
        return Err(format!(
            "{method:?} returned an all-black frame for {:?}; try --method screen with the window on top",
            w.title
        ));
    }
    Ok(img)
}
