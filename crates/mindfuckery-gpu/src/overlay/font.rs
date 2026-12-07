//! The overlay's font: JetBrains Mono Medium (`assets/`, SIL Open Font
//! License in `assets/JetBrainsMono-OFL.txt`), rasterised by fontdue into
//! a greyscale coverage mask for every character it has. What it lacks —
//! the CJK the settings' translations use — goes through Windows GDI
//! ([`rasterize_unicode`]), cached per character and size.

use std::sync::OnceLock;

/// JetBrains Mono Medium.
static JETBRAINS_MONO: &[u8] = include_bytes!("../../assets/JetBrainsMono-Medium.ttf");

fn typeface() -> Option<&'static fontdue::Font> {
    static FONT: OnceLock<Option<fontdue::Font>> = OnceLock::new();
    FONT.get_or_init(|| fontdue::Font::from_bytes(JETBRAINS_MONO, fontdue::FontSettings::default()).ok())
        .as_ref()
}

/// The `width` x `height` greyscale coverage mask (0..=255) of `c` for its
/// cell, or `None` if it cannot be made.
pub(super) fn mask(c: char, width_px: u32, height_px: u32, traditional_cjk: bool) -> Option<Vec<u8>> {
    embedded(c, width_px, height_px).or_else(|| rasterize_unicode(c, width_px, height_px, traditional_cjk))
}

/// `c` rasterised from the embedded font into a `width` x `height` mask,
/// centred in its cell; `None` for a character the font does not have.
fn embedded(c: char, width: u32, height: u32) -> Option<Vec<u8>> {
    let font = typeface()?;
    if font.lookup_glyph_index(c) == 0 {
        return None;
    }
    // The line box (ascent to descent) into the cell's height, a little
    // air around it.
    let probe = font.horizontal_line_metrics(100.0)?;
    let px = height as f32 * 100.0 / (probe.ascent - probe.descent).max(1.0) * 0.96;
    let line = font.horizontal_line_metrics(px)?;
    let (metrics, coverage) = font.rasterize(c, px);
    if coverage.is_empty() || metrics.width == 0 || metrics.height == 0 {
        return None;
    }
    // fontdue's y grows up from the baseline: the bitmap's bottom edge is
    // `ymin` above it, its top `height` higher still. The baseline sits a
    // descent's worth above the cell's bottom; the glyph is centred on the
    // advance.
    let baseline = height as f32 - line.descent.abs() - 1.0;
    let pen_x = (width as f32 - metrics.advance_width) / 2.0;
    let x0 = (pen_x + metrics.xmin as f32).round() as i32;
    let y0 = (baseline - metrics.ymin as f32 - metrics.height as f32).round() as i32;
    let mut mask = vec![0u8; (width * height) as usize];
    for cy in 0..metrics.height {
        for cx in 0..metrics.width {
            let (x, y) = (x0 + cx as i32, y0 + cy as i32);
            if x >= 0 && y >= 0 && (x as u32) < width && (y as u32) < height {
                mask[y as usize * width as usize + x as usize] = coverage[cy * metrics.width + cx];
            }
        }
    }
    Some(mask)
}

/// Rasterises a non-ASCII Unicode character into a `width_px` x `height_px`
/// greyscale coverage mask (0..=255) using Windows GDI, cached per character
/// and size. Returns `None` on non-Windows targets or if GDI setup fails.
pub(super) fn rasterize_unicode(
    c: char,
    width_px: u32,
    height_px: u32,
    traditional_cjk: bool,
) -> Option<Vec<u8>> {
    #[cfg(windows)]
    {
        windows_gdi::rasterize(c, width_px, height_px, traditional_cjk)
    }
    #[cfg(not(windows))]
    {
        let _ = (c, width_px, height_px, traditional_cjk);
        None
    }
}

#[cfg(windows)]
mod windows_gdi {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::sync::{Mutex, OnceLock};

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
    struct GdiSize {
        cx: i32,
        cy: i32,
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
        fn DeleteDC(hdc: *mut c_void) -> i32;
        fn CreateDIBSection(
            hdc: *mut c_void,
            info: *const BitmapInfo,
            usage: u32,
            bits: *mut *mut c_void,
            section: *mut c_void,
            offset: u32,
        ) -> *mut c_void;
        fn SelectObject(hdc: *mut c_void, object: *mut c_void) -> *mut c_void;
        fn DeleteObject(object: *mut c_void) -> i32;
        #[allow(clippy::too_many_arguments)]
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
        ) -> *mut c_void;
        fn SetBkMode(hdc: *mut c_void, mode: i32) -> i32;
        fn SetTextColor(hdc: *mut c_void, color: u32) -> u32;
        fn TextOutW(hdc: *mut c_void, x: i32, y: i32, text: *const u16, count: i32) -> i32;
        fn GetTextExtentPoint32W(hdc: *mut c_void, text: *const u16, count: i32, size: *mut GdiSize) -> i32;
        fn GetTextFaceW(hdc: *mut c_void, count: i32, face: *mut u16) -> i32;
        fn GdiFlush() -> i32;
    }

    const TRANSPARENT: i32 = 1;
    const ANTIALIASED_QUALITY: u32 = 4;
    const FW_NORMAL: i32 = 400;

    fn installed(families: &[&str]) -> Vec<u16> {
        let wide = |name: &str| name.encode_utf16().chain([0]).collect::<Vec<u16>>();
        // SAFETY: self-owned DC and font objects, deleted before returning.
        let found = unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return wide(families[0]);
            }
            let found = families.iter().copied().find(|family| {
                let asked = wide(family);
                let font = CreateFontW(-16, 0, 0, 0, FW_NORMAL, 0, 0, 0, 1, 0, 0, 0, 0, asked.as_ptr());
                if font.is_null() {
                    return false;
                }
                let old = SelectObject(dc, font);
                if old.is_null() {
                    DeleteObject(font);
                    return false;
                }
                let mut got = [0u16; 64];
                let len = GetTextFaceW(dc, got.len() as i32, got.as_mut_ptr());
                SelectObject(dc, old);
                DeleteObject(font);
                let len = usize::try_from(len).unwrap_or(0).min(got.len());
                let got = String::from_utf16_lossy(&got[..len]);
                got.trim_end_matches('\0').eq_ignore_ascii_case(family)
            });
            DeleteDC(dc);
            found
        };
        wide(found.unwrap_or(families[0]))
    }

    fn face_for(c: char, traditional_cjk: bool) -> &'static [u16] {
        static LATIN: OnceLock<Vec<u16>> = OnceLock::new();
        static CJK_SC: OnceLock<Vec<u16>> = OnceLock::new();
        static CJK_TC: OnceLock<Vec<u16>> = OnceLock::new();
        if mindfuckery_core::i18n::char_width(c) == 2 {
            if traditional_cjk {
                CJK_TC.get_or_init(|| installed(&["Microsoft JhengHei UI", "Microsoft JhengHei", "Microsoft YaHei UI"]))
            } else {
                CJK_SC.get_or_init(|| installed(&["Microsoft YaHei UI", "Microsoft YaHei", "SimHei"]))
            }
        } else {
            LATIN.get_or_init(|| installed(&["Consolas", "Segoe UI", "Tahoma"]))
        }
    }

    type CacheKey = (char, u32, u32, bool);

    pub(super) fn rasterize(
        c: char,
        width_px: u32,
        height_px: u32,
        traditional_cjk: bool,
    ) -> Option<Vec<u8>> {
        if width_px == 0 || height_px == 0 {
            return None;
        }
        static CACHE: OnceLock<Mutex<HashMap<CacheKey, Vec<u8>>>> = OnceLock::new();
        let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        let key = (c, width_px, height_px, traditional_cjk);
        if let Some(hit) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return Some(hit.clone());
        }

        let face = face_for(c, traditional_cjk);
        let mut utf16 = [0u16; 2];
        let units = c.encode_utf16(&mut utf16);
        let count = units.len() as i32;

        // Font height slightly below cell height so ascenders/descenders fit cleanly.
        let font_px = ((height_px as f32 * 0.88).round() as i32).max(8);

        let info = BitmapInfo {
            header: BitmapInfoHeader {
                size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                width: width_px as i32,
                height: -(height_px as i32),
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

        let mut alpha = Vec::new();
        // SAFETY: DC, DIB section, and font are owned by this call and released before return.
        let ok = unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let mut bits_ptr: *mut c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(dc, &info, 0, &mut bits_ptr, std::ptr::null_mut(), 0);
            if bmp.is_null() || bits_ptr.is_null() {
                if !bmp.is_null() {
                    DeleteObject(bmp);
                }
                DeleteDC(dc);
                return None;
            }
            let old_bmp = SelectObject(dc, bmp);
            let font = CreateFontW(-font_px, 0, 0, 0, FW_NORMAL, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY, 0, face.as_ptr());
            if font.is_null() {
                SelectObject(dc, old_bmp);
                DeleteObject(bmp);
                DeleteDC(dc);
                return None;
            }
            let old_font = SelectObject(dc, font);

            let total = (width_px * height_px) as usize;
            std::ptr::write_bytes(bits_ptr.cast::<u32>(), 0, total);
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, 0x00FF_FFFF);

            let mut extent = GdiSize { cx: 0, cy: 0 };
            GetTextExtentPoint32W(dc, units.as_ptr(), count, &mut extent);
            let x = ((width_px as i32 - extent.cx) / 2).max(0);
            let y = ((height_px as i32 - extent.cy) / 2).max(0);
            TextOutW(dc, x, y, units.as_ptr(), count);
            GdiFlush();

            let raw = std::slice::from_raw_parts(bits_ptr.cast::<u32>(), total);
            alpha.reserve(total);
            for &pixel in raw {
                let r = (pixel >> 16) & 0xFF;
                let g = (pixel >> 8) & 0xFF;
                let b = pixel & 0xFF;
                let lum = ((r + 2 * g + b) / 4) as u8;
                alpha.push(lum);
            }

            SelectObject(dc, old_font);
            DeleteObject(font);
            SelectObject(dc, old_bmp);
            DeleteObject(bmp);
            DeleteDC(dc);
            true
        };

        if !ok {
            return None;
        }
        cache.lock().unwrap_or_else(|e| e.into_inner()).insert(key, alpha.clone());
        Some(alpha)
    }
}
