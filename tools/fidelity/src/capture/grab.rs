//! Copying a window's client area into an image through GDI: `PrintWindow` with
//! `PW_RENDERFULLCONTENT` (works for occluded DirectX windows on Windows 8.1+) or a `BitBlt` of
//! the screen under the client rect (the window must be on top and unobstructed).

use super::window::WindowInfo;
use image::{Rgb, RgbImage};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, ClientToScreen, CreateCompatibleDC,
    CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, HDC, ReleaseDC,
    SRCCOPY, SelectObject,
};
use windows_sys::Win32::Storage::Xps::{PW_CLIENTONLY, PrintWindow};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, PW_RENDERFULLCONTENT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    PrintWindow,
    Screen,
}

impl std::str::FromStr for Method {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "printwindow" => Ok(Self::PrintWindow),
            "screen" => Ok(Self::Screen),
            other => Err(format!(
                "unknown capture method {other} (printwindow|screen)"
            )),
        }
    }
}

/// Physical pixels everywhere (call once, before any window query).
pub fn use_physical_pixels() {
    // SAFETY: a process-wide setting with no pointers; failure (already set) is harmless.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// A 32-bit top-down DIB section selected into a memory DC; freed on drop.
struct Dib {
    dc: HDC,
    bitmap: *mut core::ffi::c_void,
    old: *mut core::ffi::c_void,
    bits: *mut u8,
    w: usize,
    h: usize,
}

impl Dib {
    fn new(like: HDC, w: usize, h: usize) -> Result<Self, String> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        // SAFETY: `info` is a valid header; GDI writes the bits pointer.
        let (dc, bitmap) = unsafe {
            let dc = CreateCompatibleDC(like);
            let bm = CreateDIBSection(
                dc,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            (dc, bm)
        };
        if dc.is_null() || bitmap.is_null() || bits.is_null() {
            return Err("CreateDIBSection failed".into());
        }
        // SAFETY: both handles were just created and are valid.
        let old = unsafe { SelectObject(dc, bitmap) };
        Ok(Self {
            dc,
            bitmap,
            old,
            bits: bits.cast(),
            w,
            h,
        })
    }

    fn to_image(&self) -> RgbImage {
        // SAFETY: drawing into the section is done once GdiFlush returns.
        unsafe { GdiFlush() };
        // SAFETY: the section holds w*h BGRA pixels for as long as `self` lives.
        let px = unsafe { std::slice::from_raw_parts(self.bits, self.w * self.h * 4) };
        RgbImage::from_fn(self.w as u32, self.h as u32, |x, y| {
            let i = (y as usize * self.w + x as usize) * 4;
            Rgb([px[i + 2], px[i + 1], px[i]])
        })
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        // SAFETY: restores and frees exactly what `new` created.
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

/// The client area of an enumerated window as RGB (a stale handle just fails the calls).
pub fn grab_client(window: &WindowInfo, method: Method) -> Result<RgbImage, String> {
    let hwnd: HWND = window.hwnd;
    let mut r = RECT::default();
    // SAFETY: `r` is a valid out-pointer.
    if unsafe { GetClientRect(hwnd, &mut r) } == 0 {
        return Err("GetClientRect failed (window closed?)".into());
    }
    let (w, h) = (
        (r.right - r.left).max(0) as usize,
        (r.bottom - r.top).max(0) as usize,
    );
    if w == 0 || h == 0 {
        return Err("client area is empty (minimized?)".into());
    }
    let src_hwnd = match method {
        Method::PrintWindow => hwnd,
        Method::Screen => std::ptr::null_mut(),
    };
    // SAFETY: GetDC(null) is the screen; released below.
    let src = unsafe { GetDC(src_hwnd) };
    let dib = Dib::new(src, w, h);
    let ok = dib.as_ref().map(|d| {
        let mut origin = POINT { x: 0, y: 0 };
        // SAFETY: valid DCs and an out-pointer; the copy stays inside the DIB's size.
        unsafe {
            match method {
                Method::PrintWindow => {
                    PrintWindow(hwnd, d.dc, PW_CLIENTONLY | PW_RENDERFULLCONTENT) != 0
                }
                Method::Screen => {
                    ClientToScreen(hwnd, &mut origin);
                    let rop = SRCCOPY | CAPTUREBLT;
                    BitBlt(d.dc, 0, 0, w as i32, h as i32, src, origin.x, origin.y, rop) != 0
                }
            }
        }
    });
    let ok = ok.unwrap_or(false);
    // SAFETY: releases the DC obtained above.
    unsafe { ReleaseDC(src_hwnd, src) };
    let dib = dib?;
    if !ok {
        return Err(format!("{method:?} failed"));
    }
    Ok(dib.to_image())
}

/// True when every pixel is black: PrintWindow's failure mode on some GPU-composited windows.
pub fn all_black(img: &RgbImage) -> bool {
    img.pixels().all(|p| p.0 == [0, 0, 0])
}
