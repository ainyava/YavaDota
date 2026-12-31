use std::{
    io,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
    core::w,
};

#[derive(Default)]
pub struct Alerts {
    hwnd: HWND,
    last: Vec<String>,
    screen: (i32, i32),
}

impl Drop for Alerts {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            // The window is created and destroyed on the eframe UI thread.
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
    }
}

impl Alerts {
    pub fn show(&mut self, lines: Vec<String>) -> io::Result<()> {
        // Only this UI thread owns the HWND. The system STATIC class needs no
        // custom message loop or callback into Rust.
        unsafe {
            let screen = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            if self.last == lines && self.screen == screen {
                return Ok(());
            }
            if lines.is_empty() {
                if !self.hwnd.is_null() {
                    ShowWindow(self.hwnd, SW_HIDE);
                }
                self.last.clear();
                return Ok(());
            }
            if self.hwnd.is_null() {
                self.hwnd = CreateWindowExW(
                    WS_EX_LAYERED
                        | WS_EX_TRANSPARENT
                        | WS_EX_TOOLWINDOW
                        | WS_EX_NOACTIVATE
                        | WS_EX_TOPMOST,
                    w!("STATIC"),
                    w!("Yava notifications"),
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null(),
                );
                if self.hwnd.is_null() {
                    return Err(io::Error::last_os_error());
                }
            }
            let width = screen.0.clamp(64, 620);
            let mut bitmap = Bitmap::new(width)?;
            let height = bitmap.draw(&lines);
            let origin = POINT { x: 0, y: 0 };
            let dest = POINT {
                x: (screen.0 - width) / 2,
                y: screen.1 / 10,
            };
            let size = SIZE {
                cx: width,
                cy: height,
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            if UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                &dest,
                &size,
                bitmap.dc,
                &origin,
                0,
                &blend,
                ULW_ALPHA,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            self.last = lines;
            self.screen = screen;
        }
        Ok(())
    }
}

struct Bitmap {
    dc: HDC,
    bitmap: HBITMAP,
    font: HFONT,
    pixels: *mut u32,
    width: i32,
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        // Deleting the memory DC deselects both objects before freeing them.
        unsafe {
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
        }
    }
}

impl Bitmap {
    const HEIGHT: i32 = 320;
    fn new(width: i32) -> io::Result<Self> {
        assert!((64..=620).contains(&width));
        let height = Self::HEIGHT;
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width;
            info.bmiHeader.biHeight = -height;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut bits = null_mut();
            let dc = CreateCompatibleDC(null_mut());
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let font = CreateFontW(
                -21,
                0,
                0,
                0,
                700,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                ANTIALIASED_QUALITY as u32,
                0,
                w!("Segoe UI"),
            );
            let image = Self {
                dc,
                bitmap,
                font,
                pixels: bits.cast(),
                width,
            };
            if dc.is_null()
                || bitmap.is_null()
                || font.is_null()
                || bits.is_null()
                || SelectObject(dc, bitmap).is_null()
                || SelectObject(dc, font).is_null()
            {
                return Err(io::Error::last_os_error());
            }
            bits.cast::<u32>().write_bytes(0, (width * height) as usize);
            Ok(image)
        }
    }

    fn draw(&mut self, lines: &[String]) -> i32 {
        let width = self.width;
        // GDI produces a grayscale coverage mask, not meaningful alpha.
        unsafe {
            SetBkMode(self.dc, TRANSPARENT as i32);
            SetTextColor(self.dc, 0xffffff);
            let mut y = 2;
            let mut first_end = 0;
            for line in lines {
                let text: Vec<_> = line.encode_utf16().collect();
                let mut rect = RECT {
                    left: 3,
                    top: y,
                    right: width - 3,
                    bottom: Self::HEIGHT - 2,
                };
                let h = DrawTextW(
                    self.dc,
                    text.as_ptr(),
                    text.len() as i32,
                    &mut rect,
                    DT_CENTER | DT_WORDBREAK | DT_NOPREFIX,
                );
                y = (y + h + 6).min(Self::HEIGHT);
                if first_end == 0 {
                    first_end = y;
                }
                if y == Self::HEIGHT {
                    break;
                }
            }
            GdiFlush();
            // The top-down 32-bit DIB has exactly width pixels per row.
            let pixels = std::slice::from_raw_parts_mut(self.pixels, (width * y) as usize);
            crate::notifications::apply_alpha(pixels, width as usize, first_end as usize);
            y
        }
    }
}
