//! The performance panel, in the output's top left corner
//! ([`super::show_in_corner`]): the title's frame rate and frame time over
//! the last second (with the rate frame generation presents at, while it
//! runs, in brackets after the title's) and a graph of the last frames'
//! times, the same pair
//! for the slowest hundredth and thousandth of the last minute's frames and
//! for its longest frame, how busy the card is and what a frame copies, the
//! process's and the card's memory (the card's as use / the limit of the
//! kept textures / budget, the streamed textures' share of it), and the
//! host pipelines made and being made. Toggled with F3 (`mindfuckery_hle`'s
//! gameinput), shown from the start with `MINDFUCKERY_PERF_OVERLAY=1`. The
//! settings menu, in the middle, shows beside it.
//!
//! Hidden, a present reads one atomic here. Shown, each of the title's
//! frames at the host's present notes its time ([`frame`]), and four times a
//! second the panel is made anew from counts kept elsewhere: atomics, the
//! frame line's per-second figures ([`second`]) and the system's memory
//! queries; no lock of the submission path is taken.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Toggles of the panel so far, odd while it shows; [`UNREAD`] until the
/// environment was read.
static TOGGLES: AtomicU32 = AtomicU32::new(UNREAD);
const UNREAD: u32 = u32::MAX;

/// [`TOGGLES`], read from the environment the first time.
fn toggles() -> u32 {
    let t = TOGGLES.load(Ordering::Acquire);
    if t != UNREAD {
        return t;
    }
    let on = std::env::var("MINDFUCKERY_PERF_OVERLAY").is_ok_and(|v| !matches!(v.trim(), "" | "0"));
    let _ = TOGGLES.compare_exchange(UNREAD, u32::from(on), Ordering::AcqRel, Ordering::Acquire);
    TOGGLES.load(Ordering::Acquire)
}

/// Shows the panel if it is hidden, hides it if it shows.
pub fn toggle() {
    toggles();
    // Under the sampler's lock, so that a panel being made as it is hidden
    // is not shown after.
    let _sampler = sampler::lock();
    if TOGGLES.fetch_add(1, Ordering::AcqRel).wrapping_add(1) % 2 == 0 {
        super::hide_corner();
    }
}

/// Swap chain presents so far, on either path (the title's frames, and
/// frame generation's own with them).
static PRESENTS: AtomicU64 = AtomicU64::new(0);

/// A swap chain present was made.
pub(crate) fn presented() {
    PRESENTS.fetch_add(1, Ordering::Relaxed);
}

/// The frame line's figures of its last second, as f32 bits (NaN before
/// the first): the card's busy share in percent, and the megabytes of title
/// memory a frame copied.
static BUSY: AtomicU32 = AtomicU32::new(u32::MAX);
static COPIED: AtomicU32 = AtomicU32::new(u32::MAX);

/// The frame line's figures of the second just counted (`host`'s meter).
pub(crate) fn second(busy_percent: Option<f64>, copied_mb: f64) {
    BUSY.store(
        (busy_percent.unwrap_or(f64::NAN) as f32).to_bits(),
        Ordering::Relaxed,
    );
    COPIED.store((copied_mb as f32).to_bits(), Ordering::Relaxed);
}

pub(crate) use sampler::frame;

/// Frame times (ms) for the 1% low, 0.1% low, and longest frame. Both F9
/// panels use the mean duration of the slowest fraction of title frames.
pub(super) fn frame_lows(times: impl ExactSizeIterator<Item = f32>) -> Option<[f32; 3]> {
    let count = times.len();
    if count < 100 {
        return None;
    }
    let mut samples: Vec<_> = times.collect();
    let one = count.div_ceil(100);
    let tenth = count.div_ceil(1000);
    let descending = |a: &f32, b: &f32| b.total_cmp(a);
    samples.select_nth_unstable_by(one - 1, descending);
    let tail = &mut samples[..one];
    tail.sort_unstable_by(descending);
    Some([tail.iter().sum::<f32>() / one as f32, tail[..tenth].iter().sum::<f32>() / tenth as f32, tail[0]])
}

#[cfg(test)]
#[test]
fn frame_lows_match_the_sorted_tail_across_cutoffs_and_ties() {
    for n in [0usize, 99, 100, 101, 200, 999, 1000, 1001, 3600] {
        let mut times: Vec<_> = (0..n).map(|i| (i * 37 % 53 + 5) as f32).collect();
        let got = frame_lows(times.iter().copied());
        if n < 100 {
            assert_eq!(got, None);
            continue;
        }
        times.sort_by(|a, b| b.total_cmp(a));
        let mean = |k: usize| times[..k].iter().sum::<f32>() / k as f32;
        assert_eq!(got, Some([mean(n.div_ceil(100)), mean(n.div_ceil(1000)), times[0]]));
    }
}

mod sampler {
    use std::collections::VecDeque;
    use std::sync::{Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    use super::super::{Band, Bar, Meter, MeterPart, Panel, Row, Span, Tone};
    use crate::hostmem::{Place, Pool};
    use super::{BUSY, COPIED, Ordering, PRESENTS, TOGGLES, toggles};

    /// The panel's width in characters. The graph has a bar for each three
    /// of the row's units before scaling ([`GRAPH`] frames): the row spans
    /// the text's `COLUMNS * CELL_W` units, so the bars fill it edge to
    /// edge, each side as far from the panel's edge as the other's.
    const COLUMNS: u16 = 36;
    const GRAPH: usize = COLUMNS as usize * super::super::CELL_W as usize / 3;
    /// How often the panel is made anew.
    const REFRESH: Duration = Duration::from_millis(100);
    /// How often the slow rows are made anew ([`Sampler::slow`]): the lows'
    /// sort and the system's memory queries.
    const SLOW: Duration = Duration::from_millis(1000);
    /// The frames the rate and the time are of: the last second's.
    const RATE_OVER_MS: f32 = 1000.0;
    /// The frames the lows and the longest frame are of: the last minute's.
    const LOWS_OVER_MS: f32 = 60_000.0;
    /// The samples of the presents' count the presented rate is over (the
    /// last second's, at [`REFRESH`]).
    const PRESENT_SAMPLES: usize = 10;

    /// What the panel is made from, kept while it shows.
    pub(super) struct Sampler {
        /// The [`TOGGLES`] it was started at: shown again, it starts anew.
        toggles: u32,
        last: Instant,
        /// The last frames' times, milliseconds, oldest first.
        times: VecDeque<f32>,
        /// The times of the last [`LOWS_OVER_MS`] of frames, oldest first,
        /// and their sum.
        minute: VecDeque<f32>,
        minute_ms: f32,
        refreshed: Option<Instant>,
        /// The presents' count at the last refreshes, oldest first.
        presents: VecDeque<(Instant, u64)>,
        /// The rows made once a second ([`SLOW`]), reused between.
        slow: Option<(Instant, Vec<Row>)>,
        /// The minute's times copied out for the lows' sort, kept between
        /// sorts so no allocation is made per refresh.
        scratch: Vec<f32>,
        /// The processor's idle and kernel+user times at the last slow
        /// rows ([`cpu_busy`]).
        cpu: Option<(u64, u64)>,
    }

    static SAMPLER: Mutex<Option<Sampler>> = Mutex::new(None);

    pub(super) fn lock() -> MutexGuard<'static, Option<Sampler>> {
        SAMPLER.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// One of the title's frames reached the host's present (on either
    /// path).
    pub(crate) fn frame() {
        if toggles() % 2 == 0 {
            return;
        }
        let mut held = lock();
        let t = TOGGLES.load(Ordering::Acquire);
        if t % 2 == 0 {
            return;
        }
        let now = Instant::now();
        if held.as_ref().is_none_or(|s| s.toggles != t) {
            *held = Some(Sampler {
                toggles: t,
                last: now,
                times: VecDeque::with_capacity(GRAPH + 1),
                minute: VecDeque::new(),
                minute_ms: 0.0,
                refreshed: None,
                presents: VecDeque::with_capacity(PRESENT_SAMPLES + 1),
                slow: None,
                scratch: Vec::new(),
                cpu: None,
            });
        }
        let s = held.as_mut().expect("made above");
        if s.refreshed.is_some() {
            let ms = now.duration_since(s.last).as_secs_f32() * 1000.0;
            s.times.push_back(ms);
            if s.times.len() > GRAPH {
                s.times.pop_front();
            }
            s.minute.push_back(ms);
            s.minute_ms += ms;
            while s.minute.len() > 1 && s.minute_ms - s.minute[0] >= LOWS_OVER_MS {
                s.minute_ms -= s.minute.pop_front().unwrap_or(0.0);
            }
        }
        s.last = now;
        if s.refreshed.is_some_and(|at| now.duration_since(at) < REFRESH) {
            return;
        }
        s.refreshed = Some(now);
        s.presents.push_back((now, PRESENTS.load(Ordering::Relaxed)));
        if s.presents.len() > PRESENT_SAMPLES {
            s.presents.pop_front();
        }
        super::super::show_in_corner(s.panel());
    }

    /// The column the stat rows' values start at: past the widest label
    /// plus a gap, so the numbers read down in one column.
    fn value_column() -> u16 {
        [
            mindfuckery_core::i18n::text("perf.1pct_low"),
            mindfuckery_core::i18n::text("perf.01pct_low"),
            mindfuckery_core::i18n::text("perf.longest"),
            "GPU",
            "RAM",
            "VRAM",
            mindfuckery_core::i18n::text("perf.shared"),
            mindfuckery_core::i18n::text("perf.pipelines"),
            mindfuckery_core::i18n::text("perf.compiling"),
        ]
        .into_iter()
        .map(|l| mindfuckery_core::i18n::display_width(l) as u16)
        .max()
        .unwrap_or(0)
            + 2
    }

    /// A row of a label at the left and its value in the values' column
    /// ([`value_column`]); a value too wide for it ends at the right edge.
    fn line(at: u16, label: &str, value: impl Into<String>, tone: Tone) -> Row {
        let value = value.into();
        let span = if mindfuckery_core::i18n::display_width(&value) as u16 + at <= COLUMNS {
            Span::at(at, value, tone)
        } else {
            Span::right(COLUMNS, value, tone)
        };
        Row::line(Band::Plain, vec![Span::at(0, label, Tone::Dim), span])
    }

    /// A frame time as the rate it makes and itself, in the columns every
    /// such row shares: "<rate> fps  <time> ms", the time with a decimal
    /// under 100 ms.
    fn rate_and_time(ms: f32) -> String {
        let time = if ms < 99.95 { format!("{ms:.1}") } else { format!("{ms:.0}") };
        format!("{:>3.0} fps {time:>6} ms", 1000.0 / ms.max(0.001))
    }

    fn gb(bytes: u64) -> f64 {
        bytes as f64 / f64::from(1u32 << 30)
    }

    /// A size as the streamed row gives it: GB with a decimal from 1 GB on,
    /// else MB.
    fn size(bytes: u64) -> String {
        if bytes >= 1 << 30 { format!("{:.1} GB", gb(bytes)) } else { format!("{} MB", bytes >> 20) }
    }

    /// The rate frame generation presents at, in the head.
    const GENERATED: [u8; 3] = [132, 204, 148];
    /// The red a bad figure takes; orange is [`Tone::Fixed`], and a good
    /// figure keeps its own tone.
    const BAD: [u8; 3] = [235, 96, 74];
    /// The salad a middling figure takes (the head's frame time under 30
    /// fps but over 15).
    const SALAD: [u8; 3] = [187, 222, 110];

    /// `text` cut to at most `columns` display columns, so a name too long
    /// for the panel ends inside it instead of overflowing the edge.
    fn fit(text: &str, columns: u16) -> String {
        let mut out = String::new();
        for c in text.chars() {
            let mut next = out.clone();
            next.push(c);
            if mindfuckery_core::i18n::display_width(&next) > columns as usize {
                break;
            }
            out = next;
        }
        out
    }

    /// The processor's name (`HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0`),
    /// read once; absent where the registry does not say (Wine).
    fn cpu_name() -> Option<String> {
        use std::sync::OnceLock;
        use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
        static NAME: OnceLock<Option<String>> = OnceLock::new();
        NAME.get_or_init(|| {
            let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
            let key = wide(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0");
            let value = wide("ProcessorNameString");
            let mut buffer = vec![0u16; 256];
            let mut bytes = (buffer.len() * 2) as u32;
            // SAFETY: terminated strings and a buffer of `bytes` bytes.
            let status = unsafe {
                RegGetValueW(
                    HKEY_LOCAL_MACHINE,
                    key.as_ptr(),
                    value.as_ptr(),
                    RRF_RT_REG_SZ,
                    std::ptr::null_mut(),
                    buffer.as_mut_ptr().cast(),
                    &mut bytes,
                )
            };
            if status != 0 {
                return None;
            }
            let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
            let name = String::from_utf16_lossy(&buffer[..len]).trim().to_owned();
            (!name.is_empty()).then_some(name)
        })
        .clone()
    }

    /// `tone` while `v` is within `bound`; [`Tone::Fixed`] past 1.5× it,
    /// [`Tone::Rgb`]`(`[`BAD`]`)` past 3× — how bad a figure is read off
    /// its bound.
    fn graded(tone: Tone, bound: f32, v: f32) -> Tone {
        let over = v / bound.max(0.001);
        if over >= 3.0 {
            Tone::Rgb(BAD)
        } else if over >= 1.5 {
            Tone::Fixed
        } else {
            tone
        }
    }

    /// The head's frame time by its rate: a frame at 30 fps or better is
    /// green, under 15 fps red, between salad.
    fn head_tone(ms: f32) -> Tone {
        if ms <= 1000.0 / 30.0 {
            Tone::Value
        } else if ms <= 1000.0 / 15.0 {
            Tone::Rgb(SALAD)
        } else {
            Tone::Rgb(BAD)
        }
    }

    impl Sampler {
        fn panel(&mut self) -> Panel {
            // The title's frames: the last second's rate, large, and its
            // frame time; after the rate, in brackets, what the swap chain
            // was given while frame generation runs.
            let each = crate::dlssfg::generated_each();
            let shown = match (self.presents.front(), self.presents.back()) {
                (Some(&(t0, c0)), Some(&(t1, c1))) if each > 0 && t1 > t0 => {
                    Some((c1 - c0) as f64 / t1.duration_since(t0).as_secs_f64())
                }
                _ => None,
            };
            let (mut n, mut sum) = (0u32, 0.0f32);
            for &ms in self.times.iter().rev() {
                if sum >= RATE_OVER_MS {
                    break;
                }
                (n, sum) = (n + 1, sum + ms);
            }
            let longest = self.times.iter().copied().fold(0.0f32, f32::max);
            let mut head = Vec::new();
            if n > 0 {
                let avg = sum / n as f32;
                let tone = head_tone(avg);
                let rate = format!("{:.0}", n as f32 * 1000.0 / sum);
                let mut after = rate.chars().count() as u16 * 2;
                head.push(Span::at(0, rate, tone));
                if let Some(shown) = shown {
                    let shown = format!("({shown:.0})");
                    let width = shown.chars().count() as u16;
                    head.push(Span::at(after, shown, Tone::Rgb(GENERATED)));
                    after += width;
                }
                head.push(Span::at(after, "fps", Tone::Text).big());
                // The figure at 1.5x, its unit at the row's size in the
                // text tone, the pair ending at the panel's right edge.
                // Positions are in half columns: a 1.5x latin char is
                // one and a half columns, "ms" two columns at size 2.
                let ms = format!("{avg:.1}");
                let digits = mindfuckery_core::i18n::display_width(&ms) as u32 * 3;
                let at = (u32::from(COLUMNS) * 2).saturating_sub(digits + 4) / 2;
                head.push(Span::at(at as u16, ms, head_tone(avg)).sized(3));
                head.push(Span::at(((at * 2 + digits + 1) / 2) as u16, "ms", Tone::Text));
            } else {
                head.push(Span::at(0, "-", Tone::Dim));
                head.push(Span::at(3, "fps", Tone::Dim));
            }
            let at = value_column();
            let mut rows = vec![Row::head(head)];
            // The hardware, read once: the card's name, and the processor's
            // with its thread count, under the rate.
            let room = COLUMNS.saturating_sub(at);
            if let Some(gpu) = crate::host::host().and_then(|h| h.adapter_name()) {
                rows.push(line(at, "GPU", fit(&gpu, room), Tone::Text));
            }
            if let Some(cpu) = cpu_name() {
                let cores = std::thread::available_parallelism().map_or(0, |n| n.get());
                let text = if cores > 0 { format!("{cpu} · {cores}c") } else { cpu };
                rows.push(line(at, "CPU", fit(&text, room), Tone::Text));
            }
            // The frames' times, a bar each, the top of the graph the
            // longest (at least 33.3 ms, a frame at 30 fps); one more than
            // half again as long as the median is a hitch.
            let mut sorted: Vec<f32> = self.times.iter().copied().collect();
            sorted.sort_by(f32::total_cmp);
            let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
            let top = longest.max(1000.0 / 30.0);
            let bars = self
                .times
                .iter()
                .map(|&ms| {
                    let tone = if ms > 1.5 * median { Tone::Fixed } else { Tone::Value };
                    Bar { tall: (ms / top * 255.0).clamp(0.0, 255.0) as u8, tone }
                })
                .collect();
            rows.push(Row::bars(bars));
            // The slow rows — the lows' sort and the system's memory
            // queries — are made once a second ([`SLOW`]) and reused
            // between.
            let now = Instant::now();
            if self.slow.as_ref().is_none_or(|(made, _)| now.duration_since(*made) >= SLOW) {
                let slow = self.slow_rows(at);
                self.slow = Some((now, slow));
            }
            if let Some((_, slow)) = &self.slow {
                rows.extend(slow.iter().cloned());
            }
            // Host pipelines made and loaded so far; and, while any is being
            // made, those being made now and those queued behind them (the
            // queue's count holds both).
            let [made, loaded, making, waiting] = crate::pipeline::host_counts();
            rows.push(line(at, mindfuckery_core::i18n::text("perf.pipelines"), format!("{}", made + loaded), Tone::Value));
            if waiting > 0 {
                let queued = waiting.saturating_sub(making);
                // A deep queue is a coming stutter: red past 32.
                let tone = if waiting > 32 { Tone::Rgb(BAD) } else { Tone::Fixed };
                rows.push(line(
                    at,
                    mindfuckery_core::i18n::text("perf.compiling"),
                    mindfuckery_core::i18n::format("perf.compiling_detail", &[&making, &queued]),
                    tone,
                ));
            }
            Panel { columns: COLUMNS, rows }
        }

        /// The processor's busy share (percent) since the last call, from
        /// `GetSystemTimes`; `None` on the first call or a failed query.
        fn cpu_busy(&mut self) -> Option<f32> {
            use windows_sys::Win32::Foundation::FILETIME;
            use windows_sys::Win32::System::Threading::GetSystemTimes;
            let mut idle = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            // SAFETY: three FILETIMEs the call fills.
            let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0;
            if !ok {
                return None;
            }
            let at = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
            let now = (at(idle), at(kernel) + at(user));
            let busy = match self.cpu {
                Some((pi, pk)) if pk > pi => {
                    let d_idle = now.0.saturating_sub(pi);
                    let d_total = now.1.saturating_sub(pk);
                    (d_total > 0).then(|| (1.0 - d_idle as f64 / d_total as f64) * 100.0)
                }
                _ => None,
            };
            self.cpu = Some(now);
            busy.map(|b| b as f32)
        }

        /// The rows made once a second ([`SLOW`]): the last minute's lows
        /// (their sort is the panel's heaviest step, over `scratch` so no
        /// allocation is made per refresh), the card's last second and the
        /// memory figures.
        fn slow_rows(&mut self, at: u16) -> Vec<Row> {
            let mut rows = Vec::new();
            // The last minute's frames: the slowest hundredth and the
            // slowest thousandth of them, each as the mean of those
            // frames' times (at least one frame), and the longest.
            self.scratch.clear();
            self.scratch.extend(self.minute.iter().copied());
            let slowest = &mut self.scratch;
            slowest.sort_by(|a, b| b.total_cmp(a));
            if let Some([low1, low01, peak]) = super::frame_lows(self.minute.iter().copied()) {
                // Each against the minute's median frame: 1.5× it orange,
                // 3× red ([`graded`]).
                let mid = slowest[slowest.len() / 2].max(0.001);
                rows.push(line(at, mindfuckery_core::i18n::text("perf.1pct_low"), rate_and_time(low1), graded(Tone::Value, mid, low1)));
                rows.push(line(at, mindfuckery_core::i18n::text("perf.01pct_low"), rate_and_time(low01), graded(Tone::Value, mid, low01)));
                rows.push(line(at, mindfuckery_core::i18n::text("perf.longest"), rate_and_time(peak), graded(Tone::Dim, mid, peak)));
            } else {
                for key in ["perf.1pct_low", "perf.01pct_low", "perf.longest"] {
                    rows.push(line(at, mindfuckery_core::i18n::text(key), "-", Tone::Dim));
                }
            }
            // The card's last second, from the frame line: a frame copying
            // past 64 MB is heavy (1.5× orange, 3× red); the card pinned at
            // 100 % is orange on its own.
            let [busy, copied] = [&BUSY, &COPIED].map(|v| f32::from_bits(v.load(Ordering::Relaxed)));
            if !busy.is_nan() {
                let mut tone = graded(Tone::Value, 64.0, copied);
                if busy >= 99.0 && tone == Tone::Value {
                    tone = Tone::Fixed;
                }
                rows.push(line(at, "GPU", format!("{busy:.0}%  {copied:.0} MB/frame"), tone));
            }
            // The PC's processor busy over the interval since the last slow
            // rows, from `GetSystemTimes` (kernel time holds idle, so busy
            // is the rest of kernel plus user).
            if let Some(busy) = self.cpu_busy() {
                let tone = if busy >= 99.0 { Tone::Fixed } else { graded(Tone::Value, 90.0, busy) };
                rows.push(line(at, "CPU", format!("{busy:.0}%"), tone));
            }
            // Memory: the process's private memory in the PC's physical
            // memory (`crate::host::private_resident`), against the PC's
            // free physical memory as the bound (half of it: the process
            // past three quarters of what is free is orange, past one and
            // a half times it red); the card's own memory in use, the
            // target the layer aims to stay under (`crate::cardmem`) and
            // the budget, then that memory by the layer's pools
            // ([`crate::hostmem`]); and the PC's memory shared with the
            // card once it is used.
            let resident = crate::host::private_resident();
            let tone = crate::host::available_physical_ram()
                .map_or(Tone::Value, |avail| graded(Tone::Value, avail as f32 / 2.0, resident as f32));
            rows.push(line(at, "RAM", format!("{:.1} GB", gb(resident)), tone));
            if let Some(g) = crate::host::host().and_then(|h| h.video_memory_groups()) {
                let target = crate::cardmem::figures().map_or(g[0][0], |f| f.target());
                // In use past the layer's aim is orange, past the budget red.
                let own = if g[0][1] > g[0][0] {
                    Tone::Rgb(BAD)
                } else if g[0][1] > target {
                    Tone::Fixed
                } else {
                    Tone::Value
                };
                rows.push(line(at, "VRAM", format!("{:.1} / {:.1} / {:.1} GB", gb(g[0][1]), gb(target), gb(g[0][0])), own));
                // The streamed textures' share of the card's memory, one
                // bar on the budget's scale; the pools' breakdown stays
                // in the log. Its share of the budget: past half orange,
                // past four fifths red.
                let streamed = crate::hostmem::now().pools[Pool::Streamed as usize][Place::Card as usize];
                if streamed > 0 {
                    let frac = streamed as f64 / g[0][0].max(1) as f64;
                    let tone = if frac > 0.8 {
                        Tone::Rgb(BAD)
                    } else if frac > 0.5 {
                        Tone::Fixed
                    } else {
                        Tone::Text
                    };
                    rows.push(Row::line(
                        Band::Plain,
                        vec![
                            Span::at(0, "streamed", Tone::Rgb([90, 220, 200])),
                            Span::at(at, size(streamed), tone),
                        ],
                    ));
                    let share =
                        (u128::from(streamed) * u128::from(u16::MAX) / u128::from(g[0][0].max(1))) as u16;
                    rows.push(Row::meter(Meter {
                        parts: vec![MeterPart { share, color: [90, 220, 200] }],
                        mark: None,
                        thick: 2,
                    }));
                }
                if g[1][1] >= 1 << 29 {
                    // Past nine tenths of the shared budget orange, past
                    // the budget itself red.
                    let shared = if g[1][1] > g[1][0] {
                        Tone::Rgb(BAD)
                    } else if u128::from(g[1][1]) * 10 > u128::from(g[1][0]) * 9 {
                        Tone::Fixed
                    } else {
                        Tone::Value
                    };
                    rows.push(line(
                        at,
                        mindfuckery_core::i18n::text("perf.shared"),
                        format!("{:.1} / {:.1} GB", gb(g[1][1]), gb(g[1][0])),
                        shared,
                    ));
                }
            }
            rows
        }
    }
}
