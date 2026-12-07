//! `mindfuckery-launcher`: the window the exe opens first — the title and
//! its start options picked before the game takes the screen over.
//!
//! A plain Win32 window painted through a memory DIB (the same GDI path
//! the settings menu uses), so the launcher and the game are one binary.

// The window proc is one unsafe scope by nature; the lint would only add
// noise to every Win32 call inside it.
#![allow(unsafe_op_in_unsafe_fn)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

mod components;
mod config;

/// What PLAY starts the title with.
pub struct Launch {
    pub exe: PathBuf,
    /// The console the title sees: Series S when set, Series X otherwise.
    pub series_s: bool,
    /// The title's streamed-memory budget in MB (`--stream-budget`).
    pub stream_mb: Option<u64>,
    /// The card-memory budget in MB (`--card-budget`).
    pub card_mb: Option<u64>,
    /// NVIDIA's shader heap in MiB to ask `nv-profile` for, if picked.
    pub heap_mb: Option<u32>,
    /// Supported in-game F1 settings, applied as the launch environment.
    pub settings: Vec<(String, String)>,
}

/// The window until PLAY (the title's choices) or its close (none).
pub fn pick(default_exe: Option<PathBuf>) -> Option<Launch> {
    components::start();
    Launcher::new(default_exe).run()
}

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Appends a line to the launch log. Callable from any thread.
/// The log panel is drawn only on the launch page (after PLAY).
pub fn push_log(line: impl Into<String>) {
    if let Ok(mut log) = LOG.lock() {
        if log.len() >= 256 {
            log.remove(0);
        }
        log.push(line.into());
    }
}

fn log_snapshot() -> Vec<String> {
    LOG.lock().map(|l| (*l).clone()).unwrap_or_default()
}

// ------------------------------------------------------------------ FFI

#[repr(C)]
#[derive(Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Default)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Default)]
struct Msg {
    hwnd: usize,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: Point,
}

#[repr(C)]
#[derive(Default)]
struct PaintStruct {
    hdc: usize,
    erase: i32,
    paint: Rect,
    restore: i32,
    inc_update: i32,
    reserved: [u32; 32],
}

#[repr(C)]
struct WndClassEx {
    size: u32,
    style: u32,
    wnd_proc: usize,
    cls_extra: i32,
    wnd_extra: i32,
    instance: usize,
    icon: usize,
    cursor: usize,
    background: usize,
    menu_name: usize,
    class_name: *const u16,
    icon_small: usize,
}

#[repr(C)]
struct BitmapInfoHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_pels_per_meter: i32,
    y_pels_per_meter: i32,
    clr_used: u32,
    clr_important: u32,
}

#[repr(C)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [u32; 1],
}

#[repr(C)]
#[derive(Default)]
struct GdiSize {
    cx: i32,
    cy: i32,
}

#[repr(C)]
struct MinMaxInfo {
    reserved: Point,
    max_size: Point,
    max_position: Point,
    min_track_size: Point,
    max_track_size: Point,
}

// CREATESTRUCTW: WM_CREATE's lParam points here; lpCreateParams is the
// lpParam CreateWindowExW was given (our `Launcher`).
#[repr(C)]
struct CreateStruct {
    create_params: usize,
}

// OPENFILENAMEW (comdlg32), field order as in the SDK.
#[repr(C)]
struct OpenFileName {
    size: u32,
    owner: usize,
    instance: usize,
    filter: *const u16,
    custom_filter: usize,
    max_custom: u32,
    filter_index: u32,
    file: usize,
    max_file: u32,
    file_title: usize,
    max_file_title: u32,
    initial_dir: usize,
    title: usize,
    flags: u32,
    offset: u16,
    extension: u16,
    def_ext: usize,
    data: isize,
    hook: usize,
    template: usize,
    reserved: usize,
    reserved2: u32,
    flags_ex: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> usize;
    fn LoadLibraryW(name: *const u16) -> usize;
    fn GetProcAddress(module: usize, name: *const u8) -> *mut c_void;
    fn GlobalAlloc(flags: u32, bytes: usize) -> usize;
    fn GlobalLock(handle: usize) -> usize;
    fn GlobalUnlock(handle: usize) -> i32;
    fn GlobalSize(handle: usize) -> usize;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(class: *const WndClassEx) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: usize,
        menu: usize,
        instance: usize,
        param: usize,
    ) -> usize;
    fn DefWindowProcW(hwnd: usize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn DestroyWindow(hwnd: usize) -> i32;
    fn ShowWindow(hwnd: usize, cmd: i32) -> i32;
    fn UpdateWindow(hwnd: usize) -> i32;
    fn GetMessageW(msg: *mut Msg, hwnd: usize, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn PostQuitMessage(code: i32);
    fn BeginPaint(hwnd: usize, paint: *mut PaintStruct) -> usize;
    fn EndPaint(hwnd: usize, paint: *const PaintStruct) -> i32;
    fn GetClientRect(hwnd: usize, rect: *mut Rect) -> i32;
    fn InvalidateRect(hwnd: usize, rect: *const Rect, erase: i32) -> i32;
    fn SetCapture(hwnd: usize) -> usize;
    fn ReleaseCapture() -> i32;
    fn LoadCursorW(instance: usize, name: *const u16) -> usize;
    fn GetWindowLongPtrW(hwnd: usize, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: usize, index: i32, value: isize) -> isize;
    fn SetProcessDPIAware() -> i32;
    fn SetProcessDpiAwarenessContext(context: usize) -> i32;
    fn SetWindowPos(hwnd: usize, after: usize, x: i32, y: i32, width: i32, height: i32, flags: u32) -> i32;
    fn SetTimer(hwnd: usize, id: usize, interval: u32, proc: usize) -> usize;
    fn KillTimer(hwnd: usize, id: usize) -> i32;
    fn ScreenToClient(hwnd: usize, pt: *mut Point) -> i32;
    fn IsZoomed(hwnd: usize) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn OpenClipboard(hwnd: usize) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, data: usize) -> usize;
    fn GetClipboardData(format: u32) -> usize;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: usize) -> usize;
    fn DeleteDC(hdc: usize) -> i32;
    fn CreateDIBSection(
        hdc: usize,
        info: *const BitmapInfo,
        usage: u32,
        bits: *mut *mut c_void,
        section: usize,
        offset: u32,
    ) -> usize;
    fn SelectObject(hdc: usize, object: usize) -> usize;
    fn DeleteObject(object: usize) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn AddFontMemResourceEx(
        memory: *const c_void,
        size: u32,
        reserved: *mut c_void,
        count: *mut u32,
    ) -> usize;
    fn RemoveFontMemResourceEx(handle: usize) -> i32;
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strikeout: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: *const u16,
    ) -> usize;
    fn SetBkMode(hdc: usize, mode: i32) -> i32;
    fn SetTextColor(hdc: usize, color: u32) -> u32;
    fn TextOutW(hdc: usize, x: i32, y: i32, text: *const u16, count: i32) -> i32;
    fn GetTextExtentPoint32W(hdc: usize, text: *const u16, count: i32, size: *mut GdiSize) -> i32;
    fn BitBlt(
        dst: usize,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        src: usize,
        sx: i32,
        sy: i32,
        rop: u32,
    ) -> i32;
    fn GdiFlush() -> i32;
}

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetOpenFileNameW(dialog: *mut OpenFileName) -> i32;
}

const SRCCOPY: u32 = 0x00CC0020;
const TRANSPARENT: i32 = 1;
const CLEARTYPE_QUALITY: u32 = 5;
const DEFAULT_CHARSET: u32 = 1;
const SW_SHOW: i32 = 5;
const SW_MAXIMIZE: i32 = 3;
const SW_MINIMIZE: i32 = 6;
const SW_RESTORE: i32 = 9;
const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_CLOSE: u32 = 0x0010;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SIZE: u32 = 0x0005;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_DPICHANGED: u32 = 0x02E0;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_MOUSEHWHEEL: u32 = 0x020E;
const WM_KEYDOWN: u32 = 0x0100;
const WM_TIMER: u32 = 0x0113;
const WM_NCHITTEST: u32 = 0x0084;
const WM_NCPAINT: u32 = 0x0085;
const WM_NCACTIVATE: u32 = 0x0086;
const WM_NCCALCSIZE: u32 = 0x0083;
const GWLP_USERDATA: i32 = -21;
const WS_POPUP: u32 = 0x8000_0000;
const WS_THICKFRAME: u32 = 0x0004_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const IDC_ARROW: u16 = 32512;
const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
const OFN_EXPLORER: u32 = 0x0008_0000;
const HOVER_TIMER: usize = 1;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn zeroed<T>() -> T {
    // SAFETY: callers only use it for plain-old-data structs.
    unsafe { std::mem::zeroed() }
}

const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 0x0002;

/// The share text on the clipboard as Unicode (`CF_UNICODETEXT`).
fn clipboard_set(text: &str) -> Result<(), String> {
    let mut wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: a movable global block of our own bytes; the clipboard owns
    // it after SetClipboardData succeeds.
    let handle = unsafe {
        if OpenClipboard(0) == 0 {
            return Err("OpenClipboard failed".to_owned());
        }
        let result = (|| {
            if EmptyClipboard() == 0 {
                return Err("EmptyClipboard failed".to_owned());
            }
            let bytes = wide.len() * 2;
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if h == 0 {
                return Err("GlobalAlloc failed".to_owned());
            }
            let ptr = GlobalLock(h) as *mut u16;
            if ptr.is_null() {
                return Err("GlobalLock failed".to_owned());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            let _ = GlobalUnlock(h);
            if SetClipboardData(CF_UNICODETEXT, h) == 0 {
                return Err("SetClipboardData failed".to_owned());
            }
            Ok(())
        })();
        CloseClipboard();
        result
    };
    wide.clear();
    handle
}

/// The clipboard's Unicode text, trimmed of its terminator.
fn clipboard_get() -> Result<String, String> {
    // SAFETY: the clipboard is opened only for the read; the handle is
    // valid until CloseClipboard.
    unsafe {
        if OpenClipboard(0) == 0 {
            return Err("OpenClipboard failed".to_owned());
        }
        let result = (|| {
            let h = GetClipboardData(CF_UNICODETEXT);
            if h == 0 {
                return Err("no Unicode text on the clipboard".to_owned());
            }
            let ptr = GlobalLock(h) as *const u16;
            if ptr.is_null() {
                return Err("GlobalLock failed".to_owned());
            }
            let len = GlobalSize(h) / 2;
            let slice = std::slice::from_raw_parts(ptr, len);
            let end = slice.iter().position(|&c| c == 0).unwrap_or(len);
            let text = String::from_utf16_lossy(&slice[..end]);
            let _ = GlobalUnlock(h);
            Ok(text)
        })();
        CloseClipboard();
        result
    }
}

// winmm is loaded dynamically (never statically imported): the exe delay-loads
// winmm.dll for the game's mod proxy, and a new static import broke the IAT.
static TIMER_PROCS: std::sync::OnceLock<(usize, usize)> = std::sync::OnceLock::new();

fn timer_procs() -> (usize, usize) {
    *TIMER_PROCS.get_or_init(|| {
        // SAFETY: LoadLibrary/GetProcAddress on system DLLs; pointers are
        // only called while winmm stays loaded (it never unloads here).
        unsafe {
            let module = LoadLibraryW(wide("winmm.dll").as_ptr());
            if module == 0 {
                return (0, 0);
            }
            (
                GetProcAddress(module, b"timeBeginPeriod\0".as_ptr().cast()) as usize,
                GetProcAddress(module, b"timeEndPeriod\0".as_ptr().cast()) as usize,
            )
        }
    })
}

fn time_period(begin: bool) {
    let (f, g) = timer_procs();
    let f = if begin { f } else { g };
    if f != 0 {
        // SAFETY: winmm's timeBeginPeriod/timeEndPeriod, both `fn(u32) -> u32`.
        let call = unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(u32) -> u32>(f) };
        unsafe { call(1) };
    }
}

/// dwmapi's DwmSetWindowAttribute, resolved dynamically for the same reason
/// as winmm: no new static imports.
fn dwm_set_window_attribute(hwnd: usize, attribute: u32, value: u32) {
    static PROC: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let f = *PROC.get_or_init(|| unsafe {
        let module = LoadLibraryW(wide("dwmapi.dll").as_ptr());
        if module == 0 {
            return 0;
        }
        GetProcAddress(module, b"DwmSetWindowAttribute\0".as_ptr().cast()) as usize
    });
    if f == 0 {
        return;
    }
    // SAFETY: dwmapi's DwmSetWindowAttribute(HWND, DWORD, LPCVOID, DWORD);
    // `value` is a DWORD-sized preference outliving the call.
    unsafe {
        let call = std::mem::transmute::<usize, unsafe extern "system" fn(usize, u32, *const u32, u32) -> i32>(f);
        call(hwnd, attribute, &value, size_of::<u32>() as u32);
    }
}

const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWCP_ROUND: u32 = 2;
/// Win11 draws a thin border around thick-frame windows — white strips when
/// the window loses focus (e.g. the Start menu). "No color" removes it.
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;

/// dwmapi's DwmExtendFrameIntoClientArea, resolved dynamically like the rest.
/// Margins of -1 stretch the glass frame over the whole window, so DWM has no
/// non-client area left to draw a border into — not even when the window is
/// inactive (Start menu, alt-tab).
fn dwm_extend_frame(hwnd: usize) {
    static PROC: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let f = *PROC.get_or_init(|| unsafe {
        let module = LoadLibraryW(wide("dwmapi.dll").as_ptr());
        if module == 0 {
            return 0;
        }
        GetProcAddress(module, b"DwmExtendFrameIntoClientArea\0".as_ptr().cast()) as usize
    });
    if f == 0 {
        return;
    }
    #[repr(C)]
    struct Margins {
        left: i32,
        right: i32,
        top: i32,
        bottom: i32,
    }
    let m = Margins { left: -1, right: -1, top: -1, bottom: -1 };
    // SAFETY: dwmapi's DwmExtendFrameIntoClientArea(HWND, const MARGINS*).
    unsafe {
        let call = std::mem::transmute::<usize, unsafe extern "system" fn(usize, *const Margins) -> i32>(f);
        call(hwnd, &m);
    }
}

// ---------------------------------------------------------------- canvas

// The launcher's palette, the same tokens as vilauncher's dark look
// (docs/DESIGN.md): graphite ground, white-alpha fills, one pink accent.
type Rgb = (u8, u8, u8);

const GROUND: Rgb = (12, 11, 16);
// The fills and lines are white at a percent alpha (passed as `a` to the
// shape calls); the fg steps are solid colours for text.
const FILL_1: Rgb = (255, 255, 255);
const FILL_2: Rgb = (255, 255, 255);
const LINE: Rgb = (255, 255, 255);
const FG: Rgb = (244, 243, 246);
const FG2: Rgb = (171, 170, 172);
const FG3: Rgb = (137, 136, 138);
const FG4: Rgb = (88, 87, 89);
const ACCENT: Rgb = (224, 51, 138);
const ACCENT_HOVER: Rgb = (234, 69, 152);
const BLACK: Rgb = (0, 0, 0);

const HEAD_FACE: &str = "Schibsted Grotesk";
const BODY_FACE: &str = "Inter";
const MONO_FACE: &str = "Consolas";
/// For text the bundled faces cannot draw (the bundled Schibsted Grotesk
/// has no Cyrillic): GDI would show .notdef squares, so non-ASCII runs go
/// to a system face that has them.
#[allow(dead_code)]
const FALLBACK_FACE: &str = "Segoe UI";

type Font = (&'static str, u32, i32);

fn mix(a: u8, b: u8, t: f32) -> u8 {
    (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8
}

fn mixc(a: Rgb, b: Rgb, t: f32) -> Rgb {
    (mix(a.0, b.0, t), mix(a.1, b.1, t), mix(a.2, b.2, t))
}

/// A DIB section to paint on: shapes into its pixels, text with GDI.
struct Canvas {
    dc: usize,
    bitmap: usize,
    old: usize,
    bits: *mut u8,
    w: i32,
    h: i32,
    fonts: std::collections::HashMap<Font, usize>,
}

impl Canvas {
    fn new(w: i32, h: i32) -> Option<Canvas> {
        let info = BitmapInfo {
            header: BitmapInfoHeader {
                size: size_of::<BitmapInfoHeader>() as u32,
                width: w,
                height: -h,
                planes: 1,
                bit_count: 32,
                compression: 0,
                size_image: 0,
                x_pels_per_meter: 0,
                y_pels_per_meter: 0,
                clr_used: 0,
                clr_important: 0,
            },
            colors: [0],
        };
        // SAFETY: a DC and a DIB section of our own, released in `drop`.
        unsafe {
            let dc = CreateCompatibleDC(0);
            if dc == 0 {
                return None;
            }
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, 0, &mut bits, 0, 0);
            if bitmap == 0 || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            // CreateDIBSection memory is uninitialized. A known transparent
            // black base prevents random pixels and alpha artifacts on first paint.
            std::ptr::write_bytes(bits.cast::<u8>(), 0, (w as usize) * (h as usize) * 4);
            SetBkMode(dc, TRANSPARENT);
            Some(Canvas {
                dc,
                bitmap,
                old,
                bits: bits.cast(),
                w,
                h,
                fonts: std::collections::HashMap::new(),
            })
        }
    }

    fn px(&mut self) -> &mut [u8] {
        // SAFETY: the DIB section's pixels, 4 bytes each, ours while the canvas lives.
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize)
        }
    }

    fn font(&mut self, (face, px, weight): Font) -> usize {
        *self.fonts.entry((face, px, weight)).or_insert_with(|| {
            let name = wide(face);
            // SAFETY: a font of our own, deleted in `drop`.
            unsafe {
                CreateFontW(
                    -(px as i32),
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    0,
                    0,
                    CLEARTYPE_QUALITY,
                    0,
                    name.as_ptr(),
                )
            }
        })
    }

    /// The face for `text`: the asked one, or Inter when the text has
    /// characters outside ASCII (Cyrillic coverage of the bundled Inter).
    fn pick(text: &str, font: Font) -> Font {
        if text.is_ascii() || font.0 != HEAD_FACE { font } else { (BODY_FACE, font.1, font.2) }
    }

    fn width(&mut self, text: &str, font: Font) -> f32 {
        let font = Self::pick(text, font);
        let f = self.font(font);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = GdiSize::default();
        // SAFETY: our DC and font; the text and size are ours.
        unsafe {
            SelectObject(self.dc, f);
            GetTextExtentPoint32W(self.dc, wide.as_ptr(), wide.len() as i32, &mut size);
        }
        size.cx as f32
    }

    /// Text at `x` with its middle at `mid`.
    fn text(&mut self, x: f32, mid: f32, text: &str, font: Font, (r, g, b): Rgb) {
        let font = Self::pick(text, font);
        let f = self.font(font);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let top = mid - font.1 as f32 * if font.0 == BODY_FACE { 0.70 } else { 0.62 };
        // SAFETY: our DC and font; the text is ours.
        unsafe {
            SelectObject(self.dc, f);
            SetTextColor(
                self.dc,
                u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16,
            );
            TextOutW(
                self.dc,
                x.round() as i32,
                top.round() as i32,
                wide.as_ptr(),
                wide.len() as i32,
            );
        }
    }

    fn text_right(&mut self, right: f32, mid: f32, text: &str, font: Font, rgb: Rgb) {
        let w = self.width(text, font);
        self.text(right - w, mid, text, font, rgb);
    }

    /// `text` cut with "…" to fit `room`.
    fn fitted(&mut self, text: &str, font: Font, room: f32) -> String {
        if self.width(text, font) <= room {
            return text.to_owned();
        }
        let chars: Vec<char> = text.chars().collect();
        for n in (0..chars.len()).rev() {
            let cut = chars[..n].iter().collect::<String>().trim_end().to_owned() + "…";
            if self.width(&cut, font) <= room {
                return cut;
            }
        }
        String::new()
    }

    /// A uniform translucent `rgb` veil over the whole canvas — the page
    /// transition dim. A tight slice loop: the generic `rect` path costs
    /// several ms per frame at fullscreen size.
    fn veil(&mut self, (r, g, b): Rgb, a: f32) {
        if a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        for p in self.px().chunks_exact_mut(4) {
            p[0] = mix(p[0], b, a);
            p[1] = mix(p[1], g, a);
            p[2] = mix(p[2], r, a);
            p[3] = 255;
        }
    }

    /// `rgb` over pixel `(x, y)` by `a`; `_solid` is kept for call-site
    /// compatibility — every pixel of this window is fully opaque.
    fn put(px: &mut [u8], w: i32, h: i32, x: i32, y: i32, (r, g, b): Rgb, a: f32, _solid: bool) {
        if x < 0 || y < 0 || x >= w || y >= h || a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        let i = (y * w + x) as usize * 4;
        let p = &mut px[i..i + 4];
        p[0] = mix(p[0], b, a);
        p[1] = mix(p[1], g, a);
        p[2] = mix(p[2], r, a);
        // The window is opaque: with the DWM glass frame extended over it,
        // any alpha < 255 would let the desktop bleed through.
        p[3] = 255;
    }

    /// A box of `rgb`, `a` its solidity.
    #[allow(dead_code)]
    fn rect(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), rgb: Rgb, a: f32, solid: bool) {
        if a <= 0.0 {
            return;
        }
        let (w, h) = (self.w, self.h);
        let px = self.px();
        for y in (y0.floor() as i32).max(0)..(y1.ceil() as i32).min(h) {
            let cy = (y1.min(y as f32 + 1.0) - y0.max(y as f32)).clamp(0.0, 1.0);
            for x in (x0.floor() as i32).max(0)..(x1.ceil() as i32).min(w) {
                let cx = (x1.min(x as f32 + 1.0) - x0.max(x as f32)).clamp(0.0, 1.0);
                Self::put(px, w, h, x, y, rgb, a * cx * cy, solid);
            }
        }
    }

    /// A translucent `rgb` wash, `a0` at the top fading to `a1` at the bottom.
    fn scrim_v(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), rgb: Rgb, a0: f32, a1: f32) {
        if a0 <= 0.0 && a1 <= 0.0 {
            return;
        }
        let (w, h) = (self.w, self.h);
        let px = self.px();
        let span = (y1 - y0).max(1.0);
        for y in (y0.floor() as i32).max(0)..(y1.ceil() as i32).min(h) {
            let cy = (y1.min(y as f32 + 1.0) - y0.max(y as f32)).clamp(0.0, 1.0);
            for x in (x0.floor() as i32).max(0)..(x1.ceil() as i32).min(w) {
                let cx = (x1.min(x as f32 + 1.0) - x0.max(x as f32)).clamp(0.0, 1.0);
                let t = ((y as f32 + 0.5 - y0) / span).clamp(0.0, 1.0);
                Self::put(px, w, h, x, y, rgb, (a0 + (a1 - a0) * t) * cx * cy, true);
            }
        }
    }

    /// A translucent `rgb` wash, `a0` at the left fading to `a1` at the right.
    fn scrim_h(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), rgb: Rgb, a0: f32, a1: f32) {
        if a0 <= 0.0 && a1 <= 0.0 {
            return;
        }
        let (w, h) = (self.w, self.h);
        let px = self.px();
        let span = (x1 - x0).max(1.0);
        for y in (y0.floor() as i32).max(0)..(y1.ceil() as i32).min(h) {
            let cy = (y1.min(y as f32 + 1.0) - y0.max(y as f32)).clamp(0.0, 1.0);
            for x in (x0.floor() as i32).max(0)..(x1.ceil() as i32).min(w) {
                let cx = (x1.min(x as f32 + 1.0) - x0.max(x as f32)).clamp(0.0, 1.0);
                let t = ((x as f32 + 0.5 - x0) / span).clamp(0.0, 1.0);
                Self::put(px, w, h, x, y, rgb, (a0 + (a1 - a0) * t) * cx * cy, true);
            }
        }
    }

    /// Signed distance to a rounded box (negative inside).
    fn sd_round_box(px: f32, py: f32, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32) -> f32 {
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (qx, qy) = (
            (px - cx).abs() - (x1 - x0) / 2.0 + r,
            (py - cy).abs() - (y1 - y0) / 2.0 + r,
        );
        (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
    }

    /// A rounded box, `a` its solidity.
    fn round_rect(&mut self, rect: (f32, f32, f32, f32), r: f32, rgb: Rgb, a: f32) {
        self.shape(rect, rgb, a, true, |px, py| {
            Self::sd_round_box(px, py, rect, r)
        });
    }

    /// A capsule (stadium) `rgb`, `a` its solidity.
    #[allow(dead_code)]
    fn capsule(&mut self, (x, y, w, h): (f32, f32, f32, f32), rgb: Rgb, a: f32) {
        let r = h / 2.0;
        self.shape((x, y, x + w, y + h), rgb, a, true, |px, py| {
            let cx = px.clamp(x + r, x + w - r);
            ((px - cx).powi(2) + (py - (y + r)).powi(2)).sqrt() - r
        });
    }

    /// A disc `rgb`, `a` its solidity.
    fn disc(&mut self, cx: f32, cy: f32, r: f32, rgb: Rgb, a: f32) {
        self.shape((cx - r, cy - r, cx + r, cy + r), rgb, a, true, |px, py| {
            ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r
        });
    }

    /// `rgb` where `dist` (a signed distance, negative inside) is within
    /// half a pixel, `a` its solidity.
    fn shape(
        &mut self,
        (x0, y0, x1, y1): (f32, f32, f32, f32),
        rgb: Rgb,
        a: f32,
        solid: bool,
        dist: impl Fn(f32, f32) -> f32,
    ) {
        if a <= 0.0 {
            return;
        }
        let (w, h) = (self.w, self.h);
        let px = self.px();
        for y in (y0.floor() as i32 - 1).max(0)..(y1.ceil() as i32 + 1).min(h) {
            for x in (x0.floor() as i32 - 1).max(0)..(x1.ceil() as i32 + 1).min(w) {
                let cover = (0.5 - dist(x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0);
                if cover > 0.0 {
                    Self::put(px, w, h, x, y, rgb, a * cover, solid);
                }
            }
        }
    }

    /// An RGBA image (`rgba`, `iw` x `ih`) drawn at `(x, y)` `w` x `h`,
    /// scaled with bilinear filtering; pixels blended by their alpha.
    fn image(&mut self, x: f32, y: f32, w: f32, h: f32, rgba: &[u8], iw: usize, ih: usize) {
        let (cw, ch) = (self.w, self.h);
        let px = self.px();
        let tap = |sx: i32, sy: i32| -> [f32; 4] {
            let sx = sx.clamp(0, iw as i32 - 1) as usize;
            let sy = sy.clamp(0, ih as i32 - 1) as usize;
            let i = (sy * iw + sx) * 4;
            [
                f32::from(rgba[i]),
                f32::from(rgba[i + 1]),
                f32::from(rgba[i + 2]),
                f32::from(rgba[i + 3]),
            ]
        };
        for py in (y.floor() as i32).max(0)..((y + h).ceil() as i32).min(ch) {
            let fy = ((py as f32 + 0.5 - y) / h * ih as f32 - 0.5).clamp(0.0, (ih - 1) as f32);
            let y0 = fy.floor() as i32;
            let ty = fy - y0 as f32;
            for pxx in (x.floor() as i32).max(0)..((x + w).ceil() as i32).min(cw) {
                let fx = ((pxx as f32 + 0.5 - x) / w * iw as f32 - 0.5).clamp(0.0, (iw - 1) as f32);
                let x0 = fx.floor() as i32;
                let tx = fx - x0 as f32;
                let mut acc = [0.0f32; 4];
                for (wy, sy) in [(1.0 - ty, y0), (ty, y0 + 1)] {
                    for (wx, sx) in [(1.0 - tx, x0), (tx, x0 + 1)] {
                        let weight = wx * wy;
                        let p = tap(sx, sy);
                        for (sum, v) in acc.iter_mut().zip(p) {
                            *sum += v * weight;
                        }
                    }
                }
                Self::put(
                    px,
                    cw,
                    ch,
                    pxx,
                    py,
                    (
                        acc[0].round() as u8,
                        acc[1].round() as u8,
                        acc[2].round() as u8,
                    ),
                    acc[3] / 255.0,
                    true,
                );
            }
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: objects created by `new` and `font`, deselected before deletion.
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
            for &f in self.fonts.values() {
                DeleteObject(f);
            }
        }
    }
}

impl Canvas {
    /// A line segment with round caps, `wd` pixels thick.
    fn line(&mut self, (x0, y0): (f32, f32), (x1, y1): (f32, f32), wd: f32, rgb: Rgb, a: f32) {
        let r = wd / 2.0;
        let bounds = (x0.min(x1) - r, y0.min(y1) - r, x0.max(x1) + r, y0.max(y1) + r);
        self.shape(bounds, rgb, a, true, move |px, py| {
            let (dx, dy) = (x1 - x0, y1 - y0);
            let len2 = (dx * dx + dy * dy).max(1e-6);
            let t = (((px - x0) * dx + (py - y0) * dy) / len2).clamp(0.0, 1.0);
            let (qx, qy) = (x0 + dx * t, y0 + dy * t);
            ((px - qx).powi(2) + (py - qy).powi(2)).sqrt() - r
        });
    }

    /// A hairline border drawn inside a rounded box.
    fn outline(&mut self, rect: (f32, f32, f32, f32), r: f32, wd: f32, rgb: Rgb, a: f32) {
        let hw = wd / 2.0;
        self.shape(rect, rgb, a, true, move |px, py| {
            (Self::sd_round_box(px, py, rect, r) + hw).abs() - hw
        });
    }

    /// A ring segment with round caps; `sweep` = TAU gives a full ring.
    #[allow(clippy::too_many_arguments)]
    fn arc(&mut self, cx: f32, cy: f32, r: f32, wd: f32, start: f32, sweep: f32, rgb: Rgb, a: f32) {
        let hw = wd / 2.0;
        let e0 = (cx + r * start.cos(), cy + r * start.sin());
        let e1 = (cx + r * (start + sweep).cos(), cy + r * (start + sweep).sin());
        let ext = r + hw + 1.0;
        self.shape((cx - ext, cy - ext, cx + ext, cy + ext), rgb, a, true, move |px, py| {
            let (dx, dy) = (px - cx, py - cy);
            let rho = (dx * dx + dy * dy).sqrt();
            let t = (dy.atan2(dx) - start).rem_euclid(TAU);
            let body = if t <= sweep { (rho - r).abs() - hw } else { f32::MAX };
            let c0 = ((px - e0.0).powi(2) + (py - e0.1).powi(2)).sqrt() - hw;
            let c1 = ((px - e1.0).powi(2) + (py - e1.1).powi(2)).sqrt() - hw;
            body.min(c0).min(c1)
        });
    }

    /// A filled convex polygon.
    fn convex(&mut self, pts: &[(f32, f32)], rgb: Rgb, a: f32) {
        let n = pts.len();
        if n < 3 {
            return;
        }
        let area: f32 = (0..n)
            .map(|i| {
                let (p, q) = (pts[i], pts[(i + 1) % n]);
                p.0 * q.1 - q.0 * p.1
            })
            .sum();
        let s = if area >= 0.0 { 1.0 } else { -1.0 };
        let bounds = pts.iter().fold(
            (f32::MAX, f32::MAX, f32::MIN, f32::MIN),
            |m, p| (m.0.min(p.0), m.1.min(p.1), m.2.max(p.0), m.3.max(p.1)),
        );
        let pts = pts.to_vec();
        self.shape(bounds, rgb, a, true, move |px, py| {
            let mut d = f32::MIN;
            for i in 0..n {
                let (p0, p1) = (pts[i], pts[(i + 1) % n]);
                let (ex, ey) = (p1.0 - p0.0, p1.1 - p0.1);
                let len = (ex * ex + ey * ey).sqrt().max(1e-6);
                let (nx, ny) = (ey / len * s, -ex / len * s);
                d = d.max((px - p0.0) * nx + (py - p0.1) * ny);
            }
            d
        });
    }
}

/// The hero art behind the page, decoded once.
fn hero() -> Option<(Vec<u8>, usize, usize)> {
    decode(include_bytes!("../assets/hero.webp"))
}

fn decode(bytes: &[u8]) -> Option<(Vec<u8>, usize, usize)> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    Some((img.into_raw(), w, h))
}

// ---------------------------------------------------------- private fonts

struct PrivateFonts(Vec<usize>);

impl PrivateFonts {
    fn load() -> PrivateFonts {
        let files: [&[u8]; 2] = [
            include_bytes!("../assets/fonts/inter-variable.ttf").as_slice(),
            include_bytes!("../assets/fonts/schibsted-grotesk-variable.ttf").as_slice(),
        ];
        let mut handles = Vec::new();
        for bytes in files {
            let mut count = 0u32;
            // SAFETY: each byte slice is a bundled, static font resource.
            let handle = unsafe {
                AddFontMemResourceEx(
                    bytes.as_ptr().cast(),
                    bytes.len() as u32,
                    std::ptr::null_mut(),
                    &mut count,
                )
            };
            if handle != 0 {
                handles.push(handle);
            }
        }
        PrivateFonts(handles)
    }
}

impl Drop for PrivateFonts {
    fn drop(&mut self) {
        for handle in self.0.drain(..) {
            // SAFETY: the handle was returned by AddFontMemResourceEx.
            unsafe {
                RemoveFontMemResourceEx(handle);
            }
        }
    }
}

// ------------------------------------------------------------------- ui

/// A clickable thing, in client pixels, filled in while painting.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Hit {
    Browse,
    SettingPrev(usize),
    SettingNext(usize),
    ShareOut,
    ShareIn,
    ScrollThumb,
    ScrollTrack,
    Play,
    BuildTab,
    SettingsTab,
    WinMin,
    WinMax,
    Quit,
}

/// The launcher's single set of options, persisted in `launcher.ini`:
/// one selection index per row of `config::rows()`.
#[derive(Clone)]
struct Prefs {
    values: Vec<usize>,
}

fn settings_path() -> Option<PathBuf> {
    let root = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("APPDATA"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(root.join("mindfuckery").join("launcher.ini"))
}

fn game_exe_path() -> Option<PathBuf> {
    Some(settings_path()?.with_file_name("game-exe.txt"))
}

fn load_game_exe() -> Option<PathBuf> {
    let path = std::fs::read_to_string(game_exe_path()?).ok()?;
    let path = PathBuf::from(path.trim());
    path.is_file().then_some(path)
}

fn save_game_exe(path: &str) {
    let Some(file) = game_exe_path() else { return };
    let Some(parent) = file.parent() else { return };
    if std::fs::create_dir_all(parent).is_ok() {
        let _ = std::fs::write(file, path);
    }
}

fn playtime_path() -> Option<PathBuf> {
    let root = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("APPDATA"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(root.join("mindfuckery").join("playtime.txt"))
}

/// Seconds played, summed over every session.
fn playtime_secs() -> u64 {
    let Some(path) = playtime_path() else { return 0 };
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| {
            t.lines().find_map(|l| {
                l.strip_prefix("total=").and_then(|v| v.trim().parse().ok())
            })
        })
        .unwrap_or(0)
}

/// "12 ч 34 м", "3 д 05 ч", "2 нед 04 д", "15 мин", "меньше минуты".
fn format_playtime(secs: u64) -> String {
    const MIN: u64 = 60;
    const HOUR: u64 = 3600;
    const DAY: u64 = 86_400;
    const WEEK: u64 = 604_800;
    if secs < MIN {
        "меньше минуты".to_owned()
    } else if secs < HOUR {
        format!("{} мин", secs / MIN)
    } else if secs < DAY {
        format!("{} ч {:02} м", secs / HOUR, (secs % HOUR) / MIN)
    } else if secs < WEEK {
        format!("{} д {:02} ч", secs / DAY, (secs % DAY) / HOUR)
    } else {
        format!("{} нед {:02} д", secs / WEEK, (secs % WEEK) / DAY)
    }
}

/// The session's start (unix secs) while the game is alive: the heartbeat
/// rewrites `session.beat` every 30 s, so a fresh mtime means "running".
fn game_running() -> Option<u64> {
    let beat = playtime_path()?.with_file_name("session.beat");
    let age = std::fs::metadata(&beat).ok()?.modified().ok()?.elapsed().ok()?.as_secs();
    if age > 90 {
        return None;
    }
    let start = std::fs::read_to_string(&beat)
        .ok()
        .and_then(|t| t.trim().parse::<u64>().ok())
        .unwrap_or(0);
    Some(start)
}

/// Adds `secs` of played time; the game's heartbeat thread calls it, so
/// the total survives even a crash (at most one tick is lost).
pub fn playtime_add(secs: u64) {
    if secs == 0 {
        return;
    }
    let Some(path) = playtime_path() else { return };
    let Some(parent) = path.parent() else { return };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let total = playtime_secs() + secs;
    let temp = path.with_extension("tmp");
    if std::fs::write(&temp, format!("total={total}\n")).is_ok() {
        let _ = std::fs::copy(&temp, &path);
        let _ = std::fs::remove_file(temp);
    }
}

/// The live-session marker: rewritten every heartbeat tick — its mtime is
/// the last sign of life, its content the session's start (unix secs).
pub fn playtime_beat(start_unix: u64) {
    let Some(path) = playtime_path() else { return };
    let _ = std::fs::write(path.with_file_name("session.beat"), format!("{start_unix}\n"));
}

fn load_prefs() -> Prefs {
    let mut prefs = Prefs { values: vec![0; config::rows().len()] };
    let Some(path) = settings_path() else { return prefs };
    let Ok(text) = std::fs::read_to_string(path) else { return prefs };
    for line in text.lines() {
        // Only a values list of the current row count is ours; an older
        // file's shorter list would land on the wrong rows.
        if let Some(v) = line.strip_prefix("values=") {
            let parts: Vec<&str> = v.split(',').collect();
            if parts.len() == prefs.values.len() {
                for (i, raw) in parts.iter().enumerate() {
                    if let Ok(n) = raw.parse::<usize>() {
                        if n < config::rows()[i].count() {
                            prefs.values[i] = n;
                        }
                    }
                }
            }
        }
    }
    prefs
}

fn save_prefs(prefs: &Prefs) {
    let Some(path) = settings_path() else { return };
    let Some(parent) = path.parent() else { return };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let values = prefs
        .values
        .iter()
        .enumerate()
        .map(|(i, n)| (*n).min(config::rows()[i].count().saturating_sub(1)).to_string())
        .collect::<Vec<_>>()
        .join(",");
    let text = format!("version=2\nvalues={}\n", values);
    let temp = path.with_extension("tmp");
    if std::fs::write(&temp, text).is_ok() {
        // Copy-then-remove works across Windows versions where rename does
        // not replace an existing destination file.
        if std::fs::copy(&temp, &path).is_ok() {
            let _ = std::fs::remove_file(temp);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Build,
    Settings,
    /// Shown after PLAY: launch animation plus the log panel.
    Launch,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bg {
    Hero,
    Settings,
    Launch,
}

impl Bg {
    fn slot(self) -> usize {
        match self {
            Bg::Hero => 0,
            Bg::Settings => 1,
            Bg::Launch => 2,
        }
    }
}

type Art = Option<(Vec<u8>, usize, usize)>;
type Hits = Vec<(f32, f32, f32, f32, Hit)>;
type Rectf = (f32, f32, f32, f32);

/// Launch animation length, then a short hold on the "done" state.
const LAUNCH_MS: u64 = 2400;
const HOLD_MS: u64 = 450;
const LAUNCH_STEPS: [(&str, f32); 4] = [
    ("Проверка файла игры", 0.12),
    ("Применение профиля", 0.38),
    ("Подготовка окружения", 0.62),
    ("Запуск процесса", 0.86),
];
const ROW_H: f32 = 44.0;
const WM_NCMOUSEMOVE: u32 = 0x00A0;

/// The design space everything is laid out in; `k` scales it to the window.
const DW: f32 = 1280.0;
const DH: f32 = 800.0;

/// Per-frame animation state.
#[derive(Default)]
struct Fx {
    hover: Option<Hit>,
    pressed: Option<Hit>,
    /// Hover fade 0..1 per control.
    fade: HashMap<Hit, f32>,
    /// Value-change flash 1..0, keyed by the row's "next" hit.
    flash: HashMap<Hit, f32>,
    /// Console segmented control: 0 = Series X, 1 = Series S.
    seg: f32,
    /// Nav underline: 0 = build tab, 1 = settings tab.
    nav: f32,
    /// Page entrance 0..1.
    page_t: f32,
}

impl Fx {
    fn on(&self, hit: Hit) -> f32 {
        self.fade.get(&hit).copied().unwrap_or(0.0)
    }
    fn flash(&self, hit: Hit) -> f32 {
        self.flash.get(&hit).copied().unwrap_or(0.0)
    }
    fn down(&self, hit: Hit) -> bool {
        self.pressed == Some(hit)
    }
}

/// Design-space to pixel mapping.
#[derive(Clone, Copy)]
struct View {
    k: f32,
    ox: f32,
    oy: f32,
}

impl View {
    fn x(self, v: f32) -> f32 {
        self.ox + v * self.k
    }
    fn y(self, v: f32) -> f32 {
        self.oy + v * self.k
    }
    fn s(self, v: f32) -> f32 {
        v * self.k
    }
    fn rect(self, (x0, y0, x1, y1): Rectf) -> Rectf {
        (self.x(x0), self.y(y0), self.x(x1), self.y(y1))
    }
    fn shifted(self, dy: f32) -> View {
        // Whole-pixel steps: fractional offsets make ClearType re-rasterize
        // every glyph each frame, which reads as shimmer during the slide.
        View { oy: (self.oy + dy * self.k).round(), ..self }
    }
}

#[derive(Clone, Copy)]
enum Glyph {
    Left,
    Right,
}

fn font(face: &'static str, size: f32, weight: i32, k: f32, min: f32) -> Font {
    (face, (size * k).max(min) as u32, weight)
}

fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn step_toward(cur: f32, target: f32, step: f32) -> f32 {
    if (target - cur).abs() <= step {
        target
    } else if target > cur {
        cur + step
    } else {
        cur - step
    }
}

fn press_rect(v: View, fx: &Fx, hit: Hit, r: Rectf) -> Rectf {
    if fx.down(hit) {
        let i = v.s(1.5);
        (r.0 + i, r.1 + i, r.2 - i, r.3 - i)
    } else {
        r
    }
}

fn text_center(c: &mut Canvas, cx: f32, mid: f32, text: &str, font: Font, rgb: Rgb) {
    let w = c.width(text, font);
    c.text(cx - w / 2.0, mid, text, font, rgb);
}

fn draw_glyph(c: &mut Canvas, cx: f32, cy: f32, k: f32, glyph: Glyph, rgb: Rgb) {
    let wd = (1.8 * k).max(1.4);
    let s = 4.5 * k;
    let d = s * 0.55;
    match glyph {
        Glyph::Left | Glyph::Right => {
            let dir = if matches!(glyph, Glyph::Right) { 1.0 } else { -1.0 };
            let tip = (cx + dir * d, cy);
            c.line((cx - dir * d, cy - s), tip, wd, rgb, 1.0);
            c.line((cx - dir * d, cy + s), tip, wd, rgb, 1.0);
        }
    }
}

/// A row fixed by the environment or the command line: shown, not editable.
fn locked_row(c: &mut Canvas, v: View, x: f32, y: f32, w: f32, label: &str, value: &str) {
    let body = font(BODY_FACE, 14.0, 500, v.k, 10.0);
    let small = font(BODY_FACE, 13.0, 500, v.k, 9.0);
    let mid = y + ROW_H / 2.0;
    let label = c.fitted(label, body, v.s(w - 260.0));
    c.text(v.x(x + 18.0), v.y(mid), &label, body, FG2);
    let value = c.fitted(value, small, v.s(150.0));
    c.text_right(v.x(x + w - 14.0 - 28.0 - 6.0 - 28.0 - 12.0), v.y(mid), &value, small, FG3);
    let note = c.fitted("зафиксировано env", small, v.s(110.0));
    c.text_right(v.x(x + w - 14.0), v.y(mid), &note, small, FG4);
}

fn draw_check(c: &mut Canvas, cx: f32, cy: f32, s: f32, wd: f32, rgb: Rgb) {
    let a = (cx - s * 0.9, cy + s * 0.05);
    let b = (cx - s * 0.25, cy + s * 0.65);
    let d = (cx + s * 0.95, cy - s * 0.55);
    c.line(a, b, wd, rgb, 1.0);
    c.line(b, d, wd, rgb, 1.0);
}

#[allow(clippy::too_many_arguments)]
fn icon_button(
    c: &mut Canvas,
    v: View,
    fx: &Fx,
    hits: &mut Hits,
    x: f32,
    y: f32,
    size: f32,
    hit: Hit,
    glyph: Glyph,
) {
    let r = v.rect((x, y, x + size, y + size));
    let on = fx.on(hit);
    let p = press_rect(v, fx, hit, r);
    c.round_rect(p, v.s(7.0), FILL_1, 0.07 + 0.10 * on);
    c.outline(p, v.s(7.0), v.k.max(1.0), LINE, 0.10 + 0.10 * on);
    draw_glyph(c, (p.0 + p.2) / 2.0, (p.1 + p.3) / 2.0, v.k, glyph, mixc(FG3, FG, on));
    hits.push((r.0, r.1, r.2, r.3, hit));
}

#[allow(clippy::too_many_arguments)]
fn choice_row(
    c: &mut Canvas,
    v: View,
    fx: &Fx,
    hits: &mut Hits,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    value: &str,
    left: Hit,
    right: Hit,
    glyphs: (Glyph, Glyph),
) {
    let body = font(BODY_FACE, 14.0, 500, v.k, 10.0);
    let small = font(BODY_FACE, 13.0, 500, v.k, 9.0);
    let mid = y + ROW_H / 2.0;
    let flash = fx.flash(right);
    if flash > 0.0 {
        c.round_rect(v.rect((x + 5.0, mid - 11.0, x + 7.5, mid + 11.0)), v.s(1.25), ACCENT, flash);
    }
    let label = c.fitted(label, body, v.s(w - 240.0));
    c.text(v.x(x + 18.0), v.y(mid), &label, body, FG);
    let bsz = 28.0;
    let rx = x + w - 14.0 - bsz;
    let lx = rx - 6.0 - bsz;
    icon_button(c, v, fx, hits, lx, mid - bsz / 2.0, bsz, left, glyphs.0);
    icon_button(c, v, fx, hits, rx, mid - bsz / 2.0, bsz, right, glyphs.1);
    let auto = value == "По умолчанию";
    let value = c.fitted(value, small, v.s(150.0));
    let col = if auto { mixc(FG3, FG2, flash) } else { mixc(FG2, FG, flash) };
    c.text_right(v.x(lx - 12.0), v.y(mid), &value, small, col);
}

struct Launcher {
    hwnd: usize,
    exe: String,
    page: Page,
    prefs: Prefs,
    hits: Hits,
    fx: Fx,
    /// Settings-page scroll offset in design units.
    scroll: f32,
    /// Scrollbar drag: (client y at grab, scroll at grab).
    scroll_drag: Option<(f32, f32)>,
    /// A one-line note under the share buttons (export/import result).
    notice: Option<(String, Instant)>,
    /// The base view of the last paint (design↔client for the drag).
    view: View,
    timer_on: bool,
    clock: Instant,
    last_tick: Instant,
    launch_start: Option<Instant>,
    pending: Option<Launch>,
    done: Option<Option<Launch>>,
    /// One cached pixmap per background kind, so switching pages never
    /// re-renders an image.
    bg_cache: [Option<(i32, i32, Vec<u8>)>; 3],
    /// The page being dissolved out while `page_t` runs its first half.
    prev_page: Option<Page>,
    canvas: Option<Canvas>,
    hero: Art,
    settings_bg: Art,
    gta_logo: Art,
}

impl Launcher {
    fn new(default_exe: Option<PathBuf>) -> Launcher {
        let prefs = load_prefs();
        let mut launcher = Launcher {
            hwnd: 0,
            exe: default_exe
                .or_else(load_game_exe)
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            page: Page::Build,
            prefs,
            hits: Vec::new(),
            fx: Fx::default(),
            scroll: 0.0,
            scroll_drag: None,
            notice: None,
            view: View { k: 1.0, ox: 0.0, oy: 0.0 },
            timer_on: false,
            clock: Instant::now(),
            last_tick: Instant::now(),
            launch_start: None,
            pending: None,
            done: None,
            bg_cache: [None, None, None],
            prev_page: None,
            canvas: None,
            hero: hero(),
            settings_bg: decode(include_bytes!("../assets/vice-city-blurred.webp")),
            gta_logo: decode(include_bytes!("../assets/gta6-logo.png")),
        };
        launcher.sync_from_game();
        launcher
    }

    /// The console row's selection: 0 Series X, 1 Series S.
    fn console_sel(&self) -> usize {
        config::index_of("console").map_or(0, |i| self.row_choice(i))
    }

    fn series_s(&self) -> bool {
        self.console_sel() == 1
    }

    fn stream_mb(&self) -> Option<u64> {
        config::index_of("stream_budget")
            .and_then(|i| config::rows()[i].budget_mb(self.row_choice(i)))
    }

    fn card_mb(&self) -> Option<u64> {
        config::index_of("card_budget")
            .and_then(|i| config::rows()[i].budget_mb(self.row_choice(i)))
    }

    fn run(mut self) -> Option<Launch> {
        let _private_fonts = PrivateFonts::load();
        // SAFETY: registers our class once and creates a window of it; `self`
        // is handed to the window proc through lpParam / GWLP_USERDATA.
        unsafe {
            if SetProcessDpiAwarenessContext((-4isize) as usize) == 0 {
                let _ = SetProcessDPIAware();
            }
            let instance = GetModuleHandleW(std::ptr::null());
            if instance == 0 {
                return None;
            }
            let class_name = wide("mindfuckery-launcher");
            let title = wide("mindfuckery");
            let class = WndClassEx {
                size: size_of::<WndClassEx>() as u32,
                wnd_proc: wnd_proc as *const () as usize,
                instance,
                cursor: LoadCursorW(0, IDC_ARROW as *const u16),
                class_name: class_name.as_ptr(),
                ..zeroed()
            };
            RegisterClassExW(&class);
            // Centre the 1360×860 window on the primary screen.
            let (sw, sh) = (GetSystemMetrics(0), GetSystemMetrics(1));
            let (wx, wy) = ((sw - 1360) / 2, (sh - 860) / 2);
            self.hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP | WS_THICKFRAME | WS_VISIBLE,
                wx,
                wy,
                1360,
                860,
                0,
                0,
                instance,
                &self as *const Launcher as usize,
            );
            if self.hwnd == 0 {
                return None;
            }
            // Rounded window corners (Windows 11; ignored on older builds).
            dwm_set_window_attribute(self.hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
            dwm_set_window_attribute(self.hwnd, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE);
            dwm_extend_frame(self.hwnd);
            ShowWindow(self.hwnd, SW_SHOW);
            UpdateWindow(self.hwnd);
        }
        // Starts the entrance animation.
        self.kick();
        let mut message = Msg::default();
        // SAFETY: the standard message loop of this thread's window.
        unsafe {
            while GetMessageW(&mut message, 0, 0, 0) > 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        self.done.flatten()
    }

    // ------------------------------------------------------------ paint

    fn paint(&mut self, c: &mut Canvas, w: i32, h: i32) {
        self.hits.clear();
        self.background(c, w, h);
        let k = (w as f32 / DW).min(h as f32 / DH).min(1.0);
        let base = View {
            k,
            ox: (w as f32 - DW * k) / 2.0,
            oy: (h as f32 - DH * k) / 2.0,
        };
        self.view = base;
        // Dip-to-dark dissolve: with a previous page, the first half of
        // `page_t` fades it out under a veil, the second half fades the new
        // page in — no instant cut, no double exposure.
        match self.prev_page {
            Some(prev) => {
                let pt = self.fx.page_t;
                if pt < 0.5 {
                    let e = ease(pt / 0.5);
                    let v = base.shifted(-e * 10.0);
                    self.paint_page(c, v, prev);
                    self.hits.clear();
                    c.veil(GROUND, 0.95 * e);
                } else {
                    let e = ease((pt - 0.5) / 0.5);
                    let v = base.shifted((1.0 - e) * 14.0);
                    self.paint_page(c, v, self.page);
                    c.veil(GROUND, 0.95 * (1.0 - e));
                }
            }
            None => {
                let e = ease(self.fx.page_t);
                let v = base.shifted((1.0 - e) * 14.0);
                self.paint_page(c, v, self.page);
                c.veil(GROUND, 0.8 * (1.0 - e));
            }
        }
        if self.page != Page::Launch {
            self.paint_nav(c, base, w);
        }
        self.paint_caption(c, w);
    }

    fn paint_page(&mut self, c: &mut Canvas, v: View, page: Page) {
        match page {
            Page::Build => self.paint_build(c, v),
            Page::Settings => self.paint_settings(c, v),
            Page::Launch => self.paint_launch(c, v),
        }
    }

    /// Cached per (kind, size): the hero scaling and scrims are the costly part.
    /// During a page dissolve the background follows the page actually on
    /// screen — it swaps in the dark "valley" of the transition, where a cut
    /// is invisible, so no per-pixel blending is needed.
    fn background(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let shown = if self.fx.page_t < 0.5 {
            self.prev_page.unwrap_or(self.page)
        } else {
            self.page
        };
        let bg = match shown {
            Page::Build => Bg::Hero,
            Page::Settings => Bg::Settings,
            Page::Launch => Bg::Launch,
        };
        if let Some((cw, ch, pix)) = &self.bg_cache[bg.slot()] {
            if *cw == w && *ch == h {
                c.px().copy_from_slice(pix);
                return;
            }
        }
        let (wf, hf) = (w as f32, h as f32);
        let art = if bg == Bg::Settings { &self.settings_bg } else { &self.hero };
        match art {
            Some((rgba, iw, ih)) => {
                let s = (wf / *iw as f32).max(hf / *ih as f32);
                let (dw, dh) = (*iw as f32 * s, *ih as f32 * s);
                c.image((wf - dw) / 2.0, (hf - dh) / 2.0, dw, dh, rgba, *iw, *ih);
            }
            None => c.rect((0.0, 0.0, wf, hf), GROUND, 1.0, true),
        }
        match bg {
            Bg::Hero => {
                // Full-canvas washes fading to zero at the far edges, so no
                // gradient boundary is ever visible.
                c.scrim_h((0.0, 0.0, wf, hf), BLACK, 0.44, 0.0);
                c.scrim_v((0.0, 0.0, wf, hf), BLACK, 0.0, 0.48);
            }
            Bg::Settings => {
                c.rect((0.0, 0.0, wf, hf), GROUND, 0.72, true);
                c.scrim_v((0.0, 0.0, wf, hf), BLACK, 0.0, 0.3);
            }
            Bg::Launch => {
                c.rect((0.0, 0.0, wf, hf), GROUND, 0.74, true);
                c.scrim_v((0.0, 0.0, wf, hf), BLACK, 0.0, 0.4);
            }
        }
        self.bg_cache[bg.slot()] = Some((w, h, c.px().to_vec()));
    }

    /// The two tabs as rounded buttons on the right, vlauncher-style:
    /// the active one filled with the accent, the other a quiet plate.
    fn paint_nav(&mut self, c: &mut Canvas, v: View, w: i32) {
        let k = v.k;
        if self.fx.nav > 0.0 {
            c.rect((0.0, v.y(79.0), w as f32, v.y(79.0) + k.max(1.0)), LINE, 0.08 * self.fx.nav, true);
        }
        let label_font = font(HEAD_FACE, 14.0, 750, k, 10.0);
        let tabs = [(Hit::BuildTab, "СБОРКА"), (Hit::SettingsTab, "НАСТРОЙКИ")];
        let pad = v.s(20.0);
        let gap = v.s(12.0);
        let bh = v.s(38.0);
        let by = v.y(23.0);
        let widths: Vec<f32> = tabs
            .iter()
            .map(|(_, label)| c.width(label, label_font) + pad * 2.0)
            .collect();
        let total = widths[0] + gap + widths[1];
        let mut x = v.x(1252.0) - total;
        for (i, (hit, label)) in tabs.iter().enumerate() {
            let sel = if i == 0 { 1.0 - self.fx.nav } else { self.fx.nav };
            let on = self.fx.on(*hit);
            let bw = widths[i];
            let r = (x, by, x + bw, by + bh);
            let p = press_rect(v, &self.fx, *hit, r);
            let active = sel > 0.5;
            // Plain text tabs: the active one is bright, the rest dim and
            // brighten on hover. No plates, no bars.
            let col = if active { FG } else { mixc(FG3, FG2, on) };
            text_center(c, (p.0 + p.2) / 2.0, (p.1 + p.3) / 2.0, label, label_font, col);
            self.hits.push((r.0, r.1, r.2, r.3, *hit));
            x += bw + gap;
        }
    }

    /// Min / max / close buttons in the top-right corner, styled like the
    /// reference launcher's window controls (42×28, thin glyphs, red close).
    fn paint_caption(&mut self, c: &mut Canvas, w: i32) {
        const BW: f32 = 42.0;
        const BH: f32 = 28.0;
        const BY: f32 = 2.0;
        let wf = w as f32;
        let zoomed = self.hwnd != 0 && unsafe { IsZoomed(self.hwnd) } != 0;
        for (i, hit) in [Hit::WinMin, Hit::WinMax, Hit::Quit].into_iter().enumerate() {
            // Rightmost is close.
            let x0 = wf - (2 - i) as f32 * BW - BW;
            let r = (x0, BY, x0 + BW, BY + BH);
            let on = self.fx.on(hit);
            let close = hit == Hit::Quit;
            if on > 0.0 {
                let bg = if close { (196, 43, 28) } else { FILL_1 };
                c.round_rect(r, 4.0, bg, if close { 0.16 + 0.84 * on } else { 0.08 + 0.14 * on });
            }
            let (cx, cy) = ((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0);
            let col = if close && on > 0.5 { (255, 255, 255) } else { mixc(FG3, FG, on) };
            let wd = 1.2f32;
            match hit {
                Hit::WinMin => c.line((cx - 5.0, cy), (cx + 5.0, cy), wd, col, 1.0),
                Hit::WinMax => {
                    if zoomed {
                        // Restore: two overlapping squares.
                        c.outline((cx - 5.5, cy - 4.5, cx + 1.5, cy + 2.5), 1.5, wd, col, 1.0);
                        c.outline((cx - 1.5, cy - 0.5, cx + 5.5, cy + 6.5), 1.5, wd, col, 1.0);
                    } else {
                        c.outline((cx - 4.5, cy - 4.5, cx + 4.5, cy + 4.5), 1.5, wd, col, 1.0);
                    }
                }
                _ => {
                    c.line((cx - 4.0, cy - 4.0), (cx + 4.0, cy + 4.0), wd, col, 1.0);
                    c.line((cx - 4.0, cy + 4.0), (cx + 4.0, cy - 4.0), wd, col, 1.0);
                }
            }
            self.hits.push((r.0, r.1, r.2, r.3, hit));
        }
    }

    fn paint_build(&mut self, c: &mut Canvas, v: View) {
        let k = v.k;
        let small = font(BODY_FACE, 12.0, 500, k, 9.0);
        let cap = font(BODY_FACE, 11.0, 700, k, 9.0);
        let button = font(BODY_FACE, 14.0, 750, k, 10.0);
        let path_font = font(BODY_FACE, 13.0, 400, k, 9.0);
        let stat = font(BODY_FACE, 20.0, 600, k, 14.0);
        let hero_title = font(HEAD_FACE, 48.0, 800, k, 28.0);
        let valid = !self.exe.trim().is_empty() && PathBuf::from(self.exe.trim()).is_file();
        let left = 80.0f32;

        if let Some((rgba, iw, ih)) = &self.gta_logo {
            let (ix, iy) = (v.x(left).round(), v.y(336.0).round());
            c.image(ix, iy, v.s(116.0).round(), v.s(93.0).round(), rgba, *iw, *ih);
        }
        c.text(v.x(left), v.y(470.0), "MindFuckery", hero_title, FG);
        c.text(v.x(left), v.y(522.0), "ФАЙЛ ИГРЫ", cap, FG3);

        // File box with the browse button inside.
        let fr = v.rect((left, 536.0, 660.0, 590.0));
        let browse_on = self.fx.on(Hit::Browse);
        c.round_rect(fr, v.s(12.0), GROUND, 0.48);
        c.outline(fr, v.s(12.0), k.max(1.0), LINE, 0.16 + 0.10 * browse_on);
        let empty = self.exe.trim().is_empty();
        let shown = if empty { "Выбери исполняемый файл .exe" } else { self.exe.trim() };
        let shown = c.fitted(shown, path_font, v.s(390.0));
        c.text(v.x(left + 17.0), v.y(563.0), &shown, path_font, if empty { FG3 } else { FG2 });

        let br = v.rect((660.0 - 119.0, 543.0, 660.0 - 7.0, 583.0));
        let bp = press_rect(v, &self.fx, Hit::Browse, br);
        c.round_rect(bp, v.s(8.0), FILL_2, 0.08 + 0.10 * browse_on);
        text_center(c, (bp.0 + bp.2) / 2.0, (bp.1 + bp.3) / 2.0, "ОБЗОР", button, mixc(FG2, FG, browse_on));
        self.hits.push((br.0, br.1, br.2, br.3, Hit::Browse));

        // PLAY: glow on hover, press inset, play glyph.
        let pr = v.rect((left, 610.0, left + 220.0, 664.0));
        let on = if valid { self.fx.on(Hit::Play) } else { 0.0 };
        if on > 0.0 {
            for i in 1..=3 {
                let g = v.s(3.0 * i as f32 * on);
                c.round_rect((pr.0 - g, pr.1 - g, pr.2 + g, pr.3 + g), v.s(12.0) + g, ACCENT, 0.10 * on / i as f32);
            }
        }
        let pp = if valid { press_rect(v, &self.fx, Hit::Play, pr) } else { pr };
        c.round_rect(
            pp,
            v.s(12.0),
            if valid { mixc(ACCENT, ACCENT_HOVER, on) } else { ACCENT },
            if valid { 1.0 } else { 0.48 },
        );
        let label = "ЗАПУСТИТЬ";
        let tw = c.width(label, button);
        let (iw_, gap) = (v.s(11.0), v.s(10.0));
        let x0 = (pp.0 + pp.2) / 2.0 - (iw_ + gap + tw) / 2.0;
        let cy = (pp.1 + pp.3) / 2.0;
        let col = if valid { FG } else { FG2 };
        c.convex(&[(x0, cy - v.s(6.5)), (x0, cy + v.s(6.5)), (x0 + iw_, cy)], col, 1.0);
        c.text(x0 + iw_ + gap, cy, label, button, col);
        self.hits.push((pr.0, pr.1, pr.2, pr.3, Hit::Play));

        // Total playtime, right of PLAY: a soft glow (green while the game
        // runs), a pulsing status dot, the total, and — live — the session's
        // length after a hairline divider.
        const LIVE: (u8, u8, u8) = (90, 220, 140);

        let now_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let running = game_running();

        let total = format_playtime(playtime_secs());
        let session = running.map(|start| format!("в игре {}", format_playtime(now_unix.saturating_sub(start))));

        let tfont = font(BODY_FACE, 15.0, 650, k, 11.0);
        let total_w = c.width(&total, tfont);
        let session_w = session.as_deref().map_or(0.0, |s| c.width(s, tfont));

        // Layout metrics (device px).
        let pad_l = v.s(34.0); // dot + gap before the text
        let pad_r = v.s(18.0);
        let gap = v.s(12.0);
        let div_w = k.max(1.0);
        let session_block = if session.is_some() { gap + div_w + gap + session_w } else { 0.0 };

        // Anchor from the scaled origin, then add the measured width in device px.
        let origin = v.rect((322.0, 621.0, 322.0, 653.0));
        let card = (origin.0, origin.1, origin.0 + pad_l + total_w + session_block + pad_r, origin.3);
        let midy = (card.1 + card.3) / 2.0;
        let t = self.clock.elapsed().as_secs_f32();
        let tint = if running.is_some() { LIVE } else { ACCENT };

        // Soft glow: quadratic falloff reads smoother than linear.
        for i in 1..=4 {
            let f = i as f32;
            let g = v.s(3.0 * f);
            c.round_rect(
                (card.0 - g, card.1 - g, card.2 + g, card.3 + g),
                v.s(14.0) + g,
                tint,
                0.075 / (f * f),
            );
        }
        // Dark blurred plate like the game-file box, under a soft glow.
        c.round_rect(card, v.s(12.0), GROUND, 0.62);
        c.outline(card, v.s(12.0), k.max(1.0), LINE, 0.16);

        // Status dot.
        let dot_x = card.0 + v.s(20.0);
        if running.is_some() {
            // Expanding ring that fades out, then the solid core.
            let phase = (t * 0.9).fract();
            c.disc(dot_x, midy, v.s(4.0 + 6.0 * phase), LIVE, 0.35 * (1.0 - phase));
            c.disc(dot_x, midy, v.s(4.0), LIVE, 1.0);
        } else {
            c.disc(dot_x, midy, v.s(4.0), FG4, 0.8);
        }

        // Optical centre sits a couple of px above the geometric one.
        let ty = midy - v.s(2.0);
        let mut x = card.0 + pad_l;
        c.text(x, ty, &total, tfont, FG);

        if let Some(s) = &session {
            x += total_w + gap;
            c.round_rect(
                (x, card.1 + v.s(8.0), x + div_w, card.3 - v.s(8.0)),
                0.0,
                FG4,
                0.4,
            );
            x += div_w + gap;
            c.text(x, ty, s, tfont, LIVE);
        }

        let status = if empty {
            "Выбери .exe, чтобы подготовить запуск."
        } else if valid {
            "Сборка готова к запуску."
        } else {
            "Файл не найден — укажи существующий .exe."
        };
        c.disc(v.x(left + 8.0), v.y(690.0), v.s(3.0), if valid { (92, 190, 132) } else { FG3 }, 1.0);
        c.text(v.x(left + 22.0), v.y(690.0), status, small, FG2);

        c.rect((v.x(left), v.y(720.0), v.x(left + 540.0), v.y(721.0)), LINE, 0.14, true);
        let console = if self.series_s() { "Series S" } else { "Series X" };
        let mb = |o: Option<u64>| o.map(|m| format!("{m} МБ")).unwrap_or_else(|| "Авто".to_owned());
        let stats = [
            ("Консоль", console.to_owned(), left),
            ("Потоковая память", mb(self.stream_mb()), left + 190.0),
            ("Видеопамять", mb(self.card_mb()), left + 375.0),
        ];
        for (idx, (label, value, x)) in stats.into_iter().enumerate() {
            if idx > 0 {
                c.rect((v.x(x - 20.0), v.y(737.0), v.x(x - 19.0), v.y(788.0)), LINE, 0.14, true);
            }
            let value = c.fitted(&value, stat, v.s(165.0));
            c.text(v.x(x), v.y(754.0), &value, stat, FG);
            c.text(v.x(x), v.y(778.0), label, small, FG3);
        }
    }

    /// Settings page geometry in design units: the scroll viewport and
    /// the list's column.
    fn list_view() -> (f32, f32, f32, f32) {
        // (x, top, width, bottom)
        (250.0, 176.0, 780.0, 724.0)
    }

    /// Total height of the scrollable content: section headers + rows.
    fn content_height(&self) -> f32 {
        let mut h = 0.0;
        let mut section = None;
        for row in config::rows() {
            if section != Some(row.section()) {
                section = Some(row.section());
                h += 38.0;
            }
            h += ROW_H;
        }
        h
    }

    fn scroll_max(&self) -> f32 {
        let (_, top, _, bottom) = Self::list_view();
        (self.content_height() - (bottom - top)).max(0.0)
    }

    /// Scrollbar geometry in design units: (top, bottom, thumb_top, thumb_h).
    fn scroll_bar(&self) -> Option<(f32, f32, f32, f32)> {
        let max = self.scroll_max();
        if max <= 0.0 {
            return None;
        }
        let (_, top, _, bottom) = Self::list_view();
        let view_h = bottom - top;
        let thumb_h = (view_h * view_h / (view_h + max)).max(28.0);
        let thumb_top = top + (view_h - thumb_h) * (self.scroll / max);
        Some((top, bottom, thumb_top, thumb_h))
    }

    /// A click on the track pages the list away from the thumb.
    fn scroll_track_click(&mut self, y_design: f32) {
        let Some((top, bottom, thumb_top, thumb_h)) = self.scroll_bar() else { return };
        let page = (bottom - top) * 0.8;
        if y_design < thumb_top {
            self.scroll_by(-page);
        } else if y_design > thumb_top + thumb_h {
            self.scroll_by(page);
        }
    }

    fn scroll_by(&mut self, dy: f32) {
        self.scroll = (self.scroll + dy).clamp(0.0, self.scroll_max());
    }

    fn paint_settings(&mut self, c: &mut Canvas, v: View) {
        let k = v.k;
        let page_title = font(HEAD_FACE, 28.0, 700, k, 19.0);
        let small = font(BODY_FACE, 12.0, 500, k, 9.0);
        let btn = font(BODY_FACE, 13.0, 650, k, 10.0);

        c.text(v.x(120.0), v.y(112.0), "Настройки", page_title, FG);
        c.text(v.x(122.0), v.y(140.0), "Применяются при следующем запуске.", small, FG3);

        // Share buttons, top right.
        let (bx, by, bw, bh) = (896.0f32, 104.0f32, 128.0f32, 34.0f32);
        for (i, (label, hit)) in [("Копировать", Hit::ShareOut), ("Вставить", Hit::ShareIn)]
            .into_iter()
            .enumerate()
        {
            let x = bx + i as f32 * (bw + 10.0);
            let r = v.rect((x, by, x + bw, by + bh));
            let on = self.fx.on(hit);
            let p = press_rect(v, &self.fx, hit, r);
            c.round_rect(p, v.s(8.0), FILL_1, 0.06 + 0.10 * on);
            c.outline(p, v.s(8.0), k.max(1.0), LINE, 0.12 + 0.12 * on);
            text_center(c, (p.0 + p.2) / 2.0, (p.1 + p.3) / 2.0, label, btn, mixc(FG2, FG, on));
            self.hits.push((r.0, r.1, r.2, r.3, hit));
        }
        if let Some((note, at)) = &self.notice {
            if at.elapsed().as_secs() < 6 {
                let col = if note.starts_with('!') { (240, 150, 110) } else { FG3 };
                let note = c.fitted(note, small, v.s(360.0));
                c.text(v.x(bx), v.y(150.0), &note, small, col);
            }
        }

        let (lx, top, lw, bottom) = Self::list_view();
        let scroll = self.scroll.clamp(0.0, self.scroll_max());
        self.scroll = scroll;

        // Section headers and rows, culled to the viewport.
        let mut y = top - scroll;
        let mut section: Option<config::Section> = None;
        let rows = config::rows();
        let scroll_bar = self.scroll_bar();
        let (fx, hits) = (&self.fx, &mut self.hits);
        let values = &self.prefs.values;
        for (i, row) in rows.iter().enumerate() {
            if section != Some(row.section()) {
                section = Some(row.section());
                if y + 34.0 > top && y < bottom {
                    let name = match row.section() {
                        config::Section::Launch => "ЗАПУСК",
                        config::Section::Graphics => "ГРАФИКА",
                        config::Section::Untested => "КАЧЕСТВО (НЕ ПРОВЕРЕНО)",
                    };
                    let f = font(BODY_FACE, 12.0, 700, k, 9.0);
                    c.text(v.x(lx + 18.0), v.y(y + 8.0), name, f, FG3);
                    c.rect((v.x(lx + 18.0), v.y(y + 24.0), v.x(lx + lw - 18.0), v.y(y + 25.0)), LINE, 0.15, true);
                }
                y += 38.0;
            }
            if y + ROW_H <= top || y >= bottom {
                y += ROW_H;
                continue;
            }
            let sel = values.get(i).copied().unwrap_or(0);
            let value = row.display(sel);
            if row.locked() {
                locked_row(c, v, lx, y, lw, row.label(), &value);
            } else {
                choice_row(
                    c, v, fx, hits, lx, y, lw, row.label(), &value,
                    Hit::SettingPrev(i), Hit::SettingNext(i), (Glyph::Left, Glyph::Right),
                );
            }
            y += ROW_H;
        }

        // Scrollbar: its right edge under the share buttons' right edge.
        if let Some((bar_top, bar_bottom, thumb_top, thumb_h)) = scroll_bar {
            let track_x = 1024.0 - 6.0;
            let track = v.rect((track_x, bar_top, track_x + 6.0, bar_bottom));
            c.round_rect(track, v.s(3.0), FILL_1, 0.10);
            let thumb = v.rect((track_x, thumb_top, track_x + 6.0, thumb_top + thumb_h));
            let thumb_on = self.fx.on(Hit::ScrollThumb);
            c.round_rect(thumb, v.s(3.0), mixc(FG4, FG2, thumb_on), 0.35 + 0.25 * thumb_on);
            hits.push((track.0, track.1, track.2, track.3, Hit::ScrollTrack));
            hits.push((thumb.0, thumb.1, thumb.2, thumb.3, Hit::ScrollThumb));
        }
    }

    /// The launch page: the only place the log panel exists.
    fn paint_launch(&mut self, c: &mut Canvas, v: View) {
        let k = v.k;
        let page_title = font(HEAD_FACE, 28.0, 700, k, 19.0);
        let body = font(BODY_FACE, 14.0, 500, k, 10.0);
        let small = font(BODY_FACE, 12.0, 500, k, 9.0);
        let cap = font(BODY_FACE, 11.0, 700, k, 9.0);
        let mono = (MONO_FACE, (12.0 * k).max(9.0) as u32, 400);
        let t = self.clock.elapsed().as_secs_f32();
        let p = self.launch_progress();
        let e = p * p * (3.0 - 2.0 * p);
        let done = p >= 1.0;

        // Ring with a soft pulsing halo.
        let (pcx, pcy, r) = (v.x(640.0), v.y(196.0), 34.0f32);
        c.disc(pcx, pcy, v.s(r + 20.0), ACCENT, 0.05 + 0.03 * (t * 3.0).sin());
        c.arc(pcx, pcy, v.s(r), v.s(4.0), 0.0, TAU, FILL_1, 0.10);
        if done {
            c.arc(pcx, pcy, v.s(r), v.s(4.0), 0.0, TAU, ACCENT, 1.0);
            draw_check(c, pcx, pcy, v.s(11.0), (k * 2.6).max(2.0), FG);
        } else {
            c.arc(pcx, pcy, v.s(r), v.s(4.0), t * 4.2 - FRAC_PI_2, TAU * (0.25 + 0.5 * e), ACCENT, 1.0);
        }

        let console = if self.series_s() { "Series S" } else { "Series X" };
        let file = PathBuf::from(self.exe.trim())
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let sub = c.fitted(&format!("{}  ·  {}", console, file), body, v.s(520.0));
        text_center(c, v.x(640.0), v.y(296.0), if done { "Игра запущена" } else { "Запуск игры" }, page_title, FG);
        text_center(c, v.x(640.0), v.y(326.0), &sub, body, FG3);

        // Steps.
        let sx = 470.0f32;
        for (i, (label, at)) in LAUNCH_STEPS.iter().enumerate() {
            let y = 372.0 + i as f32 * 30.0;
            let state = if p >= *at {
                2
            } else if i == 0 || p >= LAUNCH_STEPS[i - 1].1 {
                1
            } else {
                0
            };
            let (icx, icy) = (v.x(sx + 10.0), v.y(y));
            match state {
                2 => {
                    c.disc(icx, icy, v.s(9.0), ACCENT, 1.0);
                    draw_check(c, icx, icy, v.s(4.0), (k * 1.7).max(1.4), FG);
                }
                1 => {
                    c.arc(icx, icy, v.s(7.0), v.s(2.0), 0.0, TAU, FILL_1, 0.12);
                    c.arc(icx, icy, v.s(7.0), v.s(2.0), t * 7.0, TAU * 0.28, ACCENT, 1.0);
                }
                _ => c.disc(icx, icy, v.s(3.0), FG4, 1.0),
            }
            c.text(v.x(sx + 32.0), v.y(y), label, body, if state == 0 { FG4 } else { FG });
        }

        // Progress bar.
        c.text_right(v.x(810.0), v.y(490.0), &format!("{}%", (e * 100.0).round() as u32), small, FG3);
        let bar = v.rect((470.0, 504.0, 810.0, 508.0));
        c.round_rect(bar, v.s(2.0), FILL_1, 0.12);
        let fill = (bar.2 - bar.0) * e;
        if fill > v.s(2.0) {
            c.round_rect((bar.0, bar.1, bar.0 + fill, bar.3), v.s(2.0), ACCENT, 1.0);
        }

        // Log panel: lines are revealed as the launch progresses.
        let panel = v.rect((340.0, 536.0, 940.0, 740.0));
        c.round_rect(panel, v.s(12.0), GROUND, 0.62);
        c.outline(panel, v.s(12.0), k.max(1.0), LINE, 0.12);
        c.text(v.x(358.0), v.y(558.0), "ЖУРНАЛ ЗАПУСКА", cap, FG3);
        let lines = log_snapshot();
        let reveal = (((p * 1.25).min(1.0)) * lines.len() as f32).ceil() as usize;
        let vis = &lines[..reveal.min(lines.len())];
        let first = vis.len().saturating_sub(8);
        for (n, line) in vis[first..].iter().enumerate() {
            let y = 584.0 + n as f32 * 17.0;
            let last = first + n + 1 == vis.len();
            let col = if line.to_ascii_lowercase().contains("error") {
                (240, 110, 110)
            } else if last {
                FG
            } else {
                FG2
            };
            let line = c.fitted(line, mono, v.s(560.0));
            c.text(v.x(358.0), v.y(y), &line, mono, col);
        }
    }

    // ------------------------------------------------------------ state

    fn launch_progress(&self) -> f32 {
        self.launch_start
            .map_or(0.0, |t| (t.elapsed().as_millis() as f32 / LAUNCH_MS as f32).clamp(0.0, 1.0))
    }

    fn hit_at(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits
            .iter()
            .rev()
            .find(|(x0, y0, x1, y1, _)| x >= *x0 && x < *x1 && y >= *y0 && y < *y1)
            .map(|h| h.4)
    }

    /// Advances every animation by the real elapsed time; true while busy.
    fn tick(&mut self) -> bool {
        let dt = self.last_tick.elapsed().as_secs_f32().min(0.1);
        self.last_tick = Instant::now();
        let mut busy = false;
        let hover = self.fx.hover;
        if let Some(h) = hover {
            self.fx.fade.entry(h).or_insert(0.0);
        }
        self.fx.fade.retain(|hit, t| {
            let target = if Some(*hit) == hover { 1.0 } else { 0.0 };
            *t = step_toward(*t, target, dt * 12.0);
            if *t != target {
                busy = true;
            }
            *t > 0.0 || target > 0.0
        });
        self.fx.flash.retain(|_, t| {
            *t = (*t - dt * 4.0).max(0.0);
            if *t > 0.0 {
                busy = true;
            }
            *t > 0.0
        });
        let seg_t = if self.series_s() { 1.0 } else { 0.0 };
        let nav_t = if self.page == Page::Settings { 1.0 } else { 0.0 };
        self.fx.seg = step_toward(self.fx.seg, seg_t, dt * 7.0);
        self.fx.nav = step_toward(self.fx.nav, nav_t, dt * 5.5);
        self.fx.page_t = step_toward(self.fx.page_t, 1.0, dt * 2.4);
        busy |= self.fx.seg != seg_t || self.fx.nav != nav_t || self.fx.page_t < 1.0;
        if self.fx.page_t >= 1.0 {
            self.prev_page = None;
        }
        if self.page == Page::Launch {
            busy = true;
            let over = self
                .launch_start
                .is_some_and(|t| t.elapsed().as_millis() as u64 >= LAUNCH_MS + HOLD_MS);
            if over {
                self.finish_launch();
                return false;
            }
        }
        busy
    }

    fn kick(&mut self) {
        if self.timer_on || self.hwnd == 0 {
            return;
        }
        // SAFETY: a timer of our own window; WM_TIMER kills it when idle.
        unsafe { SetTimer(self.hwnd, HOVER_TIMER, 8, 0) };
        self.timer_on = true;
        // 1 ms timer resolution so the 8 ms period is honoured on high-Hz panels.
        time_period(true);
    }

    fn set_page(&mut self, page: Page) {
        if self.page != page {
            self.prev_page = Some(self.page);
            self.page = page;
            self.fx.page_t = 0.0;
        }
        self.kick();
    }

    fn press(&mut self, hit: Hit) {
        match hit {
            Hit::BuildTab => self.set_page(Page::Build),
            Hit::SettingsTab => self.set_page(Page::Settings),
            Hit::Browse => self.browse(),
            Hit::SettingPrev(i) | Hit::SettingNext(i) => {
                let forward = matches!(hit, Hit::SettingNext(_));
                self.step_setting(i, forward);
                self.fx.flash.insert(Hit::SettingNext(i), 1.0);
            }
            Hit::ShareOut => self.share_out(),
            Hit::ShareIn => self.share_in(),
            Hit::ScrollTrack | Hit::ScrollThumb => {}
            Hit::WinMin => {
                // SAFETY: our own window.
                let _ = unsafe { ShowWindow(self.hwnd, SW_MINIMIZE) };
            }
            Hit::WinMax => {
                // SAFETY: our own window.
                let cmd = if unsafe { IsZoomed(self.hwnd) } != 0 { SW_RESTORE } else { SW_MAXIMIZE };
                let _ = unsafe { ShowWindow(self.hwnd, cmd) };
            }
            Hit::Quit => {
                self.done = Some(None);
                // SAFETY: closing our own window; WM_CLOSE does the same.
                unsafe { DestroyWindow(self.hwnd) };
            }
            Hit::Play => self.play(),
        }
        save_prefs(&self.prefs);
        self.kick();
        self.repaint();
    }

    /// The selection of row `index`, clamped to its values.
    fn row_choice(&self, index: usize) -> usize {
        let count = config::rows().get(index).map_or(0, |r| r.count());
        self.prefs
            .values
            .get(index)
            .copied()
            .unwrap_or(0)
            .min(count.saturating_sub(1))
    }

    fn set_row_choice(&mut self, index: usize, choice: usize) {
        let Some(row) = config::rows().get(index) else { return };
        if row.locked() {
            return;
        }
        let choice = choice.min(row.count().saturating_sub(1));
        self.prefs.values.resize(config::rows().len(), 0);
        self.prefs.values[index] = choice;
        if let Some(files) = self.game_files()
            && row.backing() != config::Backing::Heap
        {
            config::write_selection(&files, row, choice);
        }
    }

    fn step_setting(&mut self, index: usize, forward: bool) {
        let Some(row) = config::rows().get(index) else { return };
        if row.locked() {
            return;
        }
        let count = row.count();
        let cur = self.row_choice(index);
        let next = if forward { (cur + 1) % count } else { (cur + count - 1) % count };
        self.set_row_choice(index, next);
    }

    /// The title's settings files for the picked exe.
    fn game_files(&self) -> Option<config::Files> {
        config::resolve(Path::new(self.exe.trim()))
    }

    /// Loads what the game last ran with: every row of the F1 menu, the
    /// console and budgets of `menu_style.ini`, the mouse of `controls.ini`.
    fn sync_from_game(&mut self) {
        let Some(files) = self.game_files() else { return };
        let mut sels = self.prefs.values.clone();
        sels.resize(config::rows().len(), 0);
        config::sync(&files, &mut sels);
        self.prefs.values = sels;
        self.fx.seg = if self.series_s() { 1.0 } else { 0.0 };
    }

    /// Writes every row into the title's settings files, so the F1 menu
    /// and the next launch see them even without the environment.
    fn write_all(&self) {
        let Some(files) = self.game_files() else { return };
        config::write_all(&files, &self.prefs.values);
    }

    /// Exports the current settings as a share string and puts it on the
    /// clipboard.
    fn share_out(&mut self) {
        if self.exe.trim().is_empty() {
            self.notice = Some(("Сначала выбери сборку.".to_owned(), Instant::now()));
            return;
        }
        let text = config::export(&self.prefs.values);
        match clipboard_set(&text) {
            Ok(()) => self.notice = Some(("Настройки скопированы в буфер обмена.".to_owned(), Instant::now())),
            Err(e) => self.notice = Some((format!("Буфер обмена: {e}"), Instant::now())),
        }
    }

    /// Imports the share string from the clipboard; known rows apply,
    /// unknown keys and bad values are counted in the note.
    fn share_in(&mut self) {
        if self.exe.trim().is_empty() {
            self.notice = Some(("Сначала выбери сборку.".to_owned(), Instant::now()));
            return;
        }
        let text = match clipboard_get() {
            Ok(t) => t,
            Err(e) => {
                self.notice = Some((format!("Буфер обмена: {e}"), Instant::now()));
                return;
            }
        };
        let mut sels = self.prefs.values.clone();
        sels.resize(config::rows().len(), 0);
        let report = config::import(&text, &mut sels);
        self.prefs.values = sels;
        self.write_all();
        self.notice = Some((
            format!("Импорт: {} применено, {} неизвестных, {} с ошибкой.", report.applied, report.unknown, report.bad),
            Instant::now(),
        ));
    }

    fn browse(&mut self) {
        let mut file = vec![0u16; 32768];
        let filter = wide("Executables\0*.exe\0All files\0*.*\0");
        let def_ext = wide("exe");
        // SAFETY: buffers and the dialog struct of our own, alive for the call.
        let picked = unsafe {
            let mut dialog = OpenFileName {
                size: size_of::<OpenFileName>() as u32,
                owner: self.hwnd,
                filter: filter.as_ptr(),
                file: file.as_mut_ptr() as usize,
                max_file: file.len() as u32,
                flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_EXPLORER,
                def_ext: def_ext.as_ptr() as usize,
                ..zeroed()
            };
            if GetOpenFileNameW(&mut dialog) == 0 {
                return;
            }
            let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
            String::from_utf16_lossy(&file[..len])
        };
        if !picked.is_empty() {
            self.exe = picked;
            self.scroll = 0.0;
            save_game_exe(&self.exe);
            self.sync_from_game();
        }
    }

    /// PLAY: writes every row into the title's files, collects the env
    /// overrides of the rows that have one, seeds the log, switches to
    /// the launch page. The window hands the launch over after the
    /// animation (`finish_launch`).
    fn play(&mut self) {
        let exe = self.exe.trim().to_owned();
        if exe.is_empty() || !PathBuf::from(&exe).is_file() {
            return;
        }
        let sels = self.prefs.values.clone();
        let rows = config::rows();
        // The environment overrides only rows whose setting declares one;
        // a "default" selection asks for no override.
        let mut settings: Vec<(String, String)> = rows
            .iter()
            .zip(sels.iter())
            .filter_map(|(row, &sel)| row.env_pair(sel))
            .collect();
        settings.extend(components::env_pairs());
        let heap_mb = rows.iter().zip(sels.iter()).find_map(|(row, &sel)| row.heap_mb(sel));

        // The same choices go into the title's own files, so the F1 menu
        // and the next launch see them even without the environment.
        self.write_all();

        if let Ok(mut log) = LOG.lock() {
            log.clear();
        }
        let mb = |o: Option<u64>| o.map_or_else(|| "auto".to_owned(), |m| format!("{m} MB"));
        push_log(format!("[launcher] target: {exe}"));
        push_log(format!("[launcher] console: {}", if self.series_s() { "Series S" } else { "Series X" }));
        push_log(format!("[launcher] stream budget: {}", mb(self.stream_mb())));
        push_log(format!("[launcher] card budget: {}", mb(self.card_mb())));
        if let Some(heap) = heap_mb {
            push_log(format!("[launcher] shader heap: {heap} MiB"));
        }
        if settings.is_empty() {
            push_log("[env] no overrides (auto)");
        }
        for (key, value) in &settings {
            push_log(format!("[env] {key}={value}"));
        }
        push_log("[launcher] handing over to the game process");

        self.pending = Some(Launch {
            exe: PathBuf::from(&exe),
            series_s: self.series_s(),
            stream_mb: self.stream_mb(),
            card_mb: self.card_mb(),
            heap_mb,
            settings,
        });
        self.launch_start = Some(Instant::now());
        self.set_page(Page::Launch);
    }

    fn finish_launch(&mut self) {
        self.done = Some(self.pending.take());
        // SAFETY: closing our own window.
        unsafe { DestroyWindow(self.hwnd) };
    }

    fn repaint(&self) {
        if self.hwnd != 0 {
            unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 1) };
        }
    }
}

// ------------------------------------------------------------- window proc

unsafe extern "system" fn wnd_proc(hwnd: usize, msg: u32, wparam: usize, lparam: isize) -> isize {
    let mut this = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Launcher;
    if this.is_null() {
        if msg == WM_CREATE {
            let cs = lparam as *const CreateStruct;
            this = unsafe { (*cs).create_params as *mut Launcher };
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, this as isize);
        } else {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
    }
    let l = &mut *this;
    match msg {
        WM_ERASEBKGND => 1,
        WM_NCCALCSIZE => {
            // Client area covers the whole window: no frame, no border strip.
            if wparam != 0 {
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_NCPAINT => 0,
        WM_NCACTIVATE => 1,
        WM_NCHITTEST => {
            let mut pt = Point {
                x: (lparam & 0xFFFF) as i16 as i32,
                y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
            };
            // SAFETY: `pt` is ours for the call.
            unsafe { ScreenToClient(hwnd, &mut pt) };
            let (x, y) = (pt.x as f32, pt.y as f32);
            if l.hit_at(x, y).is_some() {
                return 1; // HTCLIENT: controls, caption buttons
            }
            // Invisible resize borders (the frame itself is gone).
            let mut rect = Rect::default();
            // SAFETY: our window and rect.
            unsafe { GetClientRect(hwnd, &mut rect) };
            let (w, h) = ((rect.right - rect.left) as f32, (rect.bottom - rect.top) as f32);
            const B: f32 = 7.0;
            let (left, right) = (x < B, x >= w - B);
            let (top, bottom) = (y < B, y >= h - B);
            match (top, bottom, left, right) {
                (true, _, true, _) => 13,  // HTTOPLEFT
                (true, _, _, true) => 14,  // HTTOPRIGHT
                (_, true, true, _) => 16,  // HTBOTTOMLEFT
                (_, true, _, true) => 17,  // HTBOTTOMRIGHT
                (true, _, _, _) => 12,     // HTTOP
                (_, true, _, _) => 15,     // HTBOTTOM
                (_, _, true, _) => 10,     // HTLEFT
                (_, _, _, true) => 11,     // HTRIGHT
                _ => 2,                    // HTCAPTION: drag anywhere else
            }
        }
        WM_NCMOUSEMOVE => {
            // Over the drag area no control is hovered.
            if l.fx.hover.is_some() {
                l.fx.hover = None;
                l.kick();
                l.repaint();
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_PAINT => {
            let mut paint = PaintStruct::default();
            let dc = BeginPaint(hwnd, &mut paint);
            let mut rect = Rect::default();
            GetClientRect(hwnd, &mut rect);
            let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
            if w > 0 && h > 0 {
                // The canvas (and its font cache) is reused across frames;
                // only a resize pays for a new DIB and its fonts.
                let stale = l.canvas.as_ref().is_none_or(|cv| cv.w != w || cv.h != h);
                if stale {
                    l.canvas = Canvas::new(w, h);
                }
                if let Some(mut c) = l.canvas.take() {
                    l.paint(&mut c, w, h);
                    // GDI text leaves the DIB's alpha byte undefined; the
                    // glass frame would read it as transparency.
                    for p in c.px().chunks_exact_mut(4) {
                        p[3] = 255;
                    }
                    let _ = BitBlt(dc, 0, 0, w, h, c.dc, 0, 0, SRCCOPY);
                    l.canvas = Some(c);
                }
            }
            EndPaint(hwnd, &paint);
            0
        }
        WM_DPICHANGED => {
            let suggested = &*(lparam as *const Rect);
            let _ = SetWindowPos(
                hwnd,
                0,
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                0x0014, // SWP_NOZORDER | SWP_NOACTIVATE
            );
            0
        }
        WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut MinMaxInfo);
            info.min_track_size.x = 1024;
            info.min_track_size.y = 680;
            0
        }
        WM_SIZE => {
            l.repaint();
            0
        }
        WM_MOUSEMOVE => {
            let pt = Point {
                x: (lparam & 0xFFFF) as i16 as i32,
                y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
            };
            // A scrollbar drag moves the thumb with the pointer.
            if let Some((grab_y, grab_scroll)) = l.scroll_drag {
                let dy = (pt.y as f32 - grab_y) / l.view.k.max(0.01);
                if let Some((top, bottom, _, thumb_h)) = l.scroll_bar() {
                    let travel = (bottom - top) - thumb_h;
                    if travel > 0.0 {
                        l.scroll = (grab_scroll + dy * l.scroll_max() / travel)
                            .clamp(0.0, l.scroll_max());
                    }
                }
                l.repaint();
                return 0;
            }
            let hit = l.hit_at(pt.x as f32, pt.y as f32);
            if hit != l.fx.hover {
                l.fx.hover = hit;
                l.kick();
                l.repaint();
            }
            0
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL if l.page == Page::Settings => {
            // WHEEL_DELTA is 120; one notch scrolls ~3 rows.
            let delta = (wparam >> 16) as u16 as i16 as i32;
            l.scroll_by(-delta as f32);
            l.kick();
            l.repaint();
            0
        }
        WM_TIMER if wparam == HOVER_TIMER => {
            if !l.tick() {
                // SAFETY: stops the timer `kick` started.
                unsafe { KillTimer(hwnd, HOVER_TIMER) };
                l.timer_on = false;
                time_period(false);
            }
            l.repaint();
            0
        }
        WM_LBUTTONDOWN => {
            let pt = Point {
                x: (lparam & 0xFFFF) as i16 as i32,
                y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
            };
            if let Some(hit) = l.hit_at(pt.x as f32, pt.y as f32) {
                match hit {
                    Hit::ScrollThumb => {
                        l.scroll_drag = Some((pt.y as f32, l.scroll));
                        SetCapture(hwnd);
                    }
                    Hit::ScrollTrack => {
                        let y_design = (pt.y as f32 - l.view.oy) / l.view.k.max(0.01);
                        l.scroll_track_click(y_design);
                    }
                    _ => {
                        l.fx.pressed = Some(hit);
                        SetCapture(hwnd);
                    }
                }
                l.repaint();
            }
            0
        }
        WM_LBUTTONUP => {
            ReleaseCapture();
            let pt = Point {
                x: (lparam & 0xFFFF) as i16 as i32,
                y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
            };
            if l.scroll_drag.take().is_some() {
                l.repaint();
                return 0;
            }
            if l.fx.pressed.take().is_some() {
                if let Some(hit) = l.hit_at(pt.x as f32, pt.y as f32) {
                    l.press(hit);
                } else {
                    l.repaint();
                }
            }
            0
        }
        WM_KEYDOWN => {
            if l.page == Page::Launch {
                return 0; // the launch cannot be interrupted from the keyboard
            }
            if l.page == Page::Settings {
                match wparam as u16 {
                    0x26 => l.scroll_by(-ROW_H * 1.5),      // Up
                    0x28 => l.scroll_by(ROW_H * 1.5),       // Down
                    0x21 => l.scroll_by(-500.0),            // PageUp
                    0x22 => l.scroll_by(500.0),             // PageDown
                    0x24 => l.scroll = 0.0,                 // Home
                    0x23 => l.scroll = l.scroll_max(),      // End
                    _ => {}
                }
                if matches!(wparam as u16, 0x26 | 0x28 | 0x21 | 0x22 | 0x23 | 0x24) {
                    l.kick();
                    l.repaint();
                    return 0;
                }
            }
            match wparam as u16 {
                0x0D if l.page == Page::Build => l.press(Hit::Play), // Enter
                0x1B if l.page == Page::Settings => l.press(Hit::BuildTab),
                0x1B => l.press(Hit::Quit),
                0x70 => l.press(Hit::SettingsTab), // F1
                0x71 => l.press(Hit::BuildTab),    // F2
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            // Also cancels a launch in progress: `pending` is dropped.
            l.done = Some(None);
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefs_round_trip_through_the_ini() {
        // Keep writes away from the real %LOCALAPPDATA% (shared with the
        // prefs test: the environment is process-global).
        let tmp = std::env::temp_dir().join("mf-launcher-test");
        std::fs::create_dir_all(&tmp).unwrap();
        // SAFETY: test-only; no other thread reads the environment here.
        unsafe { std::env::set_var("LOCALAPPDATA", &tmp) };
        let mut prefs = load_prefs();
        prefs.values[3] = 2;
        save_prefs(&prefs);
        let loaded = load_prefs();
        assert_eq!(loaded.values[3], 2);
        assert_eq!(loaded.values.len(), config::rows().len());
    }

    #[test]
    fn press_and_paint_every_hit() {
        // Keep prefs writes away from the real %LOCALAPPDATA%.
        let tmp = std::env::temp_dir().join("mf-launcher-test");
        std::fs::create_dir_all(&tmp).unwrap();
        // SAFETY: test-only; no other thread reads the environment here.
        unsafe { std::env::set_var("LOCALAPPDATA", &tmp) };
        let mut l = Launcher::new(None);
        let hits = [
            Hit::BuildTab, Hit::SettingsTab,
            Hit::ShareOut, Hit::ShareIn,
            Hit::ScrollTrack, Hit::ScrollThumb,
            Hit::Play, Hit::WinMin, Hit::WinMax, Hit::Quit,
        ];
        let (w, h) = (1360i32, 860i32);
        for page in [Page::Build, Page::Settings] {
            l.page = page;
            for i in 0..config::rows().len() {
                l.press(Hit::SettingPrev(i));
                l.press(Hit::SettingNext(i));
            }
            for hit in hits {
                if hit == Hit::Quit {
                    continue; // ends the session
                }
                l.press(hit);
            }
            let mut c = Canvas::new(w, h).expect("canvas");
            l.paint(&mut c, w, h);
        }

        // The animations are time-based; settle them directly for the paint.
        l.page = Page::Build;
        l.fx.page_t = 1.0;
        l.fx.seg = 1.0;
        l.fx.nav = 0.0;
        for _ in 0..50 {
            l.tick();
        }

        // The launch page paints, has no controls, and shows the log.
        push_log("[test] line");
        l.page = Page::Launch;
        l.launch_start = Some(Instant::now());
        let mut c = Canvas::new(w, h).expect("canvas");
        l.paint(&mut c, w, h);
        // The launch page has no controls; only the caption buttons remain.
        assert!(l.hits.iter().all(|h| matches!(h.4, Hit::WinMin | Hit::WinMax | Hit::Quit)));
        l.page = Page::Settings;
        l.paint(&mut c, w, h);
        assert!(!l.hits.is_empty());
    }

    #[test]
    #[ignore = "writes a picture; run with --ignored"]
    fn launcher_picture() {
        let (w, h) = (1280i32, 800i32);
        let mut l = Launcher::new(Some(PathBuf::from(r"C:\Games\Some Title\title.exe")));
        if let Some(i) = config::index_of("console") {
            l.prefs.values[i] = 1;
        }
        if let Some(i) = config::index_of("stream_budget") {
            l.prefs.values[i] = 10;
        }
        l.fx.page_t = 1.0;
        l.fx.seg = 1.0;
        let mut c = Canvas::new(w, h).expect("canvas");
        l.paint(&mut c, w, h);
        let px = c.px();
        let rgba: Vec<u8> = px
            .chunks_exact(4)
            .flat_map(|p| [p[2], p[1], p[0], p[3].max(255)])
            .collect();
        let path = std::env::var("MINDFUCKERY_LAUNCHER_SHOT")
            .unwrap_or_else(|_| "../../target/launcher.png".to_owned());
        let file = std::fs::File::create(&path).expect("png");
        let mut encoder = png::Encoder::new(file, w as u32, h as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("header");
        writer.write_image_data(&rgba).expect("pixels");
        eprintln!("wrote {path}");
    }
}
