//! Round shapes (GDI+) and letters (GDI), drawn off the screen and shown at once.
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;

/// `0xRRGGBB` as GDI has it.
pub fn gdi(c: u32) -> u32 {
    (c & 0xff) << 16 | c & 0xff00 | c >> 16 & 0xff
}

/// One colour on its way to another.
pub fn mix(a: u32, b: u32, k: f32) -> u32 {
    let part = |s: u32| {
        let (a, b) = ((a >> s & 255) as f32, (b >> s & 255) as f32);
        ((a + (b - a) * k.clamp(0.0, 1.0)).round() as u32) << s
    };
    part(16) | part(8) | part(0)
}

pub struct Canvas {
    pub dc: HDC,
    g: *mut GpGraphics,
}

impl Canvas {
    fn argb(c: u32, see: f32) -> u32 {
        ((see.clamp(0.0, 1.0) * 255.0) as u32) << 24 | c
    }

    fn brush(&self, c: u32, see: f32, with: impl FnOnce(*mut GpBrush)) {
        let mut b: *mut GpSolidFill = null_mut();
        unsafe {
            GdipCreateSolidFill(Self::argb(c, see), &mut b);
            with(b.cast());
            GdipDeleteBrush(b.cast());
        }
    }

    fn pen(&self, c: u32, see: f32, wide: f32, with: impl FnOnce(*mut GpPen)) {
        let mut p: *mut GpPen = null_mut();
        unsafe {
            GdipCreatePen1(Self::argb(c, see), wide, UnitPixel, &mut p);
            GdipSetPenLineCap197819(p, LineCapRound, LineCapRound, DashCapRound);
            with(p);
            GdipDeletePen(p);
        }
    }

    pub fn fill(&self, x: f32, y: f32, w: f32, h: f32, c: u32) {
        let r = RECT {
            left: x as i32,
            top: y as i32,
            right: (x + w).ceil() as i32,
            bottom: (y + h).ceil() as i32,
        };
        unsafe {
            let b = CreateSolidBrush(gdi(c));
            FillRect(self.dc, &r, b);
            DeleteObject(b);
        }
    }

    pub fn round(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
        let d = (r * 2.0).min(w).min(h);
        if d <= 0.0 {
            return;
        }
        let mut p: *mut GpPath = null_mut();
        unsafe {
            GdipCreatePath(FillModeAlternate, &mut p);
            GdipAddPathArc(p, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(p, x + w - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(p, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(p, x, y + h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(p);
            self.brush(c, 1.0, |b| {
                GdipFillPath(self.g, b, p);
            });
            GdipDeletePath(p);
        }
    }

    pub fn dot(&self, x: f32, y: f32, r: f32, c: u32, see: f32) {
        self.brush(c, see, |b| unsafe {
            GdipFillEllipse(self.g, b, x - r, y - r, r * 2.0, r * 2.0);
        });
    }

    pub fn ring(&self, x: f32, y: f32, r: f32, wide: f32, c: u32, see: f32) {
        self.arc(x, y, r, wide, 0.0, 360.0, c, see);
    }

    pub fn arc(&self, x: f32, y: f32, r: f32, wide: f32, from: f32, sweep: f32, c: u32, see: f32) {
        self.pen(c, see, wide, |p| unsafe {
            GdipDrawArc(self.g, p, x - r, y - r, r * 2.0, r * 2.0, from, sweep);
        });
    }

    pub fn line(&self, a: (f32, f32), b: (f32, f32), wide: f32, c: u32, see: f32) {
        self.pen(c, see, wide, |p| unsafe {
            GdipDrawLine(self.g, p, a.0, a.1, b.0, b.1);
        });
    }

    pub fn text(&self, s: &str, font: HFONT, c: u32, x: f32, y: f32, w: f32, h: f32, how: u32) {
        let s: Vec<u16> = s.encode_utf16().collect();
        let mut r = RECT {
            left: x as i32,
            top: y as i32,
            right: (x + w) as i32,
            bottom: (y + h) as i32,
        };
        unsafe {
            GdipFlush(self.g, FlushIntentionSync);
            let old = SelectObject(self.dc, font);
            SetBkMode(self.dc, TRANSPARENT as _);
            SetTextColor(self.dc, gdi(c));
            DrawTextW(
                self.dc,
                s.as_ptr(),
                s.len() as i32,
                &mut r,
                how | DT_NOPREFIX,
            );
            SelectObject(self.dc, old);
        }
    }
}

/// Draws off the screen, then shows it at `x, y` of `to`.
pub fn shown(to: HDC, x: i32, y: i32, w: i32, h: i32, draw: impl FnOnce(&Canvas)) {
    if w <= 0 || h <= 0 {
        return;
    }
    unsafe {
        let dc = CreateCompatibleDC(to);
        let page = CreateCompatibleBitmap(to, w, h);
        let old = SelectObject(dc, page);
        let mut g: *mut GpGraphics = null_mut();
        if GdipCreateFromHDC(dc, &mut g) == Ok {
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
            draw(&Canvas { dc, g });
            GdipDeleteGraphics(g);
        }
        BitBlt(to, x, y, w, h, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
        DeleteObject(page);
        DeleteDC(dc);
    }
}

/// How high the letters stand when they go on in new lines within `w`.
pub fn high(on: HWND, s: &[u16], font: HFONT, w: i32) -> i32 {
    unsafe {
        let dc = GetDC(on);
        let old = SelectObject(dc, font);
        let mut r = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: 0,
        };
        DrawTextW(
            dc,
            s.as_ptr(),
            s.len() as i32,
            &mut r,
            DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
        );
        SelectObject(dc, old);
        ReleaseDC(on, dc);
        r.bottom
    }
}

pub fn font(name: &str, px: i32) -> HFONT {
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    unsafe {
        CreateFontW(
            -px,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET as _,
            OUT_TT_ONLY_PRECIS as _,
            0,
            CLEARTYPE_QUALITY as _,
            0,
            name.as_ptr(),
        )
    }
}

pub fn start() -> usize {
    let mut token = 0;
    let how = GdiplusStartupInput {
        GdiplusVersion: 1,
        DebugEventCallback: 0,
        SuppressBackgroundThread: 0,
        SuppressExternalCodecs: 0,
    };
    unsafe {
        let got = GdiplusStartup(&mut token, &how, null_mut());
        if got == Ok { token } else { 0 }
    }
}

pub fn stop(token: usize) {
    unsafe { GdiplusShutdown(token) }
}

pub fn keep_font(file: &'static [u8]) -> isize {
    let mut n = 0u32;
    unsafe {
        AddFontMemResourceEx(file.as_ptr().cast(), file.len() as u32, null(), &raw mut n) as isize
    }
}

pub fn drop_font(h: isize) {
    unsafe { RemoveFontMemResourceEx(h as _) };
}
