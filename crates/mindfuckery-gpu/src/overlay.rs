//! Panels of text the layer draws over the frame it presents: the settings
//! menu (`mindfuckery_hle::settings`) in the middle, the performance panel
//! ([`perf`]) in the top left corner, and the pipelines' progress
//! (`crate::pipeline`) in the middle of the top, each shown and hidden on
//! its own.
//! Drawn on the host side, at the output size, after the title's frame is
//! copied into the swap chain's buffer.
//!
//! A panel is opaque. It is drawn into pixels on the processor once per
//! change of its content, into an upload buffer of its own, and each
//! present while it shows copies that buffer into the back buffer
//! (`CopyTextureRegion`), on either path a picture reaches the swap chain
//! by (`Host::present`, and frame generation's own presents). With none
//! shown, the present reads one flag and nothing else is done; nothing runs
//! on the recording threads.

mod font;
pub mod perf;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The colour of a span of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Heading,
    Text,
    Dim,
    /// A value as it stands.
    Value,
    /// A value fixed elsewhere (by the environment).
    Fixed,
    /// "Takes effect at once".
    Now,
    /// "Takes effect at the next start".
    Later,
    /// A colour of its own (the performance panel's memory pools).
    Rgb([u8; 3]),
}

/// The background a row of text stands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    Plain,
    /// The panel's title row.
    Title,
    /// The row the cursor is on.
    Selected,
}

/// Text at a column of the panel's grid.
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub column: u16,
    pub text: String,
    pub tone: Tone,
    /// The glyphs' size in half units: 2 is the row's own, 4 twice it (3:
    /// one and a half times). Only a head row honours it, on its baseline.
    pub scale: u8,
}

impl Span {
    /// A span starting at `column`.
    pub fn at(column: u16, text: impl Into<String>, tone: Tone) -> Span {
        Span { column, text: text.into(), tone, scale: 2 }
    }

    /// A span that ends at the panel's right edge.
    pub fn right(columns: u16, text: impl Into<String>, tone: Tone) -> Span {
        let text = text.into();
        Self::at(columns.saturating_sub(mindfuckery_core::i18n::display_width(&text) as u16), text, tone)
    }

    /// A [`Span::right`] at `size2` (half units, as [`Span::scale`]) on a
    /// head row's baseline.
    pub fn right_sized(columns: u16, text: impl Into<String>, tone: Tone, size2: u8) -> Span {
        let text = text.into();
        let half = mindfuckery_core::i18n::display_width(&text) as u32 * u32::from(size2);
        Self::at(columns.saturating_sub(((half + 1) / 2) as u16), text, tone).sized(size2)
    }

    /// This span drawn at twice the size on a head row's baseline.
    pub fn big(mut self) -> Span {
        self.scale = 4;
        self
    }

    /// This span at `size2` (half units, as [`Span::scale`]) on a head
    /// row's baseline.
    pub fn sized(mut self, size2: u8) -> Span {
        self.scale = size2;
        self
    }
}

/// One bar of a [`Row::Bars`] graph: its height (255 the row's) and colour.
/// Bars stand on a baseline, the newest against the right margin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    pub tall: u8,
    pub tone: Tone,
}

/// A part of a [`Meter`]: its length in 65,535ths of the track, and its
/// colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeterPart {
    pub share: u16,
    pub color: [u8; 3],
}

/// A thin bar across a row, `thick` pixels high before scaling, a pixel
/// below the row's top: a dim track, the parts laid on it from the left
/// (each's length in 65,535ths of the track, and its colour), and a light
/// mark across the row's height at `mark` (the same scale). The row is
/// three pixels higher than the bar.
#[derive(Debug, Clone, PartialEq)]
pub struct Meter {
    pub parts: Vec<MeterPart>,
    pub mark: Option<u16>,
    pub thick: u8,
}

/// One row of a panel.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    /// A line of text spans on `band`'s background. `head` makes the row
    /// two lines tall and draws its first span at twice the size (each of
    /// its characters takes two columns); the other spans stand on its
    /// baseline.
    Line { band: Band, head: bool, spans: Vec<Span> },
    /// A thin row with a line across.
    Rule,
    /// A bar graph across a two-line row, oldest bar first, the newest
    /// against the right margin: each bar's height and colour.
    Bars { bars: Vec<Bar> },
    /// A meter row ([`Meter`]).
    Meter(Meter),
}

impl Row {
    /// A line of text on `band`.
    pub fn line(band: Band, spans: Vec<Span>) -> Row {
        Row::Line { band, head: false, spans }
    }

    /// A two-line headline row: its first span at twice the size.
    pub fn head(spans: Vec<Span>) -> Row {
        Row::Line { band: Band::Plain, head: true, spans }
    }

    /// A label at the left and its value at the right.
    pub fn kv(columns: u16, label: &str, value: impl Into<String>, tone: Tone) -> Row {
        Row::line(Band::Plain, vec![Span::at(0, label, Tone::Dim), Span::right(columns, value, tone)])
    }

    /// A bar graph row.
    pub fn bars(bars: Vec<Bar>) -> Row {
        Row::Bars { bars }
    }

    /// A meter row.
    pub fn meter(meter: Meter) -> Row {
        Row::Meter(meter)
    }

    /// A rule row.
    pub fn rule() -> Row {
        Row::Rule
    }
}

/// A panel: rows of spans on a grid `columns` characters wide (what is
/// past the edge is cut).
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub columns: u16,
    pub rows: Vec<Row>,
}

/// A place a panel is drawn at, each with a panel of its own: the middle
/// of the output (the menu's, [`show`]), its top left corner
/// ([`show_in_corner`]) and the middle of its top ([`show_at_top`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Middle = 0,
    Corner = 1,
    Top = 2,
}

const PLACES: [Place; 3] = [Place::Middle, Place::Corner, Place::Top];

/// A place's panel: whether it shows, and the panel with its number (one
/// more at each show, over all places).
struct Slot {
    shown: AtomicBool,
    panel: Mutex<Option<(u64, Content)>>,
}

/// Paints a picture for an output `width` x `height`: its size and its
/// pixels (RGBA in display values, rows top to bottom; the alpha is how
/// solid each pixel is over the frame), or none if it does not fit.
pub type Painter = std::sync::Arc<dyn Fn(u32, u32) -> Option<(u32, u32, Vec<[u8; 4]>)> + Send + Sync>;

/// What a place shows: a panel of text, or a picture painted by its owner.
/// The panel is shared so that taking it for a redraw is a count, not a
/// copy of every row.
#[derive(Clone)]
enum Content {
    Panel(Arc<Panel>),
    Painted(Painter),
}

static SLOTS: [Slot; 3] = [const { Slot { shown: AtomicBool::new(false), panel: Mutex::new(None) } }; 3];
/// Whether any panel shows: the one thing the present reads while none does.
static SHOWN: AtomicBool = AtomicBool::new(false);
/// Held while a place's flag and [`SHOWN`] change together, so that one
/// place hiding does not clear [`SHOWN`] while the other is being shown.
static CHANGING: Mutex<()> = Mutex::new(());
static NUMBER: AtomicU64 = AtomicU64::new(0);

fn put(place: Place, panel: Panel) {
    put_content(place, Content::Panel(Arc::new(panel)));
}

fn put_content(place: Place, panel: Content) {
    let slot = &SLOTS[place as usize];
    let number = NUMBER.fetch_add(1, Ordering::Relaxed) + 1;
    *slot.panel.lock().unwrap_or_else(|e| e.into_inner()) = Some((number, panel));
    let _changing = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
    slot.shown.store(true, Ordering::Release);
    SHOWN.store(true, Ordering::Release);
}

fn take_away(place: Place) {
    let _changing = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
    SLOTS[place as usize].shown.store(false, Ordering::Release);
    SHOWN.store(SLOTS.iter().any(|s| s.shown.load(Ordering::Acquire)), Ordering::Release);
}

/// Shows `panel` in the middle from the next present on, in place of the
/// one shown there.
pub fn show(panel: Panel) {
    put(Place::Middle, panel);
}

/// Shows in the middle, from the next present on, the picture `painter`
/// paints for the output (called again on each show and output change).
pub fn show_painted(painter: Painter) {
    put_content(Place::Middle, Content::Painted(painter));
}

/// Shows no panel in the middle from the next present on.
pub fn hide() {
    take_away(Place::Middle);
}

/// Shows `panel` in the top left corner from the next present on, in place
/// of the one shown there.
pub(crate) fn show_in_corner(panel: Panel) {
    put(Place::Corner, panel);
}

/// Shows no panel in the corner from the next present on.
pub(crate) fn hide_corner() {
    take_away(Place::Corner);
}

/// Shows `panel` in the middle of the top from the next present on, in
/// place of the one shown there.
pub(crate) fn show_at_top(panel: Panel) {
    put(Place::Top, panel);
}

/// Shows no panel at the top from the next present on.
pub(crate) fn hide_top() {
    take_away(Place::Top);
}

/// Whether a panel is to be drawn.
pub(crate) fn shown() -> bool {
    SHOWN.load(Ordering::Acquire)
}

/// A cell of the grid before scaling: the smoothed glyph (10 x 18) and a
/// pixel of space on either side and below it.
pub(crate) const CELL_W: u32 = 13;
const GLYPH_H: u32 = 24;
/// Rows' heights before scaling, and the panel's margin.
const ROW_H: u32 = 30;
const TITLE_H: u32 = 34;
const RULE_H: u32 = 12;
const MARGIN: u32 = 20;

/// How a panel is drawn: the scale of its pixels, and its spacing before
/// scaling.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Look {
    /// Pixels of the picture for one before scaling; need not be whole.
    scale: f32,
    /// Around the rows, and between the panel's sides and its text.
    margin: u32,
    /// A plain row's height.
    row: u32,
    /// A line around the panel.
    border: bool,
}

impl Look {
    /// The settings menu's, at a whole scale.
    fn menu(scale: u32) -> Look {
        Look { scale: scale as f32, margin: MARGIN, row: ROW_H, border: true }
    }

    /// The corner panel's: closer set, with no line around it.
    fn corner(scale: f32) -> Look {
        Look { scale, margin: 12, row: 30, border: false }
    }

    /// A length before scaling, in the picture's pixels.
    fn px(&self, v: u32) -> u32 {
        (v as f32 * self.scale).round() as u32
    }
}

const BACKGROUND: [u8; 3] = [15, 21, 17];
const BORDER: [u8; 3] = [66, 88, 74];
const TITLE_BAND: [u8; 3] = [26, 36, 30];
const SELECTED_BAND: [u8; 3] = [42, 68, 52];
const RULE: [u8; 3] = [56, 68, 58];
const MARK: [u8; 3] = [238, 241, 246];

fn tone(tone: Tone) -> [u8; 3] {
    match tone {
        Tone::Heading => [238, 241, 246],
        Tone::Text => [216, 222, 220],
        Tone::Dim => [128, 140, 136],
        Tone::Value => [130, 255, 150],
        Tone::Fixed => [228, 182, 100],
        Tone::Now => [132, 204, 148],
        Tone::Later => [212, 170, 112],
        Tone::Rgb(colour) => colour,
    }
}

fn row_height(row: &Row, look: &Look) -> u32 {
    match row {
        Row::Line { band: Band::Title, .. } => TITLE_H,
        Row::Line { head: true, .. } | Row::Bars { .. } => 2 * look.row,
        Row::Line { .. } => look.row,
        Row::Rule => RULE_H,
        Row::Meter(m) => u32::from(m.thick) + 3,
    }
}

/// Where the first row starts before scaling: a title row against the
/// border, any other a margin below it.
fn top(panel: &Panel, look: &Look) -> u32 {
    if matches!(panel.rows.first(), Some(Row::Line { band: Band::Title, .. })) { 1 } else { look.margin }
}

/// The panel's size in pixels before scaling.
fn size(panel: &Panel, look: &Look) -> (u32, u32) {
    let width = 2 * look.margin + u32::from(panel.columns) * CELL_W;
    let height = top(panel, look) + look.margin + panel.rows.iter().map(|r| row_height(r, look)).sum::<u32>();
    (width, height)
}

/// The largest whole scale at which the menu's panel fits the output, from
/// one for each 1080 rows of it; 0 if it does not fit at 1.
fn scale(panel: &Panel, width: u32, height: u32) -> u32 {
    let (w, h) = size(panel, &Look::menu(1));
    let mut s = (height / 1080).max(1);
    while s > 0 && (w * s > width || h * s > height) {
        s -= 1;
    }
    s
}

/// A panel drawn: `width` x `height` pixels, RGB, rows top to bottom.
pub(crate) struct Picture {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixels: Vec<[u8; 3]>,
    /// A painted picture's own pixels with their alpha: blended over the
    /// frame where the pass for it can be made (`blend`).
    pub(crate) rgba: Option<Vec<[u8; 4]>>,
}

/// Draws `panel` as `look` has it. An edge is its place before scaling
/// times the look's scale, rounded to a pixel. A glyph's pixels are laid
/// over the picture by how much of each of the picture's they cover, so
/// text keeps its shape at a scale that is not whole; at a whole scale
/// every pixel is covered wholly or not at all.
/// Signed distance to a rounded box (negative inside), in pixels.
fn sd_round(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (qx, qy) = ((px - cx).abs() - (x1 - x0) / 2.0 + r, (py - cy).abs() - (y1 - y0) / 2.0 + r);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

fn raster(panel: &Panel, look: Look) -> Picture {
    let (w, h) = size(panel, &look);
    let px = |v: u32| look.px(v);
    let (width, height) = (px(w).max(1), px(h).max(1));
    let one = px(1).max(1);
    let mut pixels = vec![BACKGROUND; (width * height) as usize];
    // Macros, not closures: several draws are live at once and each borrows
    // `pixels` only for the statement it expands to.
    macro_rules! fill {
        ($x0:expr, $y0:expr, $x1:expr, $y1:expr, $colour:expr) => {{
            let (fx0, fx1) = ($x0.min(width), $x1.min(width));
            for fy in $y0..$y1.min(height) {
                let row = (fy * width) as usize;
                if fx0 < fx1 {
                    pixels[row + fx0 as usize..row + fx1 as usize].fill($colour);
                }
            }
        }};
    }
    // A rounded box of `colour`, edge pixels covered partly.
    macro_rules! fill_rr {
        ($x0:expr, $y0:expr, $x1:expr, $y1:expr, $r:expr, $colour:expr) => {{
            let (fx0, fy0) = ($x0.min(width), $y0.min(height));
            let (fx1, fy1) = ($x1.min(width), $y1.min(height));
            for fy in fy0..fy1 {
                for fx in fx0..fx1 {
                    let a = (0.5
                        - sd_round(
                            fx as f32 + 0.5,
                            fy as f32 + 0.5,
                            fx0 as f32,
                            fy0 as f32,
                            fx1 as f32,
                            fy1 as f32,
                            $r,
                        ))
                    .clamp(0.0, 1.0);
                    if a > 0.0 {
                        let i = (fy * width + fx) as usize;
                        for n in 0..3 {
                            pixels[i][n] = (f32::from(pixels[i][n])
                                + (f32::from($colour[n]) - f32::from(pixels[i][n])) * a)
                                .round() as u8;
                        }
                    }
                }
            }
        }};
    }
    if look.border {
        fill!(0, 0, width, one, BORDER);
        fill!(0, height - one, width, height, BORDER);
        fill!(0, 0, one, height, BORDER);
        fill!(width - one, 0, width, height, BORDER);
    }
    let mut y = top(panel, &look);
    // Text, drawn once the bands are down: column, top before scaling, the
    // glyphs' size in half units (2 the row's, up to 4 on a head row), text,
    // colour.
    let mut texts: Vec<(u32, u32, u32, &str, [u8; 3])> = Vec::new();
    for row in &panel.rows {
        let rh = row_height(row, &look);
        let (y0, y1) = (px(y), px(y + rh));
        match row {
            Row::Line { band, head, spans } => {
                match band {
                    Band::Title => fill!(one, y0, width - one, y1, TITLE_BAND),
                    Band::Selected => {
                        fill!(px(look.margin / 2), y0, width - px(look.margin / 2), y1, SELECTED_BAND)
                    }
                    Band::Plain => {}
                }
                // Glyphs sit in the middle of their row. In a head row the first
                // span's are twice the size; the others share its baseline — a
                // glyph's is 14 of its 18 rows down, so a size2 span's top is
                // its baseline's offset less its own under the big one's.
                let first = y + rh.saturating_sub(GLYPH_H * if *head { 2 } else { 1 }) / 2;
                for (n, span) in spans.iter().enumerate() {
                    let (size2, at) = match (*head, n) {
                        (true, 0) => (4, first),
                        (true, _) => (
                            u32::from(span.scale),
                            first
                                .saturating_add(GLYPH_H * 14 / 9)
                                .saturating_sub(GLYPH_H * 7 * u32::from(span.scale) / 18),
                        ),
                        (false, _) => (2, first),
                    };
                    texts.push((u32::from(span.column), at, size2, span.text.as_str(), tone(span.tone)));
                }
            }
            Row::Rule => {
                let line = px(y + rh / 2);
                fill!(px(look.margin), line, width - px(look.margin), line + one, RULE);
            }
            Row::Bars { bars } => {
                // A baseline, and the bars standing on it in slots of three
                // (two of bar, one of gap) before scaling.
                let (left, right) = (look.margin, w - look.margin);
                let base = y + rh - 1;
                fill!(px(left), px(base), px(right), y1, RULE);
                let shown = bars.len().min(((right - left) / 3) as usize);
                let mut x = right - shown as u32 * 3;
                for bar in &bars[bars.len() - shown..] {
                    let tall = (u32::from(bar.tall) * (rh - 2) / 255).max(u32::from(bar.tall > 0));
                    fill!(px(x), px(base - tall), px(x + 2), px(base), tone(bar.tone));
                    x += 3;
                }
            }
            Row::Meter(m) => {
                let (left, right) = (px(look.margin), px(w - look.margin));
                let (top, bottom) = (px(y + 1), px(y + 1 + u32::from(m.thick)));
                let bottom = bottom.max(top + 1);
                // Stadium ends: half the bar's height rounds the track, and
                // the parts are clipped to the filled extent's own rounded
                // box, so the fill's outer ends curve while the joints
                // between parts stay square.
                let rad = ((bottom - top) / 2).max(1) as f32;
                fill_rr!(left, top, right, bottom, rad, RULE);
                let along = |at: u64| left + (at * u64::from(right - left) / u64::from(u16::MAX)) as u32;
                let total: u64 = m.parts.iter().map(|p| u64::from(p.share)).sum::<u64>().min(u64::from(u16::MAX));
                let shape_right = along(total);
                let mut at = 0u64;
                for part in &m.parts {
                    let next = (at + u64::from(part.share)).min(u64::from(u16::MAX));
                    let (xa, xb) = (along(at), along(next).min(right));
                    for yy in top..bottom {
                        for xx in xa..xb {
                            let a = (0.5
                                - sd_round(
                                    xx as f32 + 0.5,
                                    yy as f32 + 0.5,
                                    left as f32,
                                    top as f32,
                                    shape_right as f32,
                                    bottom as f32,
                                    rad,
                                ))
                            .clamp(0.0, 1.0);
                            if a > 0.0 {
                                let i = (yy * width + xx) as usize;
                                for n in 0..3 {
                                    pixels[i][n] = (f32::from(pixels[i][n])
                                        + (f32::from(part.color[n]) - f32::from(pixels[i][n])) * a)
                                        .round() as u8;
                                }
                            }
                        }
                    }
                    at = next;
                }
                if let Some(mark) = m.mark {
                    let x = along(u64::from(mark)).min(right - one);
                    fill!(x, y0, x + one, y1, MARK);
                }
            }
        }
        y += rh;
    }
    let is_zh_tw = mindfuckery_core::i18n::language() == "zh-TW";
    for (column, top, size2, text, colour) in texts {
        // The advance is in half columns, so a 1.5x span lands between grid
        // lines; the glyph's box is its advance in pixels. Letters sit a
        // touch closer than the mono grid: each advance gives back TRACK
        // half columns (the cells themselves are unchanged, so nothing
        // clips); spaces keep their full width.
        const TRACK: f32 = 0.25;
        let mut col = column as f32 * 2.0;
        let limit = u32::from(panel.columns) as f32 * 2.0;
        for c in text.chars() {
            let cw = mindfuckery_core::i18n::char_width(c) as u32 * size2;
            if col + cw as f32 > limit {
                break;
            }
            if c == ' ' {
                col += cw as f32;
                continue;
            }
            let left = look.margin as f32 + col * CELL_W as f32 / 2.0;
            let (x0, y0) = (((left * look.scale).round() as u32).min(width), px(top));
            let cell_w_px = px(cw * CELL_W / 2).max(1);
            let cell_h_px = px(GLYPH_H * size2 / 2).max(1);
            if let Some(mask) = font::mask(c, cell_w_px, cell_h_px, is_zh_tw) {
                let x1 = (x0 + cell_w_px).min(width);
                let y1 = (y0 + cell_h_px).min(height);
                for y in y0..y1 {
                    let my = (y - y0) as usize;
                    for x in x0..x1 {
                        let mx = (x - x0) as usize;
                        let alpha = mask[my * cell_w_px as usize + mx];
                        if alpha > 0 {
                            let cover = f32::from(alpha) / 255.0;
                            let at = (y * width + x) as usize;
                            let under = pixels[at];
                            pixels[at] = std::array::from_fn(|n| {
                                (f32::from(under[n]) + (f32::from(colour[n]) - f32::from(under[n])) * cover).round()
                                    as u8
                            });
                        }
                    }
                }
            }
            col += cw as f32 - TRACK;
        }
    }
    // The corner panels' corners are see-through: the picture carries the
    // rounded box's coverage as alpha for the blend pass (without it the
    // solid copy keeps square corners).
    let rgba = (!look.border).then(|| {
        let rad = (height as f32 * 0.06).clamp(6.0, 14.0);
        pixels
            .iter()
            .enumerate()
            .map(|(i, &[r, g, b])| {
                let (x, y) = (i as u32 % width, i as u32 / width);
                let cover = (0.5
                    - sd_round(
                        x as f32 + 0.5,
                        y as f32 + 0.5,
                        0.5,
                        0.5,
                        width as f32 - 0.5,
                        height as f32 - 0.5,
                        rad,
                    ))
                .clamp(0.0, 1.0);
                [r, g, b, (cover * 255.0).round() as u8]
            })
            .collect()
    });
    Picture {
        width,
        height,
        pixels,
        rgba,
    }
}

/// How a back buffer's texel is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Texel {
    Rgba8,
    Bgra8,
    Rgb10a2,
    /// Four half floats; the colours are made linear.
    Rgba16f,
}

impl Texel {
    pub(crate) fn bytes(self) -> usize {
        if self == Texel::Rgba16f { 8 } else { 4 }
    }
}

/// An f32 in [0, 1] as an IEEE half (normal values and zero only).
fn half(v: f32) -> u16 {
    if v <= 0.0 {
        return 0;
    }
    let bits = v.to_bits();
    let exp = ((bits >> 23) & 0xFF) as i32 - 127 + 15;
    if exp <= 0 {
        return 0;
    }
    ((exp as u16) << 10) | ((bits >> 13) & 0x3FF) as u16
}

/// Writes `picture` into `to`, rows `pitch` bytes apart, as `texel`s.
/// The colours are display values: stored as they are in the eight- and
/// ten-bit formats (which the title's frame fills with display values),
/// made linear for the float one.
///
/// # Safety
/// `to` must be writable for `pitch * picture.height` bytes, and `pitch`
/// at least `picture.width * texel.bytes()`.
pub(crate) unsafe fn encode(picture: &Picture, texel: Texel, to: *mut u8, pitch: usize) {
    let linear = |v: u8| {
        let c = f32::from(v) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    for y in 0..picture.height as usize {
        let row = &picture.pixels[y * picture.width as usize..(y + 1) * picture.width as usize];
        // SAFETY: inside the caller's rows.
        let out = unsafe { to.add(y * pitch) };
        for (x, &[r, g, b]) in row.iter().enumerate() {
            // SAFETY: as above; `x` is below the width.
            unsafe {
                match texel {
                    Texel::Rgba8 => out
                        .add(4 * x)
                        .cast::<[u8; 4]>()
                        .write_unaligned([r, g, b, 255]),
                    Texel::Bgra8 => out
                        .add(4 * x)
                        .cast::<[u8; 4]>()
                        .write_unaligned([b, g, r, 255]),
                    Texel::Rgb10a2 => {
                        let ten = |v: u8| u32::from(v) * 1023 / 255;
                        let v = ten(r) | ten(g) << 10 | ten(b) << 20 | 3 << 30;
                        out.add(4 * x).cast::<u32>().write_unaligned(v);
                    }
                    Texel::Rgba16f => {
                        let v = [half(linear(r)), half(linear(g)), half(linear(b)), half(1.0)];
                        out.add(8 * x).cast::<[u16; 4]>().write_unaligned(v);
                    }
                }
            }
        }
    }
}

/// The panel to draw at `place`: its number, its picture and the look it
/// was drawn with (`look_of` gives it, or none if the panel does not fit),
/// unless it is the one numbered `drawn`. Drawn outside the place's lock,
/// which [`show`] takes.
fn picture(
    place: Place,
    drawn: u64,
    output: (u32, u32),
    squeeze_by: (f32, f32),
    draw: impl FnOnce(&Panel) -> Option<(Picture, u32)>,
) -> Option<(u64, Picture, u32)> {
    let (number, panel) = {
        let panel = SLOTS[place as usize].panel.lock().unwrap_or_else(|e| e.into_inner());
        let (number, panel) = panel.as_ref()?;
        if *number == drawn {
            return None;
        }
        (*number, panel.clone())
    };
    match panel {
        Content::Panel(panel) => {
            let (picture, inset) = draw(&panel)?;
            Some((number, picture, inset))
        }
        Content::Painted(paint) => {
            let (width, height, pixels) = paint(output.0, output.1)?;
            if width == 0 || height == 0 || pixels.len() != (width * height) as usize {
                return None;
            }
            let rgb = pixels.iter().map(|&[r, g, b, _]| [r, g, b]).collect();
            let picture = Picture { width, height, pixels: rgb, rgba: Some(pixels) };
            Some((number, squeeze(picture, squeeze_by.0, squeeze_by.1), 0))
        }
    }
}

/// `picture` made `fx` as wide and `fy` as high, each pixel the mean of what it covers:
/// the window stretches the swap chain's buffer to another shape (a monitor wider than
/// 16:9), and the title's picture is drawn narrower to make up for it
/// (`planes::aspect_viewport`); so is a panel, or the window would stretch it.
fn squeeze(picture: Picture, fx: f32, fy: f32) -> Picture {
    let (w, h) = (picture.width as usize, picture.height as usize);
    let nw = ((w as f32 * fx).round() as usize).clamp(1, w.max(1));
    let nh = ((h as f32 * fy).round() as usize).clamp(1, h.max(1));
    if nw == w && nh == h {
        return picture;
    }
    // Each of `to` taking the mean of the `from` it covers, along one axis.
    fn weights(from: usize, to: usize) -> Vec<Vec<(usize, f32)>> {
        let step = from as f32 / to as f32;
        (0..to)
            .map(|i| {
                let (a, b) = (i as f32 * step, (i + 1) as f32 * step);
                (a.floor() as usize..(b.ceil() as usize).min(from))
                    .map(|j| (j, ((j + 1) as f32).min(b) - (j as f32).max(a)))
                    .filter(|&(_, wt)| wt > 0.0)
                    .map(|(j, wt)| (j, wt / step))
                    .collect()
            })
            .collect()
    }
    // The pixels of `N` channels, `w` x `h`, made `nw` x `nh`.
    fn resample<const N: usize>(from: &[[u8; N]], (w, h): (usize, usize), (nw, nh): (usize, usize)) -> Vec<[u8; N]> {
        let (wx, wy) = (weights(w, nw), weights(h, nh));
        let mut across = vec![[0f32; N]; nw * h];
        for y in 0..h {
            for (x, taps) in wx.iter().enumerate() {
                let mut sum = [0f32; N];
                for &(j, wt) in taps {
                    let p = from[y * w + j];
                    for n in 0..N {
                        sum[n] += f32::from(p[n]) * wt;
                    }
                }
                across[y * nw + x] = sum;
            }
        }
        let mut pixels = vec![[0u8; N]; nw * nh];
        for (y, taps) in wy.iter().enumerate() {
            for x in 0..nw {
                let mut sum = [0f32; N];
                for &(j, wt) in taps {
                    let p = across[j * nw + x];
                    for n in 0..N {
                        sum[n] += p[n] * wt;
                    }
                }
                pixels[y * nw + x] = sum.map(|v| v.round().clamp(0.0, 255.0) as u8);
            }
        }
        pixels
    }
    let rgba = picture.rgba.as_deref().map(|p| resample(p, (w, h), (nw, nh)));
    let pixels = match &rgba {
        Some(rgba) => rgba.iter().map(|&[r, g, b, _]| [r, g, b]).collect(),
        None => resample(&picture.pixels, (w, h), (nw, nh)),
    };
    Picture { width: nw as u32, height: nh as u32, pixels, rgba }
}

/// How much narrower (or lower) a panel is drawn on an output `width` x `height`, so that
/// the window's stretch gives it back its shape, in 4096ths: `(4096, 4096)` when the
/// window has the buffer's shape.
fn squeeze_of(width: u32, height: u32) -> (u32, u32) {
    match crate::planes::aspect_viewport([width, height]) {
        Some(vp) if width > 0 && height > 0 => (
            ((vp.Width / width as f32) * 4096.0).round().clamp(256.0, 4096.0) as u32,
            ((vp.Height / height as f32) * 4096.0).round().clamp(256.0, 4096.0) as u32,
        ),
        _ => (4096, 4096),
    }
}

pub(crate) use copy::record;

/// A painted picture blended over the back buffer by each pixel's alpha:
/// one triangle whose pixel shader reads the picture from an upload
/// buffer (after Darner's see-through pass, host/overlay.rs).
mod blend {
    use std::sync::{Mutex, OnceLock};

    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::core::s;

    use crate::host::{Host, transition};

    const SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants=8, b0), SRV(t0)"
cbuffer Set : register(b0) { uint left; uint top; uint pitch; uint linear_light; uint wide; uint high; uint pq; float paper_white; };
ByteAddressBuffer picture : register(t0);
static const float PQ_M1 = 0.1593017578125, PQ_M2 = 78.84375;
static const float PQ_C1 = 0.8359375, PQ_C2 = 18.8515625, PQ_C3 = 18.6875;
static const float3x3 BT709_TO_BT2020 = {
    0.6274039, 0.3292830, 0.0433131,
    0.0690973, 0.9195404, 0.0113623,
    0.0163914, 0.0880133, 0.8955953,
};
[RootSignature(RS)]
float4 corner(uint i : SV_VertexID) : SV_Position {
    return float4(float(i & 1) * 4.0 - 1.0, float(i >> 1) * 4.0 - 1.0, 0.0, 1.0);
}
[RootSignature(RS)]
float4 shade(float4 at : SV_Position) : SV_Target {
    // Kept inside the picture: helper lanes past its edge must not read
    // outside the buffer (a root view has no bounds check).
    uint2 p = uint2(clamp(int2(at.xy) - int2(left, top), int2(0, 0), int2(wide, high) - 1));
    uint word = picture.Load(p.y * pitch + p.x * 4);
    float4 c = float4(word & 255, (word >> 8) & 255, (word >> 16) & 255, word >> 24) / 255.0;
    if (linear_light != 0) {
        float3 lo = c.rgb / 12.92;
        float3 hi = pow((c.rgb + 0.055) / 1.055, 2.4);
        c.rgb = lerp(hi, lo, step(c.rgb, 0.04045));
    }
    if (pq != 0) {
        c.rgb = mul(BT709_TO_BT2020, pow(c.rgb, 2.2)) * (paper_white / 10000.0);
        float3 q = pow(saturate(c.rgb), PQ_M1);
        c.rgb = pow((PQ_C1 + PQ_C2 * q) / (1 + PQ_C3 * q), PQ_M2);
    }
    return c;
}
"#;

    struct Pass {
        root: ID3D12RootSignature,
        vs: Vec<u8>,
        ps: Vec<u8>,
        made: Mutex<Vec<(i32, Option<ID3D12PipelineState>)>>,
    }
    // SAFETY: D3D12 objects are free-threaded.
    unsafe impl Send for Pass {}
    // SAFETY: as above.
    unsafe impl Sync for Pass {}

    fn pass(host: &Host) -> Option<&'static Pass> {
        static PASS: OnceLock<Option<Pass>> = OnceLock::new();
        PASS.get_or_init(|| {
            let made = || -> windows::core::Result<Pass> {
                let vs = crate::host::compile(SOURCE, s!("corner"), s!("vs_5_1"))?;
                let ps = crate::host::compile(SOURCE, s!("shade"), s!("ps_5_1"))?;
                // SAFETY: the root signature is inside the pixel shader.
                let root: ID3D12RootSignature = unsafe { host.device.CreateRootSignature(0, &ps[..])? };
                Ok(Pass { root, vs, ps, made: Mutex::default() })
            };
            made().inspect_err(|e| tracing::warn!(error = %e, "overlay: no blend pass, the menu is drawn solid")).ok()
        })
        .as_ref()
    }

    fn pipeline(host: &Host, pass: &Pass, format: DXGI_FORMAT) -> Option<ID3D12PipelineState> {
        let mut made = pass.made.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, p)) = made.iter().find(|m| m.0 == format.0) {
            return p.clone();
        }
        let code = |bytes: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() };
        let mut blend = D3D12_BLEND_DESC::default();
        blend.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D12_BLEND_SRC_ALPHA,
            DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ZERO,
            DestBlendAlpha: D3D12_BLEND_ONE,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            RenderTargetWriteMask: 0x7,
            ..Default::default()
        };
        let mut formats = [DXGI_FORMAT(0); 8];
        formats[0] = format;
        // SAFETY: the description points at live data and never releases its pointer.
        let p = unsafe {
            let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&pass.root),
                VS: code(&pass.vs[..]),
                PS: code(&pass.ps[..]),
                BlendState: blend,
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                RTVFormats: formats,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            host.device.CreateGraphicsPipelineState::<ID3D12PipelineState>(&desc)
        }
        .inspect_err(|e| tracing::warn!(error = %e, format = format.0, "overlay: no blend pipeline for this format"))
        .ok();
        made.push((format.0, p.clone()));
        p
    }

    fn takes(format: DXGI_FORMAT) -> bool {
        [DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT]
            .contains(&format)
    }

    /// Whether a picture can be blended over a back buffer of `format`.
    pub(super) fn ready(host: &Host, format: DXGI_FORMAT) -> bool {
        takes(format) && pass(host).is_some_and(|p| pipeline(host, p, format).is_some())
    }

    /// Records `picture` (RGBA rows `pitch` bytes apart, `size` pixels)
    /// blended over `back` (a copy destination, left so) at `at`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(
        host: &Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        (width, height): (u32, u32),
        picture: &ID3D12Resource,
        pitch: u32,
        at: (u32, u32),
        size: (u32, u32),
    ) -> bool {
        if !takes(format) || at.0 >= width || at.1 >= height {
            return false;
        }
        let Some(pass) = pass(host) else { return false };
        let Some(pipeline) = pipeline(host, pass, format) else { return false };
        let rtv = host.rtv(0, Some(back), None);
        let linear = u32::from(format == DXGI_FORMAT_R16G16B16A16_FLOAT);
        let pq = u32::from(format == DXGI_FORMAT_R10G10B10A2_UNORM && crate::hdr::hdr_active());
        let words = [at.0, at.1, pitch, linear, size.0.max(1), size.1.max(1), pq, crate::hdr::paper_white().to_bits()];
        let rect = RECT {
            left: at.0 as i32,
            top: at.1 as i32,
            right: (at.0 + size.0).min(width) as i32,
            bottom: (at.1 + size.1).min(height) as i32,
        };
        // SAFETY: an open list; live resources; the pass lives as long as the process.
        unsafe {
            list.ResourceBarrier(&[transition(back, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_RENDER_TARGET)]);
            list.SetGraphicsRootSignature(&pass.root);
            list.SetPipelineState(&pipeline);
            list.SetGraphicsRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetGraphicsRootShaderResourceView(1, picture.GetGPUVirtualAddress());
            list.OMSetRenderTargets(1, Some(&rtv), false, None);
            list.RSSetViewports(&[D3D12_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: width as f32,
                Height: height as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]);
            list.RSSetScissorRects(&[rect]);
            list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY(4));
            list.DrawInstanced(3, 1, 0, 0);
            list.ResourceBarrier(&[transition(back, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_DEST)]);
        }
        true
    }
}

/// The copy of the drawn panel into the back buffer (D3D12).
mod copy {
    use std::sync::Mutex;

    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;

    use super::{Look, PLACES, Panel, Place, SLOTS, Texel, encode, picture, raster, scale, size, squeeze, squeeze_of};

    /// A place's drawn panel: an upload buffer laid out as a texture of the
    /// back buffer's format, for one output, and the number of the panel in
    /// it. A changed panel is drawn into a new buffer; the one before lives
    /// on with the lists that copy from it.
    struct Drawn {
        output: (u32, u32, i32, (u32, u32)),
        buffer: Option<(ID3D12Resource, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)>,
        number: u64,
        /// How far the picture stands in from the output's edges (the
        /// corner's panel).
        inset: u32,
        /// The buffer holds RGBA blended over the frame, not a texture copied.
        blend: bool,
    }

    /// Between the corner's panel and the output's edges, before scaling.
    const CORNER_INSET: u32 = 16;

    /// The scale the corner's panel is drawn at: the monitor's scale for
    /// text (its DPI over 96) times how much the picture is stretched into
    /// the window, so that the panel is as large on the screen as the
    /// system's setting asks of text. At 96 DPI it is 3/4: the font's lines
    /// are 18 pixels, a little above the system's own text. In eighths, so
    /// that the panel's edges fall the same from one drawing to the next.
    fn corner_scale(back_height: u32) -> f32 {
        const AT_96_DPI: f32 = 0.75;
        let (dpi, client_height) = crate::host::shown_dpi().unwrap_or((96, back_height));
        let stretch = if client_height > 0 { back_height as f32 / client_height as f32 } else { 1.0 };
        ((dpi as f32 / 96.0 * AT_96_DPI * stretch * 8.0).round() / 8.0).clamp(0.5, 4.0)
    }

    static DRAWN: [Mutex<Option<Drawn>>; 3] = [const { Mutex::new(None) }; 3];

    fn texel(format: DXGI_FORMAT) -> Option<Texel> {
        Some(match format {
            DXGI_FORMAT_R8G8B8A8_UNORM => Texel::Rgba8,
            DXGI_FORMAT_B8G8R8A8_UNORM => Texel::Bgra8,
            DXGI_FORMAT_R10G10B10A2_UNORM => Texel::Rgb10a2,
            DXGI_FORMAT_R16G16B16A16_FLOAT => Texel::Rgba16f,
            _ => return None,
        })
    }

    /// Records into `list` the copies of the panels shown into `back` (in
    /// the copy-destination state, `width` x `height` of `format`), drawing
    /// a panel first if it changed. Returns the buffers copied from, which
    /// the caller keeps until the list has run; `None` if nothing was
    /// recorded.
    pub(crate) fn record(
        host: &crate::host::Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
    ) -> Option<Vec<ID3D12Resource>> {
        let texel = texel(format)?;
        let buffers: Vec<ID3D12Resource> = PLACES
            .iter()
            .filter(|&&place| SLOTS[place as usize].shown.load(std::sync::atomic::Ordering::Acquire))
            .filter_map(|&place| record_one(host, list, back, format, texel, width, height, place))
            .collect();
        (!buffers.is_empty()).then_some(buffers)
    }

    /// [`record`] for the panel at `place`.
    #[allow(clippy::too_many_arguments)]
    fn record_one(
        host: &crate::host::Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        texel: Texel,
        width: u32,
        height: u32,
        place: Place,
    ) -> Option<ID3D12Resource> {
        let mut drawn = DRAWN[place as usize].lock().unwrap_or_else(|e| e.into_inner());
        let sq = squeeze_of(width, height);
        let output = (width, height, format.0, sq);
        if drawn.as_ref().is_some_and(|d| d.output != output) {
            *drawn = None;
        }
        let d = drawn.get_or_insert_with(|| Drawn { output, buffer: None, number: 0, inset: 0, blend: false });
        let (fx, fy) = (sq.0 as f32 / 4096.0, sq.1 as f32 / 4096.0);
        let draw = |panel: &Panel| {
            let (picture, inset) = match place {
                Place::Middle => {
                    let s = scale(panel, width, height);
                    (s > 0).then_some(())?;
                    (raster(panel, Look::menu(s)), 0)
                }
                Place::Corner | Place::Top => {
                    let look = Look::corner(corner_scale(height));
                    let (w, h) = size(panel, &look);
                    (look.px(w + 2 * CORNER_INSET) <= width && look.px(h + 2 * CORNER_INSET) <= height).then_some(())?;
                    (raster(panel, look), look.px(CORNER_INSET))
                }
            };
            Some((squeeze(picture, fx, fy), inset))
        };
        if let Some((number, picture, inset)) = picture(place, d.number, (width, height), (fx, fy), draw) {
            if let Some(rgba) = picture.rgba.as_ref().filter(|_| super::blend::ready(host, format)) {
                let pitch = u64::from(picture.width) * 4;
                let (resource, data) = host.upload_buffer(crate::hostmem::Pool::Upload, pitch * u64::from(picture.height))?;
                // SAFETY: the new buffer, mapped, holds the picture's rows; nothing reads it yet.
                unsafe { std::ptr::copy_nonoverlapping(rgba.as_ptr().cast::<u8>(), data, rgba.len() * 4) };
                let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                        Width: picture.width,
                        Height: picture.height,
                        Depth: 1,
                        RowPitch: pitch as u32,
                    },
                };
                d.buffer = Some((resource, footprint));
                d.number = number;
                d.inset = inset;
                d.blend = true;
                return blended(host, list, back, format, width, height, place, d);
            }
            d.blend = false;
            let pitch = (picture.width as u64 * texel.bytes() as u64)
                .next_multiple_of(u64::from(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT));
            let (resource, data) = host.upload_buffer(crate::hostmem::Pool::Upload, pitch * u64::from(picture.height))?;
            let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: format,
                    Width: picture.width,
                    Height: picture.height,
                    Depth: 1,
                    RowPitch: pitch as u32,
                },
            };
            // SAFETY: the new buffer, mapped, is `pitch` bytes a row for the
            // picture's rows, and nothing reads it yet.
            unsafe { encode(&picture, texel, data, pitch as usize) };
            d.buffer = Some((resource, footprint));
            d.number = number;
            d.inset = inset;
        }
        if d.blend {
            return blended(host, list, back, format, width, height, place, d);
        }
        let (buffer, footprint) = d.buffer.as_ref()?;
        let f = footprint.Footprint;
        let inset = d.inset;
        if f.Width + inset > width || f.Height + inset > height {
            return None;
        }
        let (x, y) = match place {
            Place::Middle => ((width - f.Width) / 2, (height - f.Height) / 2),
            Place::Corner => (inset, inset),
            Place::Top => ((width - f.Width) / 2, inset),
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(buffer) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: *footprint },
        };
        let to = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: as above.
            pResource: unsafe { std::mem::transmute_copy(back) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        // SAFETY: an open list; the back buffer is a copy destination and
        // holds the footprint at (x, y); the caller keeps the buffer until
        // the list has run.
        unsafe { list.CopyTextureRegion(&to, x, y, 0, &from, None) };
        Some(buffer.clone())
    }

    /// The picture in `d`, blended over the output where `place` puts it —
    /// the menu's in the middle, the corner panels at their insets.
    fn blended(
        host: &crate::host::Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
        place: Place,
        d: &Drawn,
    ) -> Option<ID3D12Resource> {
        let (buffer, footprint) = d.buffer.as_ref()?;
        let f = footprint.Footprint;
        if f.Width > width || f.Height > height {
            return None;
        }
        let at = match place {
            Place::Middle => ((width - f.Width) / 2, (height - f.Height) / 2),
            Place::Corner => (d.inset.min(width - f.Width), d.inset.min(height - f.Height)),
            Place::Top => ((width - f.Width) / 2, d.inset.min(height - f.Height)),
        };
        super::blend::draw(host, list, back, format, (width, height), buffer, f.RowPitch, at, (f.Width, f.Height))
            .then(|| buffer.clone())
    }
}

#[cfg(test)]
mod preview {
    //! Writes sample panels as PNGs under `target/overlay-preview/` so the
    //! look can be checked without a game: `cargo test -p mindfuckery-gpu
    //! overlay::preview -- --nocapture`.

    use super::*;

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = !0u32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xEDB8_8320 & (0u32.wrapping_sub(crc & 1)));
            }
        }
        !crc
    }

    fn adler32(data: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for &byte in data {
            a = (a + u32::from(byte)) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }

    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len() + 12);
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let mut crc_data = Vec::with_capacity(4 + data.len());
        crc_data.extend_from_slice(kind);
        crc_data.extend_from_slice(data);
        out.extend_from_slice(&crc32(&crc_data).to_be_bytes());
        out
    }

    /// A PNG (8-bit RGB) of `picture`, rows top to bottom.
    fn png(picture: &Picture) -> Vec<u8> {
        let (w, h) = (picture.width, picture.height);
        let mut raw = Vec::with_capacity((w * 3 + 1) as usize * h as usize);
        for y in 0..h as usize {
            raw.push(0);
            for p in &picture.pixels[y * w as usize..(y + 1) * w as usize] {
                raw.extend_from_slice(p);
            }
        }
        // zlib stream: header, deflate stored blocks, adler32.
        let mut z = vec![0x78, 0x01];
        let blocks = raw.len().div_ceil(65535);
        for (i, block) in raw.chunks(65535).enumerate() {
            z.push(u8::from(i + 1 == blocks));
            let len = block.len() as u16;
            z.extend_from_slice(&len.to_le_bytes());
            z.extend_from_slice(&(!len).to_le_bytes());
            z.extend_from_slice(block);
        }
        z.extend_from_slice(&adler32(&raw).to_be_bytes());

        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&w.to_be_bytes());
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        out.extend_from_slice(&chunk(b"IHDR", &ihdr));
        out.extend_from_slice(&chunk(b"IDAT", &z));
        out.extend_from_slice(&chunk(b"IEND", &[]));
        out
    }

    /// The performance panel's content, as `perf.rs` builds it.
    fn perf_panel() -> Panel {
        const COLUMNS: u16 = 36;
        /// The values' column: past the widest label ("pipelines",
        /// "compiling", "0.1% low" — 9) plus a gap.
        const AT: u16 = 11;
        let kv = |label: &str, value: &str, tone: Tone| {
            Row::line(
                Band::Plain,
                vec![Span::at(0, label, Tone::Dim), Span::at(AT, value, tone)],
            )
        };
        let mut rows = Vec::new();
        rows.push(Row::head(vec![
            Span::at(0, "144", Tone::Heading),
            Span::at(6, "(148)", Tone::Rgb([132, 204, 148])),
            Span::at(11, "fps", Tone::Text).big(),
            Span::at(28, "16.7", Tone::Value).sized(3),
            Span::at(34, "ms", Tone::Text),
        ]));
        // A minute-ish of frame times: mostly ~16.7 ms, a few hitches.
        let bars: Vec<Bar> = (0..120)
            .map(|i| {
                let ms = if i % 37 == 5 { 42.0 + (i % 7) as f32 * 9.0 } else { 14.0 + (i % 11) as f32 };
                let tall = (ms / 50.0 * 255.0).clamp(0.0, 255.0) as u8;
                let tone = if ms > 25.0 { Tone::Fixed } else { Tone::Value };
                Bar { tall, tone }
            })
            .collect();
        rows.push(Row::bars(bars));
        for (label, value) in [
            ("1% low", "18.2 fps  54.9 ms"),
            ("0.1% low", "9.1 fps  110.2 ms"),
            ("longest", "31.0 fps   32.3 ms"),
            ("GPU", "87%  412 MB/frame"),
            ("RAM", "10.4 GB"),
        ] {
            rows.push(kv(label, value, Tone::Value));
        }
        rows.push(kv("VRAM", "11.2 / 10.5 / 12.0 GB", Tone::Fixed));
        rows.push(Row::line(
            Band::Plain,
            vec![
                Span::at(0, "streamed", Tone::Rgb([90, 220, 200])),
                Span::at(AT, "5.1 GB", Tone::Text),
            ],
        ));
        rows.push(Row::meter(Meter {
            parts: vec![MeterPart { share: (5.1 / 12.0 * f64::from(u16::MAX)) as u16, color: [90, 220, 200] }],
            mark: None,
            thick: 2,
        }));
        rows.push(kv("pipelines", "1,240", Tone::Value));
        rows.push(kv("compiling", "38 made, 12 queued", Tone::Fixed));
        Panel { columns: COLUMNS, rows }
    }

    /// A settings-menu-like panel: title band, selected row, kv rows, rule.
    fn menu_panel() -> Panel {
        const COLUMNS: u16 = 44;
        let mut rows = vec![Row::line(
            Band::Title,
            vec![
                Span::at(1, "mindfuckery settings", Tone::Heading),
                Span::at(30, "[Picture]", Tone::Value),
                Span::at(39, " Controls ", Tone::Dim),
                Span::at(49, " Untested ", Tone::Dim),
            ],
        )];
        rows.push(Row::line(
            Band::Selected,
            vec![
                Span::at(2, "upscaler", Tone::Text),
                Span::right(COLUMNS - 1, "DLSS Quality", Tone::Value),
                Span::at(COLUMNS - 14, "now", Tone::Now),
            ],
        ));
        rows.push(Row::line(
            Band::Plain,
            vec![
                Span::at(2, "hdr", Tone::Text),
                Span::right(COLUMNS - 1, "on", Tone::Value),
                Span::at(COLUMNS - 14, "now", Tone::Now),
            ],
        ));
        rows.push(Row::rule());
        rows.push(Row::line(
            Band::Plain,
            vec![Span::at(2, "What upscales the picture: NVIDIA DLSS, AMD FSR or", Tone::Dim)],
        ));
        rows.push(Row::line(
            Band::Plain,
            vec![Span::at(2, "DittoSR, in place of the title's own renderer.", Tone::Dim)],
        ));
        Panel { columns: COLUMNS, rows }
    }

    fn save(name: &str, picture: Picture) {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/overlay-preview");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        // See-through corners over a stand-in for the game behind.
        let over;
        let picture = match &picture.rgba {
            Some(rgba) => {
                let game = [22.0f32, 28.0, 24.0];
                over = Picture {
                    width: picture.width,
                    height: picture.height,
                    pixels: picture
                        .pixels
                        .iter()
                        .zip(rgba)
                        .map(|(&p, &[_, _, _, a])| {
                            let t = f32::from(a) / 255.0;
                            std::array::from_fn(|n| (f32::from(p[n]) * t + game[n] * (1.0 - t)).round() as u8)
                        })
                        .collect(),
                    rgba: None,
                };
                &over
            }
            None => &picture,
        };
        std::fs::write(&path, png(picture)).unwrap();
        eprintln!("wrote {} ({}x{})", path.display(), picture.width, picture.height);
    }

    #[test]
    fn perf_corner() {
        save("perf-corner.png", raster(&perf_panel(), Look::corner(1.0)));
    }

    #[test]
    fn perf_corner_2x() {
        save("perf-corner-2x.png", raster(&perf_panel(), Look::corner(2.0)));
    }

    #[test]
    fn menu_center() {
        save("menu-center.png", raster(&menu_panel(), Look::menu(2)));
    }

    /// The pipeline progress panel as `show_at_top` draws it (corner look).
    #[test]
    fn top_progress() {
        let panel = crate::pipeline::progress_panel(37, 120, false);
        save("top-progress.png", raster(&panel, Look::corner(1.0)));
        let cached = crate::pipeline::progress_panel(512, 512, true);
        save("top-progress-cache.png", raster(&cached, Look::corner(1.0)));
    }
}
