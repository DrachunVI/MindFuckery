//! The settings menu's new look: the whole picture in a dark
//! graphite-green gradient, the tabs along the top, the rows of the tab
//! on the left and what the row picked does on the right. The rows, their
//! values and what changing them does are the menu's (`super::menu`); this
//! file says which tab and section a row is in and how it all looks.
//!
//! Painted on the processor with GDI (Bahnschrift and Segoe UI) into a
//! picture the size of the output only when something changes, and blended
//! over the game by each pixel's alpha (`mindfuckery_gpu::overlay`): the
//! background 20% see-through, the text and the controls solid. The layout
//! is that of a 1920 x 1080 reference, scaled and kept in a 16:9 area in
//! the middle. M switches to the classic panel; if the picture cannot be
//! painted the classic panel is shown instead.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Arc;

use mindfuckery_game::settings::{Page, When};

use super::State;
use super::menu::{self, BACK, CONFIRM, DOWN, LEFT, NEXT_PAGE, PREV_PAGE, RESET, RESET_ALL, RIGHT, UP};

/// Where the cursor is in the new look.
#[derive(Default)]
pub(super) struct Place {
    tab: usize,
    /// Per tab: the row picked (an index into the tab's rows).
    row: Vec<usize>,
    /// Per tab: how far the list is scrolled down.
    scroll: Vec<f32>,
    /// Asking whether to reset the tab's options to their defaults.
    ask_reset: bool,
    /// Choosing a value of the row from its list (Enter opened it): the
    /// value the cursor is on.
    pub(super) choosing: Option<usize>,
    /// The last input came from a pad: its buttons are shown at the foot.
    pub(super) pad: bool,
}

/// A row of a tab: an option (an index into the state's) or a menu's own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Item {
    Opt(usize),
    Console,
    See,
    /// The size of the new look's text.
    Text,
    /// NVIDIA's shader heap.
    Heap,
    /// One of `super::extra::STARTS`.
    Start(usize),
    /// Writes every F10 setting to a shareable `.ini` (`super::share`).
    Export,
    /// Reads such a file, chosen in a dialog, and applies it.
    Import,
    /// Keyboard driving (takes effect after a restart).
    KeyboardDriving,
    /// Starts the game again (two presses).
    Restart,
}

struct Section {
    title: &'static str,
    items: Vec<Item>,
}

struct Tab {
    name: &'static str,
    sections: Vec<Section>,
}

/// The tested options' places: tab, then its sections and their keys. A
/// key that is not an option is passed over; `*` keys are the menu's own.
const LAYOUT: &[(&str, &[(&str, &[&str])])] = &[
    (
        "look.tab.display",
        &[
            ("look.section.output", &["*console", "+display_mode", "resolution", "frame_rate", "sync_interval"]),
            ("look.section.image", &["gamma", "exposure"]),
            ("look.section.language", &["language"]),
            ("look.section.more", &["+stretch"]),
            ("look.section.menu", &["*see", "*text", "*export", "*import", "*restart"]),
        ],
    ),
    (
        "look.tab.controls",
        &[
            ("look.section.mouse", &["+sensitivity", "+invert_y", "+wheel_invert"]),
            ("look.section.camera", &["first_person", "+vehicle_auto_center"]),
            ("look.section.vehicle", &["*keyboard_driving"]),
            ("look.section.pad", &["+controls", "+prompts", "+ds_triggers"]),
        ],
    ),
    (
        "look.tab.hud",
        &[("look.section.indicators", &["+advisor", "+perf_overlay"])],
    ),
    (
        "look.tab.memory",
        &[("look.section.memory", &["+stream_budget", "+card_budget", "*heap", "nvapi_cvv"])],
    ),
    (
        "look.tab.upscaling",
        &[
            ("look.section.upscaler", &["upscaler", "scaling_mode", "upscaler_mode", "upscaler_sharpening"]),
            ("look.section.detail", &["taa", "texture_detail"]),
        ],
    ),
    (
        "look.tab.frames",
        &[
            ("look.section.generation", &["frame_generation", "frame_generator", "+fg_backend"]),
            ("look.section.compat", &["+mfg_unlocker"]),
            ("look.section.latency", &["reflex"]),
            ("look.section.blur", &["motion_blur", "motion_blur_limit", "motion_blur_scale"]),
        ],
    ),
];

/// The untested options' tabs, by their keys.
const UNTESTED_TABS: [&str; 4] = ["look.tab.quality", "look.tab.shadows", "look.tab.textures", "look.tab.water"];

fn untested_tab(key: &str) -> usize {
    if key.contains("shadow") || key.starts_with("rt_") {
        1
    } else if key.starts_with("water") || key.starts_with("volumetrics") {
        3
    } else if key.starts_with("tex_")
        || key.contains("lod")
        || key.contains("texture")
        || key.contains("mip")
        || key.contains("cull")
        || key.contains("decoration")
    {
        2
    } else {
        0
    }
}

/// The tabs with the options there are, every option in one of them.
fn tabs(s: &State) -> Vec<Tab> {
    let find = |key: &str| s.opts.iter().position(|o| o.def.key == key);
    let mut placed = vec![false; s.opts.len()];
    let mut tabs: Vec<Tab> = LAYOUT
        .iter()
        .map(|(name, sections)| Tab {
            name,
            sections: sections
                .iter()
                .map(|(title, keys)| Section {
                    title,
                    items: keys
                        .iter()
                        .filter_map(|&k| {
                            if k == "*see" {
                                return Some(Item::See);
                            }
                            if k == "*text" {
                                return Some(Item::Text);
                            }
                            if k == "*heap" {
                                return Some(Item::Heap);
                            }
                            if k == "*restart" {
                                return Some(Item::Restart);
                            }
                            if k == "*export" {
                                return Some(Item::Export);
                            }
                            if k == "*import" {
                                return Some(Item::Import);
                            }
                            if k == "*keyboard_driving" {
                                return Some(Item::KeyboardDriving);
                            }
                            if let Some(key) = k.strip_prefix('+') {
                                return super::extra::start(key).map(Item::Start);
                            }
                            if k == "*console" {
                                return Some(Item::Console);
                            }
                            let o = find(k).filter(|&o| s.opts[o].def.page == Page::Picture)?;
                            placed[o] = true;
                            Some(Item::Opt(o))
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect();
    // Tested options this layout does not name: under "Other", before the
    // tab's last section (the menu's own rows stay at the foot).
    let other: Vec<Item> = (0..s.opts.len())
        .filter(|&o| !placed[o] && s.opts[o].def.page == Page::Picture)
        .map(Item::Opt)
        .collect();
    let at = tabs[0].sections.len().saturating_sub(1);
    tabs[0].sections.insert(at, Section { title: "look.section.other", items: other });
    // The untested options as one tab, a section per category.
    let mut untested: Vec<Vec<Item>> = vec![Vec::new(); UNTESTED_TABS.len()];
    for (o, opt) in s.opts.iter().enumerate() {
        if opt.def.page == Page::Untested {
            untested[untested_tab(opt.def.key)].push(Item::Opt(o));
        }
    }
    tabs.push(Tab {
        name: "look.tab.untested",
        sections: UNTESTED_TABS.iter().zip(untested).map(|(title, items)| Section { title, items }).collect(),
    });
    for t in &mut tabs {
        t.sections.retain(|s| !s.items.is_empty());
    }
    tabs.retain(|t| !t.sections.is_empty());
    tabs
}

fn rows(tab: &Tab) -> Vec<Item> {
    tab.sections.iter().flat_map(|s| s.items.iter().copied()).collect()
}

/// (is_heading, top, bottom) of every line of a tab, in list units.
fn spans(tab: &Tab) -> Vec<(bool, f32, f32)> {
    let mut y = LIST_TOP;
    let mut out = Vec::new();
    for (i, sec) in tab.sections.iter().enumerate() {
        if i > 0 {
            y += 12.0;
        }
        out.push((true, y, y + HEAD_H));
        y += HEAD_H;
        for _ in &sec.items {
            out.push((false, y, y + ROW_H));
            y += ROW_H;
        }
    }
    out
}

/// Moves the previous offset only as far as needed to keep the line, its
/// heading and one row of context in view. Idempotent.
fn scroll_to(prev: f32, sp: &[(bool, f32, f32)], line: usize) -> f32 {
    let Some(&(_, _, bottom)) = sp.get(line) else { return 0.0 };
    let first = if line > 0 && sp[line - 1].0 { line - 1 } else { line };
    let top = sp[first].1;
    let end = sp.last().map_or(LIST_TOP, |l| l.2);
    let mut s = prev;
    if bottom - s > LIST_BOTTOM - ROW_H {
        s = bottom - (LIST_BOTTOM - ROW_H);
    }
    if top - s < LIST_TOP + ROW_H {
        s = top - (LIST_TOP + ROW_H);
    }
    s.clamp(0.0, (end - LIST_BOTTOM).max(0.0))
}

fn t(key: &str) -> &str {
    mindfuckery_core::i18n::text(key)
}

/// An option's choices in the order they are shown and stepped: by their
/// number. The default is not a choice; it stays the first pick.
fn opt_order(opt: &super::Opt) -> Vec<usize> {
    let mut order: Vec<usize> = (0..opt.def.choices.len()).collect();
    order.sort_by(|&a, &b| opt.def.choices[a].value.total_cmp(&opt.def.choices[b].value));
    order
}

/// A start option's values in the order they are shown and stepped: the
/// ones without a number ("auto", "windowed"…) first as kept, the rest by
/// their number. The first kept value is the default.
fn start_order(i: usize) -> Vec<usize> {
    let o = &super::extra::STARTS[i];
    let key = |k: usize| match o.values[k].0.trim().parse::<f64>() {
        Ok(v) => (1u8, v),
        Err(_) => (0u8, f64::NAN),
    };
    let mut order: Vec<usize> = (0..o.values.len()).collect();
    order.sort_by(|&a, &b| key(a).partial_cmp(&key(b)).unwrap_or(std::cmp::Ordering::Equal));
    order
}

/// The row position of an option's pick under `order` (0 is the default).
fn opt_pos(order: &[usize], wanted: Option<usize>) -> usize {
    wanted.map_or(0, |i| order.iter().position(|&x| x == i).map_or(0, |p| p + 1))
}

/// The pick for a row position under `order`.
fn opt_pick(order: &[usize], to: usize) -> Option<usize> {
    to.checked_sub(1).map(|p| order[p])
}

/// Whether the row's value is fixed outside the menu (the environment, the
/// command line): shown, but not changed here.
fn row_locked(s: &State, item: &Item) -> bool {
    match *item {
        Item::Opt(o) => s.opts[o].env.is_some(),
        Item::Start(i) => super::extra::fixed(i),
        Item::Console => menu::console_fixed(),
        _ => false,
    }
}

/// The new look's share of a press: `act`, the actions pressed or repeating.
/// How many values a row has and the index of the one it has, in the order
/// the help lists them; none for a row whose value is not chosen here.
fn values_of(s: &State, item: &Item) -> Option<(usize, usize)> {
    match *item {
        Item::Opt(o) if s.opts[o].env.is_none() => {
            let order = opt_order(&s.opts[o]);
            Some((order.len() + 1, opt_pos(&order, s.opts[o].wanted)))
        }
        Item::Text => Some((TEXTS.len(), TEXTS.iter().position(|t| t.0 == text_size(s).0).unwrap_or(0))),
        Item::Heap => {
            let now = super::extra::asked().or(super::extra::heap().flatten());
            Some((super::extra::HEAPS.len(), super::extra::HEAPS.iter().position(|&mb| Some(mb) == now).unwrap_or(0)))
        }
        Item::Start(i) if !super::extra::fixed(i) => {
            let order = start_order(i);
            let now = super::extra::current(s, i);
            Some((order.len(), order.iter().position(|&x| x == now).unwrap_or(0)))
        }
        Item::See => Some((menu::SEES.len(), menu::SEES.iter().position(|&v| v == menu::see(s)).unwrap_or(0))),
        Item::Console if !menu::console_fixed() => Some((2, usize::from(menu::series_s(s)))),
        _ => None,
    }
}

/// One row back to its default for the tab reset; rows that keep no
/// default here (the heap, the share and restart actions) are left alone.
fn reset_item(s: &mut State, item: Item) {
    match item {
        Item::Opt(o) if s.opts[o].env.is_none() => menu::change(s, o, None),
        Item::Text => menu::set_value(s, "text", None),
        Item::See => menu::set_see(s, menu::SEE_DEFAULT),
        Item::Start(i) if !super::extra::fixed(i) && super::extra::current(s, i) != 0 => super::extra::set(s, i, 0),
        Item::KeyboardDriving => menu::set_keyboard_driving(s, false),
        Item::Console if !menu::console_fixed() && menu::series_s(s) => menu::switch_console(s),
        _ => {}
    }
}

/// The row given its value `to`, an index as [`values_of`] counts.
fn set_to(s: &mut State, item: Item, to: usize) {
    match item {
        Item::Opt(o) => {
            let pick = opt_pick(&opt_order(&s.opts[o]), to);
            if s.opts[o].wanted != pick {
                menu::change(s, o, pick);
            }
        }
        Item::Text => menu::set_value(s, "text", (to != 0).then_some(TEXTS[to].0)),
        Item::Heap => {
            let mb = super::extra::HEAPS[to];
            let now = super::extra::asked().or(super::extra::heap().flatten());
            if Some(mb) != now && !super::extra::set_heap(mb) {
                s.menu.note = Some(t("look.heap.refused").to_owned());
            }
        }
        Item::Start(i) => {
            let to = start_order(i)[to];
            if super::extra::current(s, i) != to {
                super::extra::set(s, i, to);
            }
        }
        Item::See => menu::set_see(s, menu::SEES[to]),
        Item::Console => {
            if (to == 1) != menu::series_s(s) {
                menu::switch_console(s);
            }
        }
        Item::KeyboardDriving => menu::set_keyboard_driving(s, to != 0),
        Item::Restart | Item::Export | Item::Import => {}
    }
}

/// The new look's share of a press: `act`, the actions pressed or repeating.
pub(super) fn act_on(s: &mut State, act: u32) {
    act_inner(s, act);
    let tabs = tabs(s);
    let tab = s.menu.look.tab.min(tabs.len() - 1);
    let sp = spans(&tabs[tab]);
    let row = s.menu.look.row.get(tab).copied().unwrap_or(0);
    s.menu.look.scroll.resize(tabs.len(), 0.0);
    if let Some(line) = sp.iter().enumerate().filter(|(_, l)| !l.0).nth(row).map(|(i, _)| i) {
        s.menu.look.scroll[tab] = scroll_to(s.menu.look.scroll[tab], &sp, line);
    }
}

fn act_inner(s: &mut State, act: u32) {
    let tabs = tabs(s);
    let n = tabs.len();
    s.menu.look.row.resize(n, 0);
    s.menu.look.tab = s.menu.look.tab.min(n - 1);
    let tab = s.menu.look.tab;
    let list = rows(&tabs[tab]);
    let at = s.menu.look.row[tab].min(list.len().saturating_sub(1));
    let armed = s.menu.note.as_deref() == Some(t("look.restart.again"));
    s.menu.note = None;
    // Reset the tab? Yes or no, nothing else.
    if s.menu.look.ask_reset {
        if act & CONFIRM != 0 {
            for item in &list {
                reset_item(s, *item);
            }
            s.menu.look.ask_reset = false;
        } else if act & BACK != 0 {
            s.menu.look.ask_reset = false;
        }
        return;
    }
    // Choosing from the row's list: up and down move, Enter takes, back leaves.
    if let Some(k) = s.menu.look.choosing {
        let Some((n, _)) = list.get(at).and_then(|i| values_of(s, i)) else {
            s.menu.look.choosing = None;
            return;
        };
        if act & UP != 0 {
            s.menu.look.choosing = Some((k + n - 1) % n);
        } else if act & DOWN != 0 {
            s.menu.look.choosing = Some((k + 1) % n);
        } else if act & CONFIRM != 0 {
            s.menu.look.choosing = None;
            set_to(s, list[at], k);
        } else if act & BACK != 0 {
            s.menu.look.choosing = None;
        }
        return;
    }
    if act & UP != 0 {
        s.menu.look.row[tab] = (at + list.len() - 1) % list.len();
    } else if act & DOWN != 0 {
        s.menu.look.row[tab] = (at + 1) % list.len();
    } else if act & PREV_PAGE != 0 {
        s.menu.look.tab = (tab + n - 1) % n;
    } else if act & NEXT_PAGE != 0 {
        s.menu.look.tab = (tab + 1) % n;
    } else if act & RESET_ALL != 0 {
        s.menu.look.ask_reset = true;
    } else if act & CONFIRM != 0
        && let Some((n, now)) = list.get(at).and_then(|i| values_of(s, i))
        && n > 2
    {
        s.menu.look.choosing = Some(now);
    } else if act & (LEFT | RIGHT | CONFIRM | RESET) != 0 {
        let back = act & LEFT != 0;
        match list.get(at) {
            Some(Item::Export) => {
                if act & CONFIRM != 0 {
                    s.menu.note = Some(super::share::export(s));
                }
            }
            Some(Item::Import) => {
                if act & CONFIRM != 0 {
                    s.menu.note = Some(super::share::start_import(s));
                }
            }
            Some(Item::Restart) => {
                if act & CONFIRM != 0 {
                    if !armed {
                        s.menu.note = Some(t("look.restart.again").to_owned());
                    } else if !super::extra::restart() {
                        s.menu.note = Some(t("look.restart.failed").to_owned());
                    }
                }
            }
            Some(Item::Text) => {
                let now = TEXTS.iter().position(|t| t.0 == text_size(s).0).unwrap_or(0);
                let n = TEXTS.len();
                let to = if act & RESET != 0 { 0 } else if back { (now + n - 1) % n } else { (now + 1) % n };
                menu::set_value(s, "text", (to != 0).then_some(TEXTS[to].0));
            }
            Some(Item::Heap) => {
                if act & RESET == 0 {
                    let heaps = super::extra::HEAPS;
                    let now = super::extra::asked().or(super::extra::heap().flatten());
                    let pos = now.and_then(|mb| heaps.iter().position(|&h| h == mb));
                    let to = match pos {
                        Some(i) if back => heaps[(i + heaps.len() - 1) % heaps.len()],
                        Some(i) => heaps[(i + 1) % heaps.len()],
                        None => heaps[if back { heaps.len() - 1 } else { 0 }],
                    };
                    if Some(to) != now && !super::extra::set_heap(to) {
                        s.menu.note = Some(t("look.heap.refused").to_owned());
                    }
                }
            }
            Some(&Item::Start(i)) if super::extra::fixed(i) => {
                s.menu.note = Some(t("look.start.fixed").to_owned());
            }
            Some(&Item::Start(i)) => {
                let order = start_order(i);
                let count = order.len();
                let now = super::extra::current(s, i);
                let at = order.iter().position(|&x| x == now).unwrap_or(0);
                // Reset goes to the default, the first kept value.
                let to = if act & RESET != 0 {
                    order.iter().position(|&x| x == 0).unwrap_or(0)
                } else if back {
                    (at + count - 1) % count
                } else {
                    (at + 1) % count
                };
                let to = order[to];
                if now != to {
                    super::extra::set(s, i, to);
                }
            }
            Some(Item::See) => {
                let now = menu::SEES.iter().position(|&v| v == menu::see(s)).unwrap_or(2);
                let count = menu::SEES.len();
                let to = if act & RESET != 0 {
                    menu::SEE_DEFAULT
                } else {
                    menu::SEES[if back { (now + count - 1) % count } else { (now + 1) % count }]
                };
                menu::set_see(s, to);
            }
            Some(Item::Console) if menu::console_fixed() => {
                s.menu.note = Some(t("look.console.cli").to_owned());
            }
            Some(Item::Console) => {
                if act & RESET == 0 || menu::series_s(s) {
                    menu::switch_console(s);
                }
            }
            Some(&Item::Opt(o)) => match s.opts[o].def.env.filter(|_| s.opts[o].env.is_some()) {
                Some(var) => s.menu.note = Some(mindfuckery_core::i18n::format("menu.note.fixed_by_env", &[&var])),
                None if act & RESET != 0 => menu::change(s, o, None),
                None => {
                    let order = opt_order(&s.opts[o]);
                    let count = order.len() + 1;
                    let now = opt_pos(&order, s.opts[o].wanted);
                    let next = if back { (now + count - 1) % count } else { (now + 1) % count };
                    menu::change(s, o, opt_pick(&order, next));
                }
            },
            Some(Item::KeyboardDriving) => {
                let on = crate::modules::gameinput::mouse::keyboard_driving_wanted();
                let to = if act & RESET != 0 { false } else { !on };
                if to != on {
                    menu::set_keyboard_driving(s, to);
                }
            }
            None => {}
        }
    } else if act & BACK != 0 {
        menu::close(s);
    }
}

/// A row of the list as it is laid out.
#[derive(Clone, Default)]
struct Row {
    label: String,
    value: String,
    /// Greyed out: it does nothing as the others stand, or is fixed outside.
    dim: bool,
    /// Changed here, taken at the next start (the green dot).
    pending: bool,
    /// Taken at the next start whatever it shows (the amber dot).
    start: bool,
    /// Fixed by the environment or the command line (the teal dot).
    env: bool,
    /// The default pick, shown muted ("default (…)", "Auto").
    auto: bool,
    /// An action, not a setting: no steppers, its value in the accent.
    action: bool,
}

/// A line of the list as it is laid out.
#[derive(Clone)]
enum Line {
    Heading(String),
    Row(Row),
}

/// What the picture shows, read from the state under its lock, so that the
/// painting (at the present) needs nothing of it.
#[derive(Clone)]
struct View {
    chinese: bool,
    title: String,
    tabs: Vec<String>,
    tab: usize,
    lines: Vec<Line>,
    /// (is_heading, top, bottom) of each line, and the list's scroll.
    spans: Vec<(bool, f32, f32)>,
    scroll: f32,
    picked: usize,
    help_title: String,
    help_text: String,
    options: Vec<(String, bool)>,
    /// The option the cursor is on while a value is chosen from the list.
    pub(super) choosing: Option<usize>,
    notes: Vec<String>,
    foot_note: Option<String>,
    pad: bool,
    ask_reset: bool,
    see: u8,
    /// The text's own scale (letters and button prompts, not the layout).
    text: f32,
    words: Words,
}

/// The look's own words in the language shown.
#[derive(Clone)]
struct Words {
    options: String,
    buttons: Vec<(String, char)>,
    reset_title: String,
    reset_text: String,
    yes: String,
    no: String,
}

fn upper(text: &str, chinese: bool) -> String {
    if chinese { text.to_owned() } else { text.to_uppercase() }
}

/// The sizes of the new look's text: kept value, message key, scale (as Darner's).
const TEXTS: [(&str, &str, f32); 4] =
    [("small", "look.text.small", 1.0), ("medium", "look.text.medium", 1.12), ("large", "look.text.large", 1.25), ("xlarge", "look.text.xlarge", 1.4)];

fn text_size(s: &State) -> (&'static str, &'static str, f32) {
    let kept = menu::value(s, "text");
    TEXTS.iter().copied().find(|t| Some(t.0) == kept.as_deref()).unwrap_or(TEXTS[0])
}

/// The text size kept in the menu's file, by its name (`small` when none).
pub(super) fn text_name(s: &State) -> &'static str {
    text_size(s).0
}

/// The names of the text sizes, the default first.
pub(super) fn text_names() -> Vec<&'static str> {
    TEXTS.iter().map(|t| t.0).collect()
}

fn heap_name(mb: Option<u32>) -> String {
    match mb {
        Some(mb) => format!("{mb} MiB"),
        None => format!("512 MiB ({})", t("look.heap.driver_default")),
    }
}

fn console_name(series_s: bool) -> &'static str {
    if series_s { "Xbox Series S" } else { "Xbox Series X" }
}

fn view(s: &State) -> View {
    let chinese = mindfuckery_core::i18n::language().starts_with("zh");
    let tabs = tabs(s);
    let tab = s.menu.look.tab.min(tabs.len() - 1);
    let list = rows(&tabs[tab]);
    let at = s.menu.look.row.get(tab).copied().unwrap_or(0).min(list.len().saturating_sub(1));
    let console_words = [console_name(false).to_owned(), console_name(true).to_owned()];
    let mut lines = Vec::new();
    let mut picked = 0;
    let mut n = 0;
    let mut pending_any = false;
    for section in &tabs[tab].sections {
        lines.push(Line::Heading(upper(t(section.title), chinese)));
        for item in &section.items {
            if n == at {
                picked = lines.len();
            }
            n += 1;
            lines.push(match *item {
                Item::Export => Line::Row(Row {
                    label: t("look.share.export.label").to_owned(),
                    value: t("look.share.export.value").to_owned(),
                    action: true,
                    ..Row::default()
                }),
                Item::Import => Line::Row(Row {
                    label: t("look.share.import.label").to_owned(),
                    value: t("look.share.import.value").to_owned(),
                    action: true,
                    ..Row::default()
                }),
                Item::KeyboardDriving => Line::Row(Row {
                    label: t("controls.keyboard_driving.label").to_owned(),
                    value: mindfuckery_core::i18n::text(if crate::modules::gameinput::mouse::keyboard_driving_wanted() {
                        "menu.choice.on"
                    } else {
                        "menu.choice.off"
                    })
                    .to_owned(),
                    ..Row::default()
                }),
                Item::Restart => Line::Row(Row {
                    label: t("look.restart.label").to_owned(),
                    value: t("look.restart.value").to_owned(),
                    action: true,
                    ..Row::default()
                }),
                Item::Text => Line::Row(Row {
                    label: t("look.text.label").to_owned(),
                    value: t(text_size(s).1).to_owned(),
                    ..Row::default()
                }),
                Item::Heap => {
                    let read = super::extra::heap();
                    let pending = super::extra::asked().is_some_and(|a| Some(Some(a)) != read);
                    pending_any |= pending;
                    let shown = super::extra::asked().map(Some).or(read);
                    Line::Row(Row {
                        label: t("look.heap.label").to_owned(),
                        value: shown.map_or_else(|| t("look.heap.unknown").to_owned(), heap_name),
                        dim: read.is_none(),
                        pending,
                        ..Row::default()
                    })
                }
                Item::Start(i) => {
                    let o = &super::extra::STARTS[i];
                    let at = super::extra::current(s, i);
                    let fixed = super::extra::fixed(i);
                    let names: Vec<&str> = o.values.iter().map(|v| super::extra::name(v.1)).collect();
                    Line::Row(Row {
                        label: t(&format!("look.start.{}.label", o.key)).to_owned(),
                        value: names[at].to_owned(),
                        dim: fixed,
                        start: true,
                        env: fixed,
                        ..Row::default()
                    })
                }
                Item::See => Line::Row(Row {
                    label: t("look.see.label").to_owned(),
                    value: format!("{} %", menu::see(s)),
                    ..Row::default()
                }),
                Item::Console => {
                    let chosen = menu::series_s(s);
                    let running = crate::console::current() == crate::console::Console::SeriesS;
                    let pending = !menu::console_fixed() && chosen != running;
                    pending_any |= pending;
                    Line::Row(Row {
                        label: t("look.console.label").to_owned(),
                        value: console_words[usize::from(chosen)].clone(),
                        dim: menu::console_fixed(),
                        pending,
                        start: true,
                        env: menu::console_fixed(),
                        ..Row::default()
                    })
                }
                Item::Opt(o) => {
                    let opt = &s.opts[o];
                    let label = menu::setting_label(opt.def).to_owned();
                    match &opt.env {
                        Some((text, _)) => Line::Row(Row {
                            label,
                            value: text.clone(),
                            dim: true,
                            env: true,
                            ..Row::default()
                        }),
                        None => {
                            let pending = opt.wanted != opt.running && matches!(opt.when(s.live), When::Start(_));
                            pending_any |= pending;
                            let value = with_size(s, opt, opt.wanted, opt.display_text(opt.wanted));
                            Line::Row(Row {
                                label,
                                value,
                                dim: unused(s, opt),
                                pending,
                                auto: opt.wanted.is_none(),
                                ..Row::default()
                            })
                        }
                    }
                }
            });
        }
    }
    let (help_title, help_text, options, mut notes) = match list.get(at) {
        Some(Item::KeyboardDriving) => {
            let on = crate::modules::gameinput::mouse::keyboard_driving_wanted();
            (
                t("controls.keyboard_driving.label").to_owned(),
                t("controls.about.keyboard_driving").to_owned(),
                vec![
                    (t("menu.choice.off").to_owned(), !on),
                    (t("menu.choice.on").to_owned(), on),
                ],
                vec![t("look.console.next").to_owned()],
            )
        }
        Some(Item::Export) => (
            t("look.share.export.label").to_owned(),
            mindfuckery_core::i18n::format("look.share.export.about", &[&super::share::FILE_NAME]),
            Vec::new(),
            vec![t("look.share.effect").to_owned()],
        ),
        Some(Item::Import) => (
            t("look.share.import.label").to_owned(),
            t("look.share.import.about").to_owned(),
            Vec::new(),
            vec![t("look.share.effect").to_owned()],
        ),
        Some(Item::Restart) => (
            t("look.restart.label").to_owned(),
            t("look.restart.about").to_owned(),
            Vec::new(),
            Vec::new(),
        ),
        Some(Item::Text) => (
            t("look.text.label").to_owned(),
            t("look.text.about").to_owned(),
            TEXTS.iter().map(|x| (t(x.1).to_owned(), x.0 == text_size(s).0)).collect(),
            Vec::new(),
        ),
        Some(Item::Heap) => {
            let read = super::extra::heap();
            let mut notes = vec![t("look.heap.admin").to_owned()];
            if read.is_none() {
                notes.push(t("look.heap.unknown").to_owned());
            }
            if let Some(a) = super::extra::asked() {
                notes.push(format!("\t{}", mindfuckery_core::i18n::format("look.heap.asked", &[&heap_name(Some(a))])));
            }
            (
                t("look.heap.label").to_owned(),
                t("look.heap.about").to_owned(),
                super::extra::HEAPS.iter().map(|&mb| (heap_name(Some(mb)), read == Some(Some(mb)))).collect(),
                notes,
            )
        }
        Some(&Item::Start(i)) => {
            let o = &super::extra::STARTS[i];
            let at = super::extra::current(s, i);
            let mut notes = if matches!(o.key, "display_mode" | "graphics_preset") || o.key.starts_with("panel_") {
                Vec::new()
            } else {
                vec![t("look.console.next").to_owned()]
            };
            if super::extra::fixed(i) {
                notes.push(mindfuckery_core::i18n::format("look.start.fixed_by", &[&o.first.unwrap_or("")]));
            }
            // The first kept value is the default; it is marked among them.
            let default_word = t("menu.value.default");
            let options = start_order(i)
                .into_iter()
                .map(|j| {
                    let name = super::extra::name(o.values[j].1);
                    let text = if j == 0 && name != default_word {
                        format!("{name} ({default_word})")
                    } else {
                        name.to_owned()
                    };
                    (text, j == at)
                })
                .collect();
            (
                t(&format!("look.start.{}.label", o.key)).to_owned(),
                t(&format!("look.start.{}.about", o.key)).to_owned(),
                options,
                notes,
            )
        }
        Some(Item::See) => (
            t("look.see.label").to_owned(),
            t("look.see.about").to_owned(),
            menu::SEES.iter().map(|&v| (format!("{v} %"), v == menu::see(s))).collect(),
            Vec::new(),
        ),
        Some(Item::Console) => {
            let chosen = menu::series_s(s);
            let running = crate::console::current() == crate::console::Console::SeriesS;
            let mut notes = vec![t("look.console.next").to_owned()];
            if menu::console_fixed() {
                notes.push(t("look.console.cli").to_owned());
            }
            notes.push(format!("\t{}", mindfuckery_core::i18n::format("menu.status.this_run", &[&console_name(running)])));
            (
                t("look.console.label").to_owned(),
                t("look.console.about").to_owned(),
                vec![(console_words[0].clone(), !chosen), (console_words[1].clone(), chosen)],
                notes,
            )
        }
        Some(&Item::Opt(o)) => {
            let opt = &s.opts[o];
            // The default named for whose it is: the game's or the layer's.
            let layer = opt.def.target.layer_default().is_some();
            let short = mindfuckery_core::i18n::text(if layer { "menu.value.default" } else { "menu.value.title" });
            let shown = opt.display_text(None);
            let whose = t(if layer { "look.default.layer_name" } else { "look.default.title_name" });
            // "Default (MindFuckery): DLSS ...", the value known after a colon.
            let detail = shown.strip_prefix(short).map(str::trim).and_then(|d| d.strip_prefix('(')).and_then(|d| d.strip_suffix(')'));
            let default_text = match detail {
                Some(d) if !d.is_empty() => format!("{whose}: {d}"),
                _ => whose.to_owned(),
            };
            let mut options = vec![(with_size(s, opt, None, default_text), opt.wanted.is_none())];
            options.extend(opt_order(opt).into_iter().map(|i| (with_size(s, opt, Some(i), opt.display_text(Some(i))), opt.wanted == Some(i))));
            let mut notes = Vec::new();
            if matches!(opt.def.key, "scaling_mode" | "upscaler_mode") {
                let (w, h) = output_size(s);
                notes.push(mindfuckery_core::i18n::format("look.res.output", &[&format!("{w} × {h}")]));
                if unused(s, opt) {
                    notes.push(t(if opt.def.key == "scaling_mode" { "look.res.unused_upscaler" } else { "look.res.needs_upscaler" }).to_owned());
                }
            }
            match (&opt.env, opt.def.env) {
                (Some((text, _)), Some(var)) => notes.push(mindfuckery_core::i18n::format("menu.effect.env", &[&var, text])),
                _ => {
                    let when = opt.when(s.live);
                    let soon = matches!(when, When::Now | When::Reset);
                    let running = if opt.wanted != opt.running && !soon {
                        mindfuckery_core::i18n::format("menu.status.this_run", &[&opt.display_text(opt.running)])
                    } else {
                        super::ours_status(opt.def.target)
                    };
                    // A line after a tab: plain help under the pink note, in white.
                    notes.push(format!("{}\t{running}", super::file::when_localized(when)));
                }
            }
            if opt.env.is_none() {
                // What the first value, the default, is.
                let key = if opt.def.target.layer_default().is_some() { "look.default.layer" } else { "look.default.title" };
                notes.push(format!("	{}", t(key)));
            }
            if s.manager.is_none() && opt.def.target.in_block() {
                notes.push(t("menu.status.no_hooks").to_owned());
            }
            (menu::setting_label(opt.def).to_owned(), menu::setting_about(opt.def).to_owned(), options, notes)
        }
        None => (String::new(), String::new(), Vec::new(), Vec::new()),
    };
    if tabs[tab].sections.iter().any(|s| s.title == "look.section.untested") {
        notes.push(format!("\t{}", t("menu.page_about.untested")));
    }
    let foot_note = match &s.menu.note {
        Some(note) => Some(note.clone()),
        None if pending_any => Some(t("look.pending_restart").to_owned()),
        None => None,
    };
    // The foot's buttons for the picked row: what its kind takes. A locked
    // row only goes back; the restart row only selects; the rest step with
    // the arrows, list with Enter when there are more than two values.
    let mut buttons: Vec<(String, char)> = Vec::new();
    let mut push = |key: &str, k: char| buttons.push((upper(t(key), chinese), k));
    match list.get(at) {
        Some(Item::Restart) | None => {
            push("look.foot.select", 'A');
            push("look.foot.back", 'B');
        }
        Some(item) if row_locked(s, item) => {
            push("look.foot.switch_tab", 'T');
            push("look.foot.back", 'B');
        }
        Some(item) => {
            push("look.foot.change", '↔');
            if values_of(s, item).is_some_and(|(n, _)| n > 2) {
                push("look.foot.list", 'A');
            }
            push("look.foot.reset_all", 'Y');
            push("look.foot.reset_default", 'X');
            push("look.foot.switch_tab", 'T');
            push("look.foot.back", 'B');
        }
    }
    View {
        chinese,
        title: t("look.title").to_owned(),
        tabs: tabs.iter().map(|t_| upper(t(t_.name), chinese)).collect(),
        tab,
        lines,
        spans: spans(&tabs[tab]),
        scroll: s.menu.look.scroll.get(tab).copied().unwrap_or(0.0),
        picked,
        help_title: upper(&help_title, chinese),
        help_text,
        options,
        choosing: s.menu.look.choosing,
        notes,
        foot_note,
        pad: s.menu.look.pad,
        ask_reset: s.menu.look.ask_reset,
        see: menu::see(s),
        text: text_size(s).2,
        words: Words {
            options: t("look.options").to_owned(),
            buttons,
            reset_title: upper(t("look.reset.title"), chinese),
            reset_text: t("look.reset.text").to_owned(),
            yes: upper(t("look.reset.yes"), chinese),
            no: upper(t("look.reset.no"), chinese),
        },
    }
}

fn opt_of<'a>(s: &'a State, key: &str) -> Option<&'a super::Opt> {
    s.opts.iter().find(|o| o.def.key == key)
}

/// The value an option has in the file (the environment's first), if any.
fn value_of(opt: &super::Opt) -> Option<f64> {
    match &opt.env {
        Some((_, v)) => Some(*v),
        None => opt.wanted.map(|i| opt.def.choices[i].value),
    }
}

/// The output size chosen (at the next start), else the console's default.
fn output_size(s: &State) -> (u32, u32) {
    match opt_of(s, "resolution").and_then(value_of) {
        Some(v) => mindfuckery_game::settings::size_of(v),
        None if crate::console::current() == crate::console::Console::SeriesS => (1920, 1080),
        None => (3840, 2160),
    }
}

/// Whether DLSS or FSR upscales (the default is the layer's DLSS or FSR).
fn upscaler_on(s: &State) -> bool {
    opt_of(s, "upscaler").and_then(value_of).is_none_or(|v| v != 0.0)
}

/// Whether the option does nothing as the others stand.
fn unused(s: &State, opt: &super::Opt) -> bool {
    match opt.def.key {
        "scaling_mode" => upscaler_on(s),
        "upscaler_mode" => !upscaler_on(s),
        _ => false,
    }
}

/// The render size of a value of the render scale or of the upscaler's mode,
/// after its name: "2/3 · 1280 × 720".
fn with_size(s: &State, opt: &super::Opt, pick: Option<usize>, text: String) -> String {
    let (w, h) = output_size(s);
    let size = match opt.def.key {
        "scaling_mode" => {
            let i = match pick {
                Some(i) => Some(i),
                None => opt.title.map(|v| v as usize),
            };
            i.and_then(|i| opt.def.choices.get(i)).and_then(|c| {
                let (a, b) = c.text.split_once('/')?;
                let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
                Some(((w as f64 * a / b).round() as u32, (h as f64 * a / b).round() as u32))
            })
        }
        "upscaler_mode" => {
            let r = match &opt.env {
                Some((_, v)) => *v,
                None => pick.map_or(0.5, |i| opt.def.choices[i].value),
            };
            let side = |x: u32| (((x as f64 * r) / 16.0).round() as u32 * 16).max(16);
            Some((side(w), side(h)))
        }
        _ => None,
    };
    match size {
        Some((a, b)) => format!("{text} · {a} × {b}"),
        None => text,
    }
}

/// Shows the menu as it stands in the new look, from the next present on.
/// False if it cannot be (the caller shows the classic panel).
pub(super) fn show(s: &State) -> bool {
    if s.opts.is_empty() {
        return false;
    }
    let v = view(s);
    // A first painting here, small, tells whether GDI paints at all —
    // probed once, not on every call.
    static GDI_OK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*GDI_OK.get_or_init(|| paint(&v, 320, 180).is_some()) {
        return false;
    }
    mindfuckery_gpu::overlay::show_painted(Arc::new(move |w, h| paint(&v, w, h)));
    true
}

// ---------------------------------------------------------------- painting

type Rgb = (u8, u8, u8);

// The same green-graphite as the perf panel: a dark box, a green accent,
// teal and amber for the rest.
const BG: Rgb = (15, 21, 17);
const PANEL: Rgb = (26, 36, 30);
const ROW_HI: Rgb = (42, 68, 52);
const BORDER: Rgb = (66, 88, 74);
const DIVIDER: Rgb = (56, 68, 58);
const ACCENT: Rgb = (130, 255, 150);
const TEAL: Rgb = (90, 220, 200);
const AMBER: Rgb = (228, 182, 100);
const TEXT: Rgb = (216, 222, 220);
const LABEL: Rgb = (168, 182, 176);
const MUTED: Rgb = (128, 140, 136);

const TITLE_FACE: &str = "Bahnschrift";
const HEAD_FACE: &str = "Bahnschrift";
const BODY_FACE: &str = "Segoe UI";
const CHINESE_FACE: &str = "Microsoft YaHei UI";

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

#[repr(C)]
struct Pt {
    x: i32,
    y: i32,
}

#[repr(C)]
struct GlyphMetrics {
    black_x: u32,
    black_y: u32,
    origin: Pt,
    inc_x: i16,
    inc_y: i16,
}

#[repr(C)]
struct Fixed {
    fract: u16,
    value: i16,
}

#[repr(C)]
struct Mat2 {
    m11: Fixed,
    m12: Fixed,
    m21: Fixed,
    m22: Fixed,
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
    fn GetGlyphOutlineW(
        hdc: *mut c_void,
        ch: u32,
        format: u32,
        gm: *mut GlyphMetrics,
        size: u32,
        buf: *mut c_void,
        mat: *const Mat2,
    ) -> u32;
    fn SetTextAlign(hdc: *mut c_void, mode: u32) -> u32;
    fn SetTextCharacterExtra(hdc: *mut c_void, extra: i32) -> i32;
    fn GdiFlush() -> i32;
}

const TRANSPARENT: i32 = 1;
const ANTIALIASED_QUALITY: u32 = 4;
const DEFAULT_CHARSET: u32 = 1;
const GGO_METRICS: u32 = 0;
const TA_BASELINE: u32 = 24;
const GDI_ERROR: u32 = u32::MAX;

type Font = (&'static str, u32, i32);

/// A DIB section to paint on: shapes into its pixels, text with GDI as it
/// comes (GDI leaves the alpha byte of the pixels it touched at 0, which
/// [`Canvas::finish`] makes solid).
struct Canvas {
    dc: *mut c_void,
    bitmap: *mut c_void,
    old: *mut c_void,
    bits: *mut u8,
    w: i32,
    h: i32,
    fonts: HashMap<Font, *mut c_void>,
    /// Each font's cap height, for centring text on its middle.
    caps: HashMap<Font, f32>,
    chinese: bool,
}

impl Canvas {
    fn new(w: u32, h: u32, chinese: bool) -> Option<Canvas> {
        let info = BitmapInfo {
            header: BitmapInfoHeader {
                size: size_of::<BitmapInfoHeader>() as u32,
                width: w as i32,
                height: -(h as i32),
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
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, 0, &mut bits, std::ptr::null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            // Untouched pixels stay clear: alpha 1 (alpha 0 marks GDI's letters).
            std::slice::from_raw_parts_mut(bits.cast::<u8>(), w as usize * h as usize * 4)
                .chunks_exact_mut(4)
                .for_each(|p| p[3] = 1);
            SetBkMode(dc, TRANSPARENT);
            SetTextAlign(dc, TA_BASELINE);
            Some(Canvas { dc, bitmap, old, bits: bits.cast(), w: w as i32, h: h as i32, fonts: HashMap::new(), caps: HashMap::new(), chinese })
        }
    }

    fn px(&mut self) -> &mut [u8] {
        // SAFETY: the DIB section's pixels, 4 bytes each, ours while the canvas lives; GDI's
        // drawing so far is finished first.
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize)
        }
    }

    fn font(&mut self, (face, px, weight): Font) -> *mut c_void {
        let face = if self.chinese { CHINESE_FACE } else { face };
        *self.fonts.entry((face, px, weight)).or_insert_with(|| {
            let name: Vec<u16> = face.encode_utf16().chain([0]).collect();
            // SAFETY: a font of our own, deleted in `drop`.
            unsafe { CreateFontW(-(px as i32), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, 0, 0, ANTIALIASED_QUALITY, 0, name.as_ptr()) }
        })
    }

    fn width(&mut self, text: &str, font: Font) -> f32 {
        let f = self.font(font);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = GdiSize { cx: 0, cy: 0 };
        // SAFETY: our DC and font; the text and size are ours.
        unsafe {
            SelectObject(self.dc, f);
            GetTextExtentPoint32W(self.dc, wide.as_ptr(), wide.len() as i32, &mut size);
        }
        size.cx as f32
    }

    /// The font's cap height ('H' top above the baseline), cached.
    fn cap_height(&mut self, font: Font) -> f32 {
        let key = (if self.chinese { CHINESE_FACE } else { font.0 }, font.1, font.2);
        if let Some(&c) = self.caps.get(&key) {
            return c;
        }
        let f = self.font(font);
        let mut gm = GlyphMetrics { black_x: 0, black_y: 0, origin: Pt { x: 0, y: 0 }, inc_x: 0, inc_y: 0 };
        let id = Mat2 {
            m11: Fixed { fract: 0, value: 1 },
            m12: Fixed { fract: 0, value: 0 },
            m21: Fixed { fract: 0, value: 0 },
            m22: Fixed { fract: 0, value: 1 },
        };
        // SAFETY: our DC and font; gm and id live through the call.
        let cap = unsafe {
            SelectObject(self.dc, f);
            if GetGlyphOutlineW(self.dc, 'H' as u32, GGO_METRICS, &mut gm, 0, std::ptr::null_mut(), &id) == GDI_ERROR {
                font.1 as f32 * 0.7
            } else {
                gm.origin.y as f32
            }
        };
        self.caps.insert(key, cap);
        cap
    }

    /// Text with its middle at `mid`: the baseline sits half a cap height
    /// below it, so capitals centre on `mid` whatever the face.
    fn text(&mut self, x: f32, mid: f32, text: &str, font: Font, (r, g, b): Rgb) {
        let f = self.font(font);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let base = mid + self.cap_height(font) / 2.0;
        // SAFETY: our DC and font; the text is ours.
        unsafe {
            SelectObject(self.dc, f);
            SetTextColor(self.dc, u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16);
            TextOutW(self.dc, x.round() as i32, base.round() as i32, wide.as_ptr(), wide.len() as i32);
        }
    }

    /// `text` with `extra` thousandths of an em between its letters.
    fn text_spaced(&mut self, x: f32, mid: f32, text: &str, font: Font, rgb: Rgb, extra: i32) {
        // SAFETY: our DC.
        unsafe { SetTextCharacterExtra(self.dc, extra) };
        self.text(x, mid, text, font, rgb);
        // SAFETY: our DC.
        unsafe { SetTextCharacterExtra(self.dc, 0) };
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

    /// `text` broken into lines no wider than `room`; a single word wider than
    /// `room` is broken by characters, so no line is ever wider than `room`.
    fn wrap(&mut self, text: &str, font: Font, room: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        let cjk = text.chars().any(|c| mindfuckery_core::i18n::char_width(c) > 1);
        let pieces: Vec<String> =
            if cjk { text.chars().map(String::from).collect() } else { text.split_whitespace().map(|w| format!("{w} ")).collect() };
        for p in pieces {
            let next = format!("{line}{p}");
            if !line.is_empty() && self.width(next.trim_end(), font) > room {
                lines.push(line.trim_end().to_owned());
                line = p;
            } else {
                line = next;
            }
            while self.width(line.trim_end(), font) > room {
                let chars: Vec<char> = line.chars().collect();
                let mut n = chars.len().saturating_sub(1);
                while n > 1 && self.width(&chars[..n].iter().collect::<String>(), font) > room {
                    n -= 1;
                }
                if n == 0 || n >= chars.len() {
                    break;
                }
                lines.push(chars[..n].iter().collect::<String>().trim_end().to_owned());
                line = chars[n..].iter().collect();
            }
        }
        if !line.trim().is_empty() {
            lines.push(line.trim_end().to_owned());
        }
        lines
    }

    /// `rgb` over pixel `(x, y)` by `a`; `solid`: the pixel becomes as solid as that much of it.
    fn put(px: &mut [u8], w: i32, h: i32, x: i32, y: i32, (r, g, b): Rgb, a: f32, solid: bool) {
        if x < 0 || y < 0 || x >= w || y >= h || a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        let i = (y * w + x) as usize * 4;
        let p = &mut px[i..i + 4];
        // An untouched pixel (alpha 1, black rgb) takes the colour as is:
        // blending with its black would leave a dark rim on shape edges.
        let (br, bg, bb) = if p[3] == 1 { (r, g, b) } else { (p[2], p[1], p[0]) };
        p[0] = mix(bb, b, a);
        p[1] = mix(bg, g, a);
        p[2] = mix(br, r, a);
        if solid {
            let old = if p[3] == 0 { 255.0 } else { f32::from(p[3]) };
            p[3] = (old + (255.0 - old) * a).round().clamp(1.0, 255.0) as u8;
        }
    }

    fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, rgb: Rgb, a: f32, solid: bool) {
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

    fn gradient(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, left: Rgb, right: Rgb) {
        let (w, h) = (self.w, self.h);
        let px = self.px();
        let span = (x1 - x0).max(1.0);
        for x in (x0.floor() as i32).max(0)..(x1.ceil() as i32).min(w) {
            let t = ((x as f32 + 0.5 - x0) / span).clamp(0.0, 1.0);
            let cx = (x1.min(x as f32 + 1.0) - x0.max(x as f32)).clamp(0.0, 1.0);
            let c = mix_rgb(left, right, t);
            for y in (y0.floor() as i32).max(0)..(y1.ceil() as i32).min(h) {
                let cy = (y1.min(y as f32 + 1.0) - y0.max(y as f32)).clamp(0.0, 1.0);
                Self::put(px, w, h, x, y, c, cx * cy, true);
            }
        }
    }

    fn outline(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, t: f32, rgb: Rgb, a: f32) {
        self.rect(x0, y0, x1, y0 + t, rgb, a, true);
        self.rect(x0, y1 - t, x1, y1, rgb, a, true);
        self.rect(x0, y0 + t, x0 + t, y1 - t, rgb, a, true);
        self.rect(x1 - t, y0 + t, x1, y1 - t, rgb, a, true);
    }

    /// A shape by its signed distance (negative inside) over its box, smoothed at the edge.
    fn shape(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), rgb: Rgb, a: f32, solid: bool, d: impl Fn(f32, f32) -> f32) {
        let (w, h) = (self.w, self.h);
        let px = self.px();
        for y in (y0.floor() as i32 - 1).max(0)..(y1.ceil() as i32 + 1).min(h) {
            for x in (x0.floor() as i32 - 1).max(0)..(x1.ceil() as i32 + 1).min(w) {
                let cover = (0.5 - d(x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0);
                if cover > 0.0 {
                    Self::put(px, w, h, x, y, rgb, a * cover, solid);
                }
            }
        }
    }

    fn disc(&mut self, cx: f32, cy: f32, r: f32, rgb: Rgb) {
        self.shape((cx - r, cy - r, cx + r, cy + r), rgb, 1.0, true, |px, py| ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r);
    }

    fn ring(&mut self, cx: f32, cy: f32, r: f32, t: f32, rgb: Rgb) {
        self.shape((cx - r - t, cy - r - t, cx + r + t, cy + r + t), rgb, 1.0, true, |px, py| {
            (((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r).abs() - t / 2.0
        });
    }

    /// Signed distance to a rounded box (negative inside).
    fn sd_round_box(px: f32, py: f32, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32) -> f32 {
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (qx, qy) = ((px - cx).abs() - (x1 - x0) / 2.0 + r, (py - cy).abs() - (y1 - y0) / 2.0 + r);
        (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
    }

    /// A rounded box, `a` its solidity.
    fn round_rect(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32, rgb: Rgb, a: f32) {
        self.shape((x0, y0, x1, y1), rgb, a, true, |px, py| Self::sd_round_box(px, py, (x0, y0, x1, y1), r));
    }

    /// A left-to-right gradient in a `strip_h`-tall band at a rounded box's
    /// top: its alpha follows the rounded corners, so the band reaches both
    /// side edges and eases out inside the corners instead of stopping short.
    fn edge_gradient(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), rad: f32, strip_h: f32, left: Rgb, right: Rgb) {
        let (w, h) = (self.w, self.h);
        let px = self.px();
        let y1s = y0 + strip_h;
        let span = (x1 - x0).max(1.0);
        for y in (y0.floor() as i32).max(0)..(y1s.ceil() as i32).min(h) {
            for x in (x0.floor() as i32).max(0)..(x1.ceil() as i32).min(w) {
                let px_f = x as f32 + 0.5;
                let py_f = y as f32 + 0.5;
                let cy = (y1s.min(y as f32 + 1.0) - y0.max(y as f32)).clamp(0.0, 1.0);
                let cover = (0.5 - Self::sd_round_box(px_f, py_f, (x0, y0, x1, y1), rad)).clamp(0.0, 1.0);
                let t = ((px_f - x0) / span).clamp(0.0, 1.0);
                Self::put(px, w, h, x, y, mix_rgb(left, right, t), cy * cover, true);
            }
        }
    }

    /// A `t`-wide stroke along a rounded box's edge.
    fn round_outline(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32, t: f32, rgb: Rgb, a: f32) {
        let pad = t / 2.0 + 1.0;
        self.shape((x0 - pad, y0 - pad, x1 + pad, y1 + pad), rgb, a, true, |px, py| {
            Self::sd_round_box(px, py, (x0, y0, x1, y1), r).abs() - t / 2.0
        });
    }

    /// Multiplies every pixel's alpha inside the box by a rounded box's
    /// coverage, so the box's corners turn see-through. GDI's letters
    /// (alpha 0) are left alone: they never reach the box's edge.
    fn round_alpha(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32) {
        let (w, h) = (self.w, self.h);
        let px = self.px();
        for y in (y0.floor() as i32).max(0)..(y1.ceil() as i32).min(h) {
            for x in (x0.floor() as i32).max(0)..(x1.ceil() as i32).min(w) {
                let cover = (0.5 - Self::sd_round_box(x as f32 + 0.5, y as f32 + 0.5, (x0, y0, x1, y1), r)).clamp(0.0, 1.0);
                let i = ((y * w + x) * 4 + 3) as usize;
                let a = px[i];
                if a != 0 {
                    px[i] = (f32::from(a) * cover).round().clamp(1.0, 255.0) as u8;
                }
            }
        }
    }

    /// The picture as RGBA: GDI's letters (alpha left at 0) made solid.
    fn finish(mut self) -> Vec<[u8; 4]> {
        self.px().chunks_exact(4).map(|p| [p[2], p[1], p[0], if p[3] == 0 { 255 } else { p[3] }]).collect()
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: objects created by `new` and `font`, deselected before deletion.
        unsafe {
            SelectObject(self.dc, self.old);
            for &f in self.fonts.values() {
                DeleteObject(f);
            }
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

fn mix(a: u8, b: u8, t: f32) -> u8 {
    (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round().clamp(0.0, 255.0) as u8
}

fn mix_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
    (mix(a.0, b.0, t), mix(a.1, b.1, t), mix(a.2, b.2, t))
}

/// The reference's measures scaled into the picture: `k` reference pixels to one, and the
/// 16:9 area's corner.
#[derive(Clone, Copy)]
struct Geo {
    k: f32,
    ox: f32,
    oy: f32,
    /// The text's own scale ([`TEXTS`]).
    text: f32,
}

impl Geo {
    fn x(&self, v: f32) -> f32 {
        self.ox + v * self.k
    }
    fn y(&self, v: f32) -> f32 {
        self.oy + v * self.k
    }
    fn s(&self, v: f32) -> f32 {
        v * self.k
    }
    fn px(&self, v: f32) -> u32 {
        (v * self.k * self.text).round().max(8.0) as u32
    }
}

// ------------------------------------------------------------- layout
// The box's own units (Darner's 1180 x 700). Everything below is placed
// from these, so a row, the help column and the foot never share a place.
const BOX: (f32, f32, f32, f32) = (370.0, 190.0, 1180.0, 700.0);
const LIST_LEFT: f32 = 24.0;
const LIST_RIGHT: f32 = 760.0;
const LIST_TOP: f32 = 136.0;
const LIST_BOTTOM: f32 = 616.0;
const ROW_H: f32 = 44.0;
const HEAD_H: f32 = 34.0;
const HELP_LEFT: f32 = 800.0;
const HELP_TOP: f32 = 140.0;
const HELP_BOTTOM: f32 = 642.0;
const FOOT_LINE: f32 = 652.0;
const FOOT_GAP: f32 = 30.0;

/// `lines` cut to `max` lines, the last one ending in "…" if any were cut.
fn clip_lines(c: &mut Canvas, mut lines: Vec<String>, max: usize, font: Font, room: f32) -> Vec<String> {
    if lines.len() <= max {
        return lines;
    }
    lines.truncate(max);
    if let Some(last) = lines.last_mut() {
        *last = c.fitted(&format!("{last}…"), font, room);
    }
    lines
}

impl Canvas {
    /// An anti-aliased chevron `<` or `>` (`dir` -1 / +1), `s` its half-size.
    fn chevron(&mut self, cx: f32, cy: f32, s: f32, dir: f32, t: f32, rgb: Rgb) {
        let tip = (cx + dir * s * 0.5, cy);
        let a = (cx - dir * s * 0.5, cy - s);
        let b = (cx - dir * s * 0.5, cy + s);
        let seg = |x: f32, y: f32, p: (f32, f32), q: (f32, f32)| {
            let (dx, dy) = (q.0 - p.0, q.1 - p.1);
            let h = (((x - p.0) * dx + (y - p.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            (x - p.0 - dx * h).hypot(y - p.1 - dy * h)
        };
        self.shape((cx - s * 1.5, cy - s * 1.5, cx + s * 1.5, cy + s * 1.5), rgb, 1.0, true, |x, y| {
            seg(x, y, a, tip).min(seg(x, y, b, tip)) - t / 2.0
        });
    }
}

/// A row's label and control, its middle at box `mid_box` (`geo` is the
/// box's own, so its units are Darner's box units). Steppers (the rows
/// whose value the arrows change) get "<" and ">" chevrons at the right;
/// actions and fixed rows do not. The control takes the room it needs
/// first, the label and the value share what is left.
fn draw_row(c: &mut Canvas, geo: Geo, r: &Row, mid_box: f32, picked: bool, font: Font) {
    let mid = geo.y(mid_box);
    let stepper = !(r.action || r.env);
    let label_x = geo.x(LIST_LEFT + 34.0); // the status dots live in the gutter before it
    let end = geo.x(if stepper { 694.0 } else { LIST_RIGHT - 24.0 });
    if stepper {
        let ink = if picked { ACCENT } else { LABEL };
        c.chevron(geo.x(714.0), mid, geo.s(5.0), -1.0, geo.s(2.0).max(1.5), ink);
        c.chevron(geo.x(742.0), mid, geo.s(5.0), 1.0, geo.s(2.0).max(1.5), ink);
    }
    let gap = geo.s(20.0);
    let avail = (end - label_x - gap).max(geo.s(80.0));
    let (lw, vw) = (c.width(&r.label, font), c.width(&r.value, font));
    let value_room = if lw + vw <= avail { vw } else { (avail - lw).max(avail * 0.4).min(vw) };
    let ink = if r.dim { MUTED } else { TEXT };
    let l = c.fitted(&r.label, font, avail - value_room);
    c.text(label_x, mid, &l, font, ink);
    let v = c.fitted(&r.value, font, value_room);
    let vink = if r.dim { MUTED } else if r.action { ACCENT } else if r.auto { LABEL } else { TEAL };
    c.text_right(end, mid, &v, font, vink);
}

/// A button's word and its key at the foot, ending at `right`. Where it
/// begins. With `draw` false it only measures.
#[allow(clippy::too_many_arguments)]
fn foot_button(c: &mut Canvas, geo: Geo, right: f32, mid: f32, word: &str, key: char, pad: bool, px: u32, draw: bool) -> f32 {
    let r = geo.s(17.0) * geo.text;
    let gap = geo.s(14.0) * geo.text;
    let key_font = (HEAD_FACE, geo.px(19.0), 400);
    let boxed_label = match (key, pad) {
        ('T', true) => Some("LB / RB"),
        ('T', false) => Some("Q / E"),
        (_, true) => None,
        ('A', false) => Some("ENTER"),
        ('X', false) => Some("SPACE"),
        ('Y', false) => Some("F"),
        ('↔', false) => None,
        (_, false) => Some("ESC"),
    };
    let key_w = match boxed_label {
        Some(k) => {
            let key_w = c.width(k, key_font) + geo.s(22.0);
            if draw {
                c.outline(right - key_w, mid - r, right, mid + r, geo.s(2.0).max(1.0), LABEL, 1.0);
                c.text(right - key_w + geo.s(11.0), mid, k, key_font, TEXT);
            }
            key_w
        }
        None => {
            if draw {
                let cx = right - r;
                // Pad buttons take their console colours.
                let tint = match (key, pad) {
                    ('A', true) => (120, 200, 120),
                    ('B', true) => (230, 100, 100),
                    ('X', true) => (100, 150, 230),
                    ('Y', true) => (230, 200, 90),
                    _ => LABEL,
                };
                c.ring(cx, mid, r - geo.s(1.0), geo.s(2.2), tint);
                let k = key.to_string();
                let kf = (HEAD_FACE, geo.px(22.0), 400);
                let kw = c.width(&k, kf);
                c.text(cx - kw / 2.0, mid, &k, kf, if pad { tint } else { TEXT });
            }
            2.0 * r
        }
    };
    let font = (HEAD_FACE, px, 400);
    let ww = c.width(word, font);
    let x = right - key_w - gap - ww;
    if draw {
        c.text(x, mid, word, font, TEXT);
    }
    x
}

/// The width all of `buttons` take side by side at `geo`'s text scale.
fn foot_span(c: &mut Canvas, geo: Geo, buttons: &[(String, char)], pad: bool) -> f32 {
    let px = geo.px(16.0);
    let mut right = 0.0;
    for (word, key) in buttons.iter().rev() {
        right = foot_button(c, geo, right, 0.0, word, *key, pad, px, false) - geo.s(FOOT_GAP);
    }
    (-(right + geo.s(FOOT_GAP))).max(0.0)
}

/// The picture of `v` for an output `w` x `h`: Darner's box — 1180 x 700 of
/// the 1920 x 1080 reference, centred — its ground, frame, tabs, the list on
/// the left and the help on the right. Everything that has a width is
/// measured and fitted into its room before it is placed.
fn paint(v: &View, w: u32, h: u32) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    if w < 64 || h < 36 {
        return None;
    }
    let mut c = Canvas::new(w, h, v.chinese)?;
    let k = (w as f32 / 1920.0).min(h as f32 / 1080.0);
    let geo = Geo { k, ox: (w as f32 - 1920.0 * k) / 2.0, oy: (h as f32 - 1080.0 * k) / 2.0, text: v.text };
    let (bx, by, bw, bh) = BOX;
    // `g` maps the box's own units (Darner's) to the picture.
    let g = Geo { k: geo.k, ox: geo.ox + bx * geo.k, oy: geo.oy + by * geo.k, text: geo.text };
    // The title and the tabs have a fixed room: their text grows a little.
    let cg = Geo { text: g.text.min(1.12), ..g };
    // The box's ground: dark, a shade lighter to the right, see-through as
    // `see` sets (never fully: alpha 0 is what marks GDI's letters); all
    // outside it stays clear.
    {
        let alpha = (255.0 * (1.0 - f32::from(v.see) / 100.0)).round().max(1.0) as u8;
        let (cw, ch) = (c.w, c.h);
        let px = c.px();
        let (x0, x1) = (g.x(0.0).floor() as i32, g.x(bw).ceil() as i32);
        let (y0, y1) = (g.y(0.0).floor() as i32, g.y(bh).ceil() as i32);
        // A 4x4 Bayer dither keeps the gentle BG→PANEL ramp from banding.
        const BAYER: [[f32; 4]; 4] =
            [[0.0, 8.0, 2.0, 10.0], [12.0, 4.0, 14.0, 6.0], [3.0, 11.0, 1.0, 9.0], [15.0, 7.0, 13.0, 5.0]];
        for y in y0.max(0)..y1.min(ch) {
            for x in x0.max(0)..x1.min(cw) {
                let t = (x - x0) as f32 / (x1 - x0).max(1) as f32;
                let d = (BAYER[(y & 3) as usize][(x & 3) as usize] + 0.5) / 16.0 - 0.5;
                let lerp = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t + d).round().clamp(0.0, 255.0) as u8;
                let col = (lerp(BG.0, PANEL.0), lerp(BG.1, PANEL.1), lerp(BG.2, PANEL.2));
                let i = ((y * cw + x) * 4) as usize;
                px[i..i + 4].copy_from_slice(&[col.2, col.1, col.0, alpha]);
            }
        }
    }
    let line_t = g.s(1.5).max(1.0);
    let title_font = (TITLE_FACE, cg.px(32.0), 700);
    let hint_font = (BODY_FACE, cg.px(15.0), 400);
    let key_font = (HEAD_FACE, cg.px(14.0), 700);
    let label_font = (BODY_FACE, g.px(18.0), 400);
    let label_bold = (BODY_FACE, g.px(18.0), 700);
    let help_title_font = (TITLE_FACE, g.px(26.0), 700);
    let help_font = (BODY_FACE, g.px(16.0), 400);
    let help_strong = (BODY_FACE, g.px(16.0), 600);
    let small_font = (BODY_FACE, g.px(14.0), 400);

    // The frame: the top bar's gradient first — it reaches both side edges,
    // easing out inside the rounded corners — then the border stroked over
    // it, so the outline never disappears under the band.
    let rad = g.s(14.0);
    c.edge_gradient((g.x(0.0), g.y(0.0), g.x(bw), g.y(bh)), rad, g.y(4.0) - g.y(0.0), ACCENT, TEAL);
    c.round_outline((g.x(0.0), g.y(0.0), g.x(bw), g.y(bh)), rad, line_t, BORDER, 1.0);

    // The title in the middle, how the box closes at the right; the title
    // keeps clear of the hint.
    let hint_text = format!("{} / F1", if v.pad { "B" } else { "ESC" });
    let hint_w = c.width(&hint_text, hint_font);
    let title_room = (g.s(bw) - 2.0 * (hint_w + g.s(56.0))).max(g.s(120.0));
    let title = c.fitted(&v.title, title_font, title_room);
    let tw = c.width(&title, title_font);
    c.text(g.x(bw / 2.0) - tw / 2.0, g.y(44.0), &title, title_font, TEXT);
    c.text_right(g.x(bw - 36.0), g.y(44.0), &hint_text, hint_font, MUTED);

    // The tabs: equal segments edge to edge; past six they take two rows so
    // the letters stay big. The letters shrink until the longest name fits
    // its segment. The turn keys boxed at both ends.
    let rows = if v.tabs.len() > 8 { 2 } else { 1 };
    let per = v.tabs.len().div_ceil(rows).max(1);
    let (tab_top, tab_h, tab_gap) = if rows == 2 { (70.0, 27.0, 5.0) } else { (78.0, 34.0, 0.0) };
    let key_mid = g.y(if rows == 2 { 112.0 } else { 95.0 });
    let (key_l, key_r) = if v.pad { ("LB", "RB") } else { ("Q", "E") };
    for (kx, kname) in [(30.0, key_l), (bw - 60.0, key_r)] {
        let ky0 = key_mid - g.s(13.0);
        let ky1 = key_mid + g.s(13.0);
        c.round_rect((g.x(kx), ky0, g.x(kx + 30.0), ky1), g.s(5.0), BORDER, 0.9);
        let kw = c.width(kname, key_font);
        c.text(g.x(kx + 15.0) - kw / 2.0, key_mid, kname, key_font, LABEL);
    }
    let (first, last) = (64.0, bw - 64.0);
    let each = (last - first) / per as f32;
    let tab_room = g.s(each - 8.0);
    let mut tab_px = cg.px(26.0);
    let tab_font = loop {
        let f = (TITLE_FACE, tab_px, 700);
        if tab_px <= 11 || v.tabs.iter().all(|name| c.width(name, f) <= tab_room) {
            break f;
        }
        tab_px -= 1;
    };
    for (i, name) in v.tabs.iter().enumerate() {
        let (r, col) = (i / per, i % per);
        let cnt = (v.tabs.len() - r * per).min(per) as f32;
        let each_r = (last - first) / cnt;
        let (x0, x1) = (first + col as f32 * each_r, first + (col + 1) as f32 * each_r);
        let (y0, y1) = (tab_top + r as f32 * (tab_h + tab_gap), tab_top + r as f32 * (tab_h + tab_gap) + tab_h);
        let shown = c.fitted(name, tab_font, g.s(each_r - 8.0));
        let tw = c.width(&shown, tab_font);
        let cx = g.x((x0 + x1) / 2.0);
        c.text(cx - tw / 2.0, g.y((y0 + y1) / 2.0), &shown, tab_font, if i == v.tab { TEXT } else { LABEL });
        if i == v.tab {
            c.rect(g.x(x0 + 10.0), g.y(y1 - 6.0), g.x(x1 - 10.0), g.y(y1 - 3.0), ACCENT, 1.0, true);
        }
    }

    // The list: rows 44 high in Darner's units, headings 34; the scroll is
    // kept between frames, moved only as far as the picked row needs.
    let ys: Vec<(f32, f32)> = v.spans.iter().map(|l| (l.1, l.2)).collect();
    let content_end = ys.last().map_or(LIST_TOP, |l| l.1);
    let scroll = scroll_to(v.scroll, &v.spans, v.picked);
    let scrollable = content_end - LIST_TOP > LIST_BOTTOM - LIST_TOP + 0.5;
    let mut counter = (0, 0);
    for (i, (l, &(y0, y1))) in v.lines.iter().zip(&ys).enumerate() {
        if matches!(l, Line::Row(_)) {
            counter.1 += 1;
            if i == v.picked {
                counter.0 = counter.1;
            }
        }
        let (y0, y1) = (y0 - scroll, y1 - scroll);
        if y0 < LIST_TOP - 0.5 || y1 > LIST_BOTTOM + 0.5 {
            continue;
        }
        // A heading is not left at the foot without its first row.
        if matches!(l, Line::Heading(_)) && ys.get(i + 1).is_some_and(|&(_, next)| next - scroll > LIST_BOTTOM + 0.5) {
            continue;
        }
        let mid_box = (y0 + y1) / 2.0;
        let mid = g.y(mid_box);
        match l {
            Line::Heading(title) => {
                // Small caps with air between the letters and a hairline
                // running to the list's edge.
                let hf = (HEAD_FACE, g.px(15.0), 700);
                let ink = mix_rgb(BG, ACCENT, 0.7);
                let shown = c.fitted(title, hf, g.s(LIST_RIGHT - LIST_LEFT - 60.0));
                let hm = g.y(y1 - 12.0);
                let x = g.x(LIST_LEFT + 16.0);
                c.text_spaced(x, hm, &shown, hf, ink, 2);
                let tw = c.width(&shown, hf) + 2.0 * shown.chars().count() as f32;
                c.rect(x + tw + g.s(14.0), hm, g.x(LIST_RIGHT - 8.0), hm + line_t, DIVIDER, 1.0, true);
            }
            Line::Row(r) => {
                let picked = i == v.picked;
                if picked {
                    // The picked row: a rounded shade with a short accent bar.
                    c.round_rect(
                        (g.x(LIST_LEFT), g.y(y0 + 2.0), g.x(LIST_RIGHT), g.y(y1 - 2.0)),
                        g.s(8.0),
                        ROW_HI,
                        0.9,
                    );
                    c.round_rect(
                        (g.x(LIST_LEFT + 2.0), g.y(y0 + 10.0), g.x(LIST_LEFT + 5.0), g.y(y1 - 10.0)),
                        g.s(1.5),
                        ACCENT,
                        1.0,
                    );
                }
                // The row's marks at the left: changed and waiting for a
                // restart (green), taken at the next start anyway (amber),
                // fixed outside the menu (teal).
                let mut dot = LIST_LEFT + 11.0;
                for (on, ink) in [(r.pending, ACCENT), (r.start, AMBER), (r.env, TEAL)] {
                    if on {
                        c.disc(g.x(dot), mid, g.s(3.5), ink);
                        dot += 8.0;
                    }
                }
                let lf = if picked { label_bold } else { label_font };
                draw_row(&mut c, g, r, mid_box, picked, lf);
            }
        }
    }
    // Where the row picked is in the list, under it at the left: "17 / 24" —
    // only when the list scrolls; the place is plain otherwise.
    if scrollable && counter.0 > 0 {
        let here = counter.0.to_string();
        let rest = format!(" / {}", counter.1);
        let hw = c.width(&here, small_font);
        c.text(g.x(LIST_LEFT + 34.0), g.y(LIST_BOTTOM + 18.0), &here, small_font, TEXT);
        c.text(g.x(LIST_LEFT + 34.0) + hw, g.y(LIST_BOTTOM + 18.0), &rest, small_font, MUTED);
    }
    // More above or below: the track at the list's right, the thumb green.
    if scrollable {
        let total = content_end - LIST_TOP;
        let (bx0, bx1) = (g.x(LIST_RIGHT + 8.0), g.x(LIST_RIGHT + 11.0));
        c.rect(bx0 - g.s(1.0), g.y(LIST_TOP), bx1 + g.s(1.0), g.y(LIST_BOTTOM), BORDER, 0.6, true);
        let shown = (LIST_BOTTOM - LIST_TOP) / total;
        let t0 = LIST_TOP + (LIST_BOTTOM - LIST_TOP) * (scroll / total);
        let t1 = (t0 + (LIST_BOTTOM - LIST_TOP) * shown).min(LIST_BOTTOM);
        c.rect(bx0, g.y(t0), bx1, g.y(t1), ACCENT, 0.9, true);
    }

    // The help on the right: the picked row's name, a line under it, then
    // its words; the choices and the notes below. All of it has to fit
    // between HELP_TOP and HELP_BOTTOM: what does not is cut, the options
    // first (a window around the one the cursor is on), then the words.
    let (hx0, hx1) = (HELP_LEFT, bw - 36.0);
    let room = g.s(hx1 - hx0);
    let head_step = g.s(32.0) * g.text;
    let step = g.s(23.0) * g.text;
    let opt_step = g.s(26.0) * g.text;
    let opts_head = g.s(30.0) * g.text;
    let help_top = g.y(HELP_TOP);
    let help_bottom = g.y(HELP_BOTTOM);

    let title_lines = {
        let l = c.wrap(&v.help_title, help_title_font, room);
        clip_lines(&mut c, l, 2, help_title_font, room)
    };
    let title_h = title_lines.len() as f32 * head_step + g.s(20.0);
    let help_lines = c.wrap(&v.help_text, help_font, room);
    let mut note_lines: Vec<(String, Rgb)> = Vec::new();
    for note in &v.notes {
        // A line after a tab: the warning in amber, the rest plain.
        let (warn, plain) = note.split_once('\t').unwrap_or((note.as_str(), ""));
        for (part, ink) in [(warn, AMBER), (plain, LABEL)] {
            for l in c.wrap(part, help_font, room) {
                note_lines.push((l, ink));
            }
        }
    }
    let opt_rows = if v.options.len() > 1 { v.options.len() } else { 0 };
    let (mut shown_help, mut shown_opts, mut shown_notes) = (help_lines.len(), opt_rows, note_lines.len());
    let needs = |hl: usize, o: usize, nl: usize| {
        title_h
            + hl as f32 * step
            + if o > 0 { g.s(8.0) + opts_head + o as f32 * opt_step } else { 0.0 }
            + if nl > 0 { g.s(6.0) + nl as f32 * step } else { 0.0 }
    };
    let avail = help_bottom - help_top;
    loop {
        if needs(shown_help, shown_opts, shown_notes) <= avail {
            break;
        }
        if shown_opts > opt_rows.min(3) {
            shown_opts -= 1;
        } else if shown_help > help_lines.len().min(2) {
            shown_help -= 1;
        } else if shown_notes > note_lines.len().min(3) {
            shown_notes -= 1;
        } else if shown_opts > opt_rows.min(1) {
            shown_opts -= 1;
        } else if shown_help > help_lines.len().min(1) {
            shown_help -= 1;
        } else if shown_notes > note_lines.len().min(1) {
            shown_notes -= 1;
        } else {
            break;
        }
    }

    let mut hy = help_top;
    for l in &title_lines {
        c.text(g.x(hx0), hy + head_step / 2.0, l, help_title_font, TEXT);
        hy += head_step;
    }
    c.gradient(g.x(hx0), hy + g.s(2.0), g.x(hx1), hy + g.s(2.0) + line_t, ACCENT, TEAL);
    hy += g.s(20.0);
    for l in clip_lines(&mut c, help_lines.clone(), shown_help, help_font, room) {
        if hy + step > help_bottom + 0.5 {
            break;
        }
        c.text(g.x(hx0), hy + step / 2.0, &l, help_font, LABEL);
        hy += step;
    }
    if shown_opts > 0 {
        hy += g.s(8.0);
        let focus = v.choosing.unwrap_or_else(|| v.options.iter().position(|o| o.1).unwrap_or(0)).min(opt_rows - 1);
        let from = (focus + 1).saturating_sub(shown_opts).min(opt_rows - shown_opts);
        let head = if shown_opts < opt_rows {
            format!("{} · {} / {}", v.words.options, focus + 1, opt_rows)
        } else {
            v.words.options.clone()
        };
        let head = c.fitted(&head, help_strong, room);
        c.text(g.x(hx0), hy + opts_head * 0.4, &head, help_strong, TEXT);
        hy += opts_head;
        for n in from..from + shown_opts {
            if hy + opt_step > help_bottom + 0.5 {
                break;
            }
            let (o, current) = &v.options[n];
            if v.choosing == Some(n) {
                c.rect(g.x(hx0), hy, g.x(hx1), hy + opt_step - g.s(2.0), ROW_HI, 0.9, true);
                c.rect(g.x(hx0), hy, g.x(hx0 + 3.0), hy + opt_step - g.s(2.0), ACCENT, 1.0, true);
            }
            let f = if *current { help_strong } else { help_font };
            let shown = c.fitted(o, f, room - g.s(14.0));
            c.text(g.x(hx0 + 14.0), hy + opt_step / 2.0, &shown, f, if *current { TEAL } else { LABEL });
            hy += opt_step;
        }
    }
    if shown_notes > 0 {
        hy += g.s(6.0);
        let mut notes: Vec<(String, Rgb)> = note_lines[..shown_notes].to_vec();
        if shown_notes < note_lines.len() {
            if let Some(last) = notes.last_mut() {
                last.0 = c.fitted(&format!("{}…", last.0), help_font, room);
            }
        }
        for (l, ink) in &notes {
            if hy + step > help_bottom + 0.5 {
                break;
            }
            c.text(g.x(hx0), hy + step / 2.0, l, help_font, *ink);
            hy += step;
        }
    }

    // The foot: the note at the left, the buttons at the right. The buttons
    // shrink (down to 72%) until they take at most three quarters of the
    // foot; the note takes the rest, in two lines at most.
    c.rect(g.x(24.0), g.y(FOOT_LINE), g.x(bw - 24.0), g.y(FOOT_LINE) + line_t, DIVIDER, 1.0, true);
    let foot_mid = g.y((FOOT_LINE + bh) / 2.0);
    let budget = g.s(bw - 72.0) * 0.74;
    let mut fs = g.text.min(1.12);
    let fg = loop {
        let fg = Geo { text: fs, ..g };
        if fs <= 0.72 || foot_span(&mut c, fg, &v.words.buttons, v.pad) <= budget {
            break fg;
        }
        fs -= 0.04;
    };
    let foot_px = fg.px(16.0);
    let mut right = g.x(bw - 36.0);
    for (word, key) in v.words.buttons.iter().rev() {
        right = foot_button(&mut c, fg, right, foot_mid, word, *key, v.pad, foot_px, true);
        right -= g.s(FOOT_GAP);
    }
    if let Some(note) = &v.foot_note {
        let nf = (BODY_FACE, fg.px(14.0), 400);
        let room = right - g.x(40.0);
        if room > g.s(60.0) {
            let lines = c.wrap(note, nf, room);
            let lines = clip_lines(&mut c, lines, 2, nf, room);
            let lh = g.s(19.0) * fg.text;
            let top = foot_mid - lh * (lines.len() as f32 - 1.0) / 2.0;
            for (i, l) in lines.iter().enumerate() {
                c.text(g.x(40.0), top + i as f32 * lh, l, nf, AMBER);
            }
        }
    }

    // Reset the tab? Over the box only, not over the game around it.
    if v.ask_reset {
        // The scrim and its frame are rounded like the box's, so the
        // corners stay consistent instead of squaring off under it.
        c.round_rect((g.x(0.0), g.y(0.0), g.x(bw), g.y(bh)), rad, BG, 0.88);
        c.round_outline((g.x(0.0), g.y(0.0), g.x(bw), g.y(bh)), rad, line_t, BORDER, 1.0);
        let dg = Geo { text: g.text.min(1.12), ..g };
        let big = (HEAD_FACE, dg.px(40.0), 700);
        let body = (BODY_FACE, dg.px(16.0), 400);
        let cx = g.x(bw / 2.0);
        let title_room = g.s(720.0);
        let tl = c.wrap(&v.words.reset_title, big, title_room);
        let tl = clip_lines(&mut c, tl, 2, big, title_room);
        let tstep = g.s(46.0) * dg.text;
        let mut yy = g.y(190.0);
        for l in &tl {
            let lw = c.width(l, big);
            c.text(cx - lw / 2.0, yy, l, big, TEXT);
            yy += tstep;
        }
        let ly = yy - tstep + g.s(22.0) * dg.text;
        c.gradient(cx - g.s(140.0), ly, cx + g.s(140.0), ly + line_t, ACCENT, TEAL);
        let body_room = g.s(600.0);
        let bl = c.wrap(&v.words.reset_text, body, body_room);
        let bl = clip_lines(&mut c, bl, 5, body, body_room);
        let lh = g.s(26.0) * dg.text;
        let mut ty = ly + g.s(30.0) * dg.text;
        for l in &bl {
            let lw = c.width(l, body);
            c.text(cx - lw / 2.0, ty, l, body, LABEL);
            ty += lh;
        }
        let pair = [(v.words.yes.clone(), 'A'), (v.words.no.clone(), 'B')];
        let span = foot_span(&mut c, dg, &pair, v.pad);
        let by = g.y(bh - 90.0);
        let dpx = dg.px(16.0);
        let mut right = cx + span / 2.0;
        for (word, key) in pair.iter().rev() {
            right = foot_button(&mut c, dg, right, by, word, *key, v.pad, dpx, true);
            right -= g.s(FOOT_GAP);
        }
    }
    // The box's corners are see-through, a little rounded.
    c.round_alpha((g.x(0.0), g.y(0.0), g.x(bw), g.y(bh)), g.s(14.0));
    Some((w, h, c.finish()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untested_tabs() {
        assert_eq!(untested_tab("shadow_soft_shadows"), 1);
        assert_eq!(untested_tab("rt_local_shadows"), 1);
        assert_eq!(untested_tab("water_quality"), 3);
        assert_eq!(untested_tab("tex_lod_scale_hd"), 2);
        assert_eq!(untested_tab("lighting_quality"), 0);
    }

    fn sample(ask_reset: bool) -> View {
        let row = |label: &str| Line::Row(Row {
            label: label.into(),
            value: "b".into(),
            ..Row::default()
        });
        View {
            chinese: false,
            title: "MINDFUCKERY SETTINGS".into(),
            tabs: (0..7).map(|i| format!("TAB NUMBER {i}")).collect(),
            tab: 5,
            lines: vec![Line::Heading("H".into()), row("one"), row("two")],
            spans: vec![(true, 136.0, 170.0), (false, 170.0, 214.0), (false, 214.0, 258.0)],
            scroll: 0.0,
            picked: 1,
            help_title: "T".into(),
            help_text: "some help text that wraps".into(),
            options: vec![("a".into(), true), ("b".into(), false)],
            choosing: None,
            notes: vec!["note\tplain".into()],
            foot_note: Some("pending".into()),
            pad: false,
            ask_reset,
            see: 20,
            text: 1.0,
            words: Words {
                options: "Options".into(),
                buttons: vec![("CHANGE".to_owned(), '↔'), ("RESET ALL".to_owned(), 'Y'), ("RESET".to_owned(), 'X'), ("TAB".to_owned(), 'T'), ("SELECT".to_owned(), 'A'), ("BACK".to_owned(), 'B')],
                reset_title: "RESET?".into(),
                reset_text: "text".into(),
                yes: "YES".into(),
                no: "NO".into(),
            },
        }
    }

    #[test]
    fn paints() {
        for ask in [false, true] {
            let (w, h, px) = paint(&sample(ask), 1280, 720).expect("painted");
            assert_eq!(px.len(), (w * h) as usize);
            assert!(px.iter().any(|p| p[3] == 255));
        }
        // The background is see-through.
        let (_, _, px) = paint(&sample(false), 1280, 720).unwrap();
        assert!(px.iter().any(|p| p[3] == 204));
        // Outside the box stays clear.
        assert!(px[0][3] <= 1 && px[px.len() - 1][3] <= 1);
    }

    /// A picture of the look in `MINDFUCKERY_MENU_SHOT` (a .ppm file), to compare with Darner's.
    #[test]
    #[ignore = "writes a picture; run with MINDFUCKERY_MENU_SHOT"]
    fn look_picture() {
        let Some(path) = std::env::var_os("MINDFUCKERY_MENU_SHOT") else { return };
        let (w, h, px) = paint(&sample(false), 1920, 1080).unwrap();
        let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
        for p in &px {
            ppm.extend_from_slice(&p[..3]);
        }
        std::fs::write(&path, ppm).unwrap();
        // The same picture with its alpha, raw BGRA, for compositing previews.
        let rgba = std::path::PathBuf::from(&path).with_extension("rgba");
        let mut raw = Vec::with_capacity(px.len() * 4);
        for p in &px {
            raw.extend_from_slice(p);
        }
        std::fs::write(rgba, raw).unwrap();
    }
}
