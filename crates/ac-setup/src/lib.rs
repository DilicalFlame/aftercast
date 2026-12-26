//! The look of the installer: NSIS keeps doing the work with its own windows, buttons and
//! texts, and this puts them where the app would have them and draws them as the app would.
//! `installer.nsh` calls [`dress`] before the first page and [`undress`] after the last. When
//! it does not load, the installer is the plain one.
#![cfg(windows)]
#![allow(clippy::too_many_arguments)] // a place, a size and a colour are many

mod art;
mod draw;

use art::Page;
use draw::{font, gdi, mix};
use std::cell::Cell;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

const PAGE: u32 = 0x1a1a1c;
const RAISED: u32 = 0x333337;
const HOVER: u32 = 0x434348;
const TEXT: u32 = 0xf6f5f2;
const DIM: u32 = 0xb9b8b5;
const MARIGOLD: u32 = 0xffbf3f;
const ON_MARIGOLD: u32 = 0x2b1b00;

/// The window, the art at its left, and the words beside it, in 96 to the inch.
const WIDE: i32 = 780;
const HIGH: i32 = 480;
const ART: i32 = 300;
const LEFT: i32 = 340;
const ROOM: i32 = 400;

/// Kinds of "static", which windows-sys keeps elsewhere.
const SS_ICON: u32 = 3;
const SS_BITMAP: u32 = 14;
const SS_ENDELLIPSIS: u32 = 0x4000;

const TICK: usize = 0xac;
const OLD: windows_sys::core::PCWSTR = w!("ac.old");
/// Which of the installer's own things are what.
const NEXT: i32 = 1;
const CANCEL: i32 = 2;
const BACK: i32 = 3;
const HEAD: i32 = 1037;
const UNDER: i32 = 1038;
const INTRO: i32 = 1006;
const DETAILS: i32 = 1027;

struct Look {
    main: HWND,
    dpi: i32,
    gdiplus: usize,
    kept: [isize; 3],
    /// Text, strong, head, and the large figures.
    fonts: [HFONT; 4],
    page_brush: HBRUSH,
    raised_brush: HBRUSH,
    from: u32,
    came: u32,
    was: Page,
    page: Page,
    worked: bool,
    dialog: HWND,
    field: RECT,
    bar: HWND,
    done: f32,
    head: u64,
    hot: HWND,
}

thread_local! { static LOOK: Cell<*mut Look> = const { Cell::new(null_mut()) }; }

/// All of it lives on the one thread the installer's windows are on. A message can come while
/// another is being answered, so what is taken from here is never kept over a call that sends.
fn look() -> Option<&'static mut Look> {
    unsafe { LOOK.get().as_mut() }
}

fn px(v: i32) -> i32 {
    v * look().map_or(96, |l| l.dpi) / 96
}

fn class(h: HWND) -> String {
    let mut b = [0u16; 32];
    let n = unsafe { GetClassNameW(h, b.as_mut_ptr(), 32) };
    String::from_utf16_lossy(&b[..n.max(0) as usize]).to_lowercase()
}

fn words(h: HWND) -> Vec<u16> {
    unsafe {
        let mut b = vec![0u16; GetWindowTextLengthW(h).max(0) as usize + 1];
        let n = GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32);
        b.truncate(n.max(0) as usize);
        b
    }
}

fn style(h: HWND) -> u32 {
    unsafe { GetWindowLongW(h, GWL_STYLE) as u32 }
}

fn inside(h: HWND) -> Vec<HWND> {
    let mut all = vec![];
    unsafe {
        let mut c = GetWindow(h, GW_CHILD);
        while !c.is_null() {
            all.push(c);
            c = GetWindow(c, GW_HWNDNEXT);
        }
    }
    all
}

fn put(h: HWND, x: i32, y: i32, w: i32, high: i32) {
    unsafe {
        SetWindowPos(
            h,
            null_mut(),
            x,
            y,
            w,
            high,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS,
        )
    };
}

fn redraw(h: HWND) {
    unsafe {
        RedrawWindow(
            h,
            std::ptr::null(),
            null_mut(),
            RDW_INVALIDATE | RDW_NOERASE | RDW_UPDATENOW,
        )
    };
}

/// Answers a window's messages before it does.
fn over(h: HWND, with: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT) {
    unsafe {
        if GetPropW(h, OLD).is_null() {
            let old = SetWindowLongPtrW(h, GWLP_WNDPROC, with as *const () as _);
            SetPropW(h, OLD, old as _);
        }
    }
}

unsafe fn usual(h: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    unsafe {
        let old = GetPropW(h, OLD);
        if m == WM_NCDESTROY {
            RemovePropW(h, OLD);
        }
        if old.is_null() {
            return DefWindowProcW(h, m, a, b);
        }
        let old: WNDPROC = std::mem::transmute(old);
        CallWindowProcW(old, h, m, a, b)
    }
}

/// # Safety
/// `main` is the installer's window, and this is its thread.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn dress(main: HWND) -> i32 {
    unsafe {
        let gdiplus = draw::start();
        if gdiplus == 0 || !LOOK.get().is_null() || IsWindow(main) == 0 {
            return 0;
        }
        let kept = [
            &include_bytes!("../fonts/text.ttf")[..],
            include_bytes!("../fonts/strong.ttf"),
            include_bytes!("../fonts/head.ttf"),
        ]
        .map(draw::keep_font);
        let now = GetTickCount();
        LOOK.set(Box::into_raw(Box::new(Look {
            main,
            dpi: GetDpiForWindow(main).max(96) as i32,
            gdiplus,
            kept,
            fonts: [null_mut(); 4],
            page_brush: CreateSolidBrush(gdi(PAGE)),
            raised_brush: CreateSolidBrush(gdi(RAISED)),
            from: now,
            came: now,
            was: Page::Hello,
            page: Page::Hello,
            worked: false,
            dialog: null_mut(),
            field: std::mem::zeroed(),
            bar: null_mut(),
            done: 0.0,
            head: 0,
            hot: null_mut(),
        })));
        let (dark, bar, ink) = (1i32, gdi(0x101011), gdi(DIM));
        DwmSetWindowAttribute(main, 20, (&raw const dark).cast(), 4);
        DwmSetWindowAttribute(main, 35, (&raw const bar).cast(), 4);
        DwmSetWindowAttribute(main, 36, (&raw const ink).cast(), 4);
        SetWindowLongW(main, GWL_STYLE, (style(main) | WS_CLIPCHILDREN) as i32);
        over(main, on_main);
        for b in [NEXT, CANCEL, BACK] {
            over(GetDlgItem(main, b), on_button);
        }
        size(None);
        SetTimer(main, TICK, 16, None);
        1
    }
}

/// # Safety
/// After the installer's window is gone.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn undress() -> i32 {
    let p = LOOK.replace(null_mut());
    if p.is_null() {
        return 0;
    }
    unsafe {
        let l = Box::from_raw(p);
        for f in l.fonts {
            DeleteObject(f);
        }
        DeleteObject(l.page_brush);
        DeleteObject(l.raised_brush);
        l.kept.into_iter().for_each(draw::drop_font);
        draw::stop(l.gdiplus);
    }
    1
}

/// The window at its size, in the middle of the screen or where Windows says.
fn size(at: Option<(i32, i32)>) {
    let Some(l) = look() else { return };
    unsafe {
        for f in l.fonts {
            DeleteObject(f);
        }
        l.fonts = [
            font("Aftercast Text", px(16)),
            font("Aftercast Strong", px(16)),
            font("Aftercast Head", px(36)),
            font("Aftercast Head", px(72)),
        ];
        let mut r = RECT {
            left: 0,
            top: 0,
            right: px(WIDE),
            bottom: px(HIGH),
        };
        AdjustWindowRectExForDpi(
            &mut r,
            style(l.main),
            0,
            GetWindowLongW(l.main, GWL_EXSTYLE) as u32,
            l.dpi as u32,
        );
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let (x, y) = at.unwrap_or_else(|| {
            let mut m: MONITORINFO = std::mem::zeroed();
            m.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromWindow(l.main, MONITOR_DEFAULTTONEAREST), &mut m);
            (
                (m.rcWork.left + m.rcWork.right - w) / 2,
                (m.rcWork.top + m.rcWork.bottom - h) / 2,
            )
        });
        put(l.main, x, y, w, h);
    }
    lay();
}

/// Puts everything of the page in its place.
fn lay() {
    let Some(l) = look() else { return };
    let (main, dialog, fonts) = (l.main, l.dialog, l.fonts);
    unsafe {
        let (mut right, foot) = (px(LEFT + ROOM), px(HIGH - 40 - 44));
        for b in [NEXT, BACK, CANCEL] {
            let h = GetDlgItem(main, b);
            SendMessageW(h, WM_SETFONT, fonts[1] as WPARAM, 0);
            let w = px(if b == NEXT { 132 } else { 92 });
            // Cancel stands apart, at the left of the words.
            let x = if b == CANCEL { px(LEFT) } else { right - w };
            put(h, x, foot, w, px(44));
            right -= w + px(8);
        }

        let full = !dialog.is_null()
            && inside(dialog)
                .iter()
                .any(|&c| class(c) == "static" && style(c) & 0x1f == SS_BITMAP);
        let mut y = px(48);
        for c in inside(main) {
            match GetDlgCtrlID(c) {
                NEXT | CANCEL | BACK => {}
                id @ (HEAD | UNDER) if !full => {
                    let f = fonts[if id == HEAD { 2 } else { 0 }];
                    SendMessageW(c, WM_SETFONT, f as WPARAM, 0);
                }
                _ if c == dialog => {}
                _ => put(c, -9000, 0, 10, 10),
            }
        }
        if !full {
            for (id, f, gap) in [(HEAD, fonts[2], 8), (UNDER, fonts[0], 22)] {
                let c = GetDlgItem(main, id);
                let high = draw::high(main, &words(c), f, px(ROOM));
                put(c, px(LEFT), y, px(ROOM), high);
                InvalidateRect(c, std::ptr::null(), 1);
                y += high + px(gap);
            }
        }
        if !dialog.is_null() {
            put(dialog, px(LEFT), y, px(ROOM), foot - px(16) - y);
            fill(dialog, full);
        }
        InvalidateRect(main, std::ptr::null(), 0);
    }
}

/// One under the other: what a page of the installer holds.
fn fill(dialog: HWND, full: bool) {
    let Some(l) = look() else { return };
    let (fonts, wide) = (l.fonts, px(ROOM));
    let mut parts = inside(dialog);
    parts.sort_by_key(|&c| unsafe { GetDlgCtrlID(c) } != INTRO); // what it is about comes first
    let work = parts.iter().any(|&c| class(c) == PROGRESS);
    let (mut y, mut titled) = (0, !full);
    unsafe {
        for &c in &parts {
            let (kind, look_of) = (class(c), style(c));
            let id = GetDlgCtrlID(c);
            SendMessageW(c, WM_SETFONT, fonts[0] as WPARAM, 0);
            if look_of & WS_VISIBLE == 0 && kind != PROGRESS {
                continue;
            }
            match kind.as_str() {
                "static" if matches!(look_of & 0x1f, SS_BITMAP | SS_ICON) => {
                    _ = ShowWindow(c, SW_HIDE)
                }
                "static" => {
                    let f = if titled { fonts[0] } else { fonts[2] };
                    SendMessageW(c, WM_SETFONT, f as WPARAM, 0);
                    let high = if work {
                        px(22)
                    } else {
                        draw::high(dialog, &words(c), f, wide)
                    };
                    if work {
                        SetWindowLongW(c, GWL_STYLE, (look_of | SS_ENDELLIPSIS) as i32);
                    }
                    put(c, 0, y, wide, high);
                    y += high + px(if titled { 12 } else { 14 });
                    titled = true;
                }
                "edit" => {
                    SetWindowLongW(c, GWL_STYLE, (look_of & !WS_BORDER) as i32);
                    SetWindowLongW(
                        c,
                        GWL_EXSTYLE,
                        GetWindowLongW(c, GWL_EXSTYLE) & !(WS_EX_CLIENTEDGE as i32),
                    );
                    let beside = parts
                        .iter()
                        .copied()
                        .find(|&b| GetDlgCtrlID(b) == 1001 && class(b) == "button");
                    let room = wide - beside.map_or(0, |_| px(112));
                    let field = RECT {
                        left: 0,
                        top: y + px(6),
                        right: room,
                        bottom: y + px(52),
                    };
                    if let Some(l) = look() {
                        l.field = field;
                    }
                    let line = draw::high(dialog, &[65], fonts[0], wide);
                    SetWindowPos(
                        c,
                        null_mut(),
                        px(16),
                        field.top + (px(46) - line) / 2,
                        room - px(32),
                        line,
                        SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE,
                    );
                    if let Some(b) = beside {
                        SendMessageW(b, WM_SETFONT, fonts[1] as WPARAM, 0);
                        put(b, room + px(8), field.top, px(104), px(46));
                    }
                    y = field.bottom + px(16);
                }
                "button" if look_of & 0xf == BS_GROUPBOX as u32 || id == DETAILS => {
                    _ = ShowWindow(c, SW_HIDE)
                }
                "button" => {
                    over(c, on_button);
                    if id != 1001 {
                        let high = draw::high(dialog, &words(c), fonts[0], wide - px(38))
                            .max(px(24))
                            + px(12);
                        put(c, 0, y, wide, high);
                        y += high;
                    }
                }
                PROGRESS => {
                    over(c, on_bar);
                    put(c, 0, y, wide, px(112));
                    y += px(124);
                    if let Some(l) = look() {
                        l.bar = c;
                    }
                }
                _ => _ = ShowWindow(c, SW_HIDE),
            }
        }
        SetWindowLongW(dialog, GWL_STYLE, (style(dialog) | WS_CLIPCHILDREN) as i32);
        RedrawWindow(
            dialog,
            std::ptr::null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
        );
    }
}

const PROGRESS: &str = "msctls_progress32";

/// A page is about to show.
fn turn(dialog: HWND) {
    let Some(l) = look() else { return };
    let parts = inside(dialog);
    let has = |kind: &str| parts.iter().any(|&c| class(c) == kind);
    let page = if has(PROGRESS) {
        Page::Work
    } else if has("edit") {
        if parts.iter().any(|&c| unsafe { GetDlgCtrlID(c) } == 1001) {
            Page::Place
        } else {
            Page::Leave
        }
    } else if l.worked {
        Page::Done
    } else {
        Page::Hello
    };
    (l.dialog, l.bar, l.field, l.done) = (dialog, null_mut(), unsafe { std::mem::zeroed() }, 0.0);
    l.worked |= page == Page::Work;
    if page != l.page {
        (l.was, l.page, l.came) = (l.page, page, unsafe { GetTickCount() });
    }
    lay();
}

fn picture(dc: HDC) {
    let Some(l) = look() else { return };
    let since = |t: u32| unsafe { GetTickCount().wrapping_sub(t) as f32 / 1000.0 };
    let (w, h) = (px(ART), px(HIGH));
    draw::shown(dc, 0, 0, w, h, |c| {
        art::draw(
            c,
            w as f32,
            h as f32,
            l.dpi as f32 / 96.0,
            since(l.from) + 7.0,
            since(l.came),
            l.was,
            l.page,
            l.done,
        )
    });
}

fn tick() {
    let Some(l) = look() else { return };
    let (main, bar) = (l.main, l.bar);
    unsafe {
        if IsIconic(main) != 0 {
            return;
        }
        let dc = GetDC(main);
        picture(dc);
        ReleaseDC(main, dc);
        if !bar.is_null() {
            let mut r: PBRANGE = std::mem::zeroed();
            SendMessageW(bar, PBM_GETRANGE, 1, (&raw mut r) as LPARAM);
            let at = SendMessageW(bar, PBM_GETPOS, 0, 0) as f32 / (r.iHigh - r.iLow).max(1) as f32;
            if let Some(l) = look() {
                l.done += (at.clamp(0.0, 1.0) - l.done) * 0.14;
                if at >= 1.0 && l.done > 0.995 {
                    l.done = 1.0;
                }
            }
            redraw(bar);
        }
        // The words at the top change while a page is up: "Installing", then that it is done.
        let mut sum = 5381u64;
        for id in [HEAD, UNDER] {
            words(GetDlgItem(main, id))
                .into_iter()
                .for_each(|c| sum = sum.wrapping_mul(33) ^ u64::from(c));
        }
        if let Some(l) = look()
            && l.head != sum
        {
            l.head = sum;
            lay();
        }
    }
}

unsafe extern "system" fn on_main(h: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_TIMER if a == TICK => {
                tick();
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut p: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(h, &mut p);
                if let Some(l) = look() {
                    FillRect(
                        dc,
                        &RECT {
                            left: px(ART),
                            top: 0,
                            right: px(WIDE) + 9,
                            bottom: px(HIGH) + 9,
                        },
                        l.page_brush,
                    );
                }
                picture(dc);
                EndPaint(h, &p);
                return 0;
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLORDLG => {
                return colour(a as HDC, GetDlgCtrlID(b as HWND) == UNDER);
            }
            WM_PARENTNOTIFY if a & 0xffff == WM_CREATE as usize && class(b as HWND) == "#32770" => {
                over(b as HWND, on_dialog)
            }
            WM_DPICHANGED => {
                if let Some(l) = look() {
                    l.dpi = (a & 0xffff) as i32;
                }
                let r = &*(b as *const RECT);
                size(Some((r.left, r.top)));
                return 0;
            }
            WM_DESTROY => _ = KillTimer(h, TICK),
            _ => {}
        }
        usual(h, m, a, b)
    }
}

/// The colours of a text, over the page.
fn colour(dc: HDC, dim: bool) -> LRESULT {
    let Some(l) = look() else { return 0 };
    unsafe {
        SetTextColor(dc, gdi(if dim { DIM } else { TEXT }));
        SetBkColor(dc, gdi(PAGE));
    }
    l.page_brush as LRESULT
}

unsafe extern "system" fn on_dialog(h: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_SHOWWINDOW if a != 0 => turn(h),
            WM_ERASEBKGND => {
                if let Some(l) = look() {
                    let mut r: RECT = std::mem::zeroed();
                    GetClientRect(h, &mut r);
                    draw::shown(a as HDC, 0, 0, r.right, r.bottom, |c| {
                        c.fill(0.0, 0.0, r.right as f32, r.bottom as f32, PAGE);
                        let f = l.field;
                        c.round(
                            f.left as f32,
                            f.top as f32,
                            (f.right - f.left) as f32,
                            (f.bottom - f.top) as f32,
                            px(14) as f32,
                            RAISED,
                        );
                    });
                }
                return 1;
            }
            WM_CTLCOLORDLG | WM_CTLCOLORBTN => return colour(a as HDC, false),
            // A path that can only be read is a "static" too.
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC if class(b as HWND) == "edit" => {
                if let Some(l) = look() {
                    SetTextColor(a as HDC, gdi(TEXT));
                    SetBkColor(a as HDC, gdi(RAISED));
                    return l.raised_brush as LRESULT;
                }
            }
            WM_CTLCOLORSTATIC => {
                let head = look().is_some_and(|l| {
                    SendMessageW(b as HWND, WM_GETFONT, 0, 0) == l.fonts[2] as LRESULT
                });
                return colour(a as HDC, !head);
            }
            _ => {}
        }
        usual(h, m, a, b)
    }
}

/// The buttons, and what can be ticked or picked.
unsafe extern "system" fn on_button(h: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_ERASEBKGND => return 1,
            WM_PAINT | WM_PRINTCLIENT => {
                let mut p: PAINTSTRUCT = std::mem::zeroed();
                button(h, BeginPaint(h, &mut p));
                EndPaint(h, &p);
                return 0;
            }
            WM_MOUSEMOVE => {
                if let Some(l) = look()
                    && l.hot != h
                {
                    l.hot = h;
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: h,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut t);
                    redraw(h);
                }
            }
            WM_MOUSELEAVE => {
                if let Some(l) = look() {
                    l.hot = null_mut();
                }
                redraw(h);
            }
            _ => {}
        }
        let got = usual(h, m, a, b);
        // It draws itself at these, at once: the look goes over that.
        if matches!(
            m,
            BM_SETSTATE
                | BM_SETCHECK
                | BM_SETSTYLE
                | WM_SETFOCUS
                | WM_KILLFOCUS
                | WM_ENABLE
                | WM_SETTEXT
                | WM_UPDATEUISTATE
                | WM_LBUTTONDOWN
                | WM_LBUTTONUP
                | WM_CAPTURECHANGED
                | WM_KEYDOWN
                | WM_KEYUP
        ) && IsWindowVisible(h) != 0
        {
            redraw(h);
        }
        got
    }
}

unsafe fn button(h: HWND, dc: HDC) {
    let Some(l) = look() else { return };
    let (fonts, hot) = (l.fonts, l.hot == h);
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        let (w, high) = (r.right as f32, r.bottom as f32);
        let (id, kind) = (GetDlgCtrlID(h), style(h) & 0xf);
        let off = IsWindowEnabled(h) == 0;
        let held = SendMessageW(h, BM_GETSTATE, 0, 0) as u32 & BST_PUSHED != 0;
        let near =
            GetFocus() == h && SendMessageW(h, WM_QUERYUISTATE, 0, 0) as u32 & UISF_HIDEFOCUS == 0;
        let on = SendMessageW(h, BM_GETCHECK, 0, 0) == BST_CHECKED as LRESULT;
        // "< &Back" is told by where it stands.
        let said: String = String::from_utf16_lossy(&words(h)).replace(['&', '<', '>'], "");
        let s = px(100) as f32 / 100.0;
        draw::shown(dc, 0, 0, r.right, r.bottom, |c| {
            c.fill(0.0, 0.0, w, high, PAGE);
            let fade = |x: u32| if off { mix(x, PAGE, 0.6) } else { x };
            if matches!(
                kind as i32,
                BS_CHECKBOX | BS_AUTOCHECKBOX | BS_RADIOBUTTON | BS_AUTORADIOBUTTON
            ) {
                let (box_, y) = (24.0 * s, (high - 24.0 * s) / 2.0);
                let round = matches!(kind as i32, BS_RADIOBUTTON | BS_AUTORADIOBUTTON);
                if near {
                    c.round(
                        0.0,
                        y - 2.0 * s,
                        box_ + 4.0 * s,
                        box_ + 4.0 * s,
                        if round { 14.0 } else { 10.0 } * s,
                        TEXT,
                    );
                }
                let ground = if on {
                    MARIGOLD
                } else if hot {
                    HOVER
                } else {
                    RAISED
                };
                c.round(
                    2.0 * s,
                    y,
                    box_,
                    box_,
                    if round { 12.0 } else { 8.0 } * s,
                    fade(ground),
                );
                if on && round {
                    c.dot(
                        2.0 * s + box_ / 2.0,
                        y + box_ / 2.0,
                        5.0 * s,
                        ON_MARIGOLD,
                        1.0,
                    );
                } else if on {
                    let at = |x: f32, dy: f32| (2.0 * s + x * s, y + dy * s);
                    c.line(at(7.0, 12.5), at(10.6, 16.0), 2.4 * s, ON_MARIGOLD, 1.0);
                    c.line(at(10.6, 16.0), at(17.2, 8.4), 2.4 * s, ON_MARIGOLD, 1.0);
                }
                let tall = draw::high(
                    h,
                    &said.encode_utf16().collect::<Vec<_>>(),
                    fonts[0],
                    (w - 38.0 * s) as i32,
                ) as f32;
                c.text(
                    &said,
                    fonts[0],
                    fade(TEXT),
                    38.0 * s,
                    (high - tall) / 2.0,
                    w - 38.0 * s,
                    tall,
                    DT_WORDBREAK,
                );
                return;
            }
            if off && id != NEXT {
                return; // nothing to press: nothing to see
            }
            let (ground, ink) = match id {
                NEXT => (if hot { 0xffcc66 } else { MARIGOLD }, ON_MARIGOLD),
                CANCEL => (
                    if hot { RAISED } else { PAGE },
                    if hot { TEXT } else { DIM },
                ),
                _ => (if hot { HOVER } else { RAISED }, TEXT),
            };
            let give = if held { 1.5 * s } else { 0.0 };
            if near {
                c.round(0.0, 0.0, w, high, 16.0 * s, TEXT);
                c.round(
                    2.0 * s,
                    2.0 * s,
                    w - 4.0 * s,
                    high - 4.0 * s,
                    14.0 * s,
                    PAGE,
                );
            }
            let rim = if near { 3.5 * s } else { 0.0 } + give;
            c.round(
                rim,
                rim,
                w - rim * 2.0,
                high - rim * 2.0,
                14.0 * s,
                fade(ground),
            );
            c.text(
                said.trim(),
                fonts[1],
                fade(ink),
                0.0,
                0.0,
                w,
                high,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        });
    }
}

unsafe extern "system" fn on_bar(h: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut p: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(h, &mut p);
                if let Some(l) = look() {
                    let mut r: RECT = std::mem::zeroed();
                    GetClientRect(h, &mut r);
                    let (w, high, k) = (r.right as f32, r.bottom as f32, l.done);
                    let s = l.dpi as f32 / 96.0;
                    draw::shown(dc, 0, 0, r.right, r.bottom, |c| {
                        c.fill(0.0, 0.0, w, high, PAGE);
                        c.text(
                            &format!("{}%", (k * 100.0).round()),
                            l.fonts[3],
                            TEXT,
                            0.0,
                            0.0,
                            w,
                            88.0 * s,
                            DT_SINGLELINE | DT_VCENTER,
                        );
                        let y = high - 14.0 * s;
                        c.round(0.0, y, w, 12.0 * s, 6.0 * s, HOVER);
                        let long = (w * k).max(12.0 * s);
                        c.round(0.0, y, long, 12.0 * s, 6.0 * s, MARIGOLD);
                        // A light that runs along what is done.
                        let at = (GetTickCount().wrapping_sub(l.from) as f32 / 1300.0).fract()
                            * (long + 60.0 * s)
                            - 30.0 * s;
                        for i in 0..12 {
                            let x = at + (i as f32 - 6.0) * 3.0 * s;
                            if k < 1.0 && x > 6.0 * s && x < long - 6.0 * s {
                                c.dot(x, y + 6.0 * s, 4.0 * s, 0xffe9b8, 0.10);
                            }
                        }
                    });
                }
                EndPaint(h, &p);
                0
            }
            _ => usual(h, m, a, b),
        }
    }
}
