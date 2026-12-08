//! Every setting the F1 menu offers, as rows of the launcher's settings
//! page: the title's `settings.ini` keys, the menu's own `menu_style.ini`
//! keys, `controls.ini`'s mouse and camera lines, and NVIDIA's shader
//! heap. Each row knows its file, its values and how a kept value maps
//! back to a selection, so the launcher, the share text and the sync
//! all speak one table.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use mindfuckery_game::settings::{Page, SETTINGS, Setting};

/// A group of rows on the page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    /// Start options: console, budgets, window, prompts, mouse.
    Launch,
    /// The title's own graphics settings (`[picture]` of `settings.ini`).
    Graphics,
    /// The untested quality fields (`[untested]` of `settings.ini`).
    Untested,
}

/// Where a row's value is kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Backing {
    /// `settings.ini`, under the key's page section.
    Game,
    /// `menu_style.ini`, the menu's own flat file.
    Menu,
    /// `controls.ini`.
    Controls,
    /// NVIDIA's shader heap (driver profile; applied at launch).
    Heap,
}

/// One row of the table as declared.
struct Spec {
    /// The file key; unique across the three ini files.
    key: &'static str,
    section: Section,
    /// The Russian label shown.
    label: &'static str,
    backing: Backing,
    /// Kept values for Menu/Controls/Heap rows: (file value, shown label).
    /// An empty file value removes the key.
    values: &'static [(&'static str, &'static str)],
    /// The kept value a missing key means.
    default: &'static str,
    /// The environment variable that fixes the row, if any.
    env: Option<&'static str>,
}

/// A row with its `settings.ini` table entry resolved.
pub struct Row {
    spec: Spec,
    /// The game's settings-table entry (Game backing only).
    pub setting: Option<&'static Setting>,
}

const fn g(key: &'static str, label: &'static str, section: Section) -> Spec {
    Spec { key, section, label, backing: Backing::Game, values: &[], default: "default", env: None }
}

const fn v(
    key: &'static str,
    section: Section,
    label: &'static str,
    backing: Backing,
    values: &'static [(&'static str, &'static str)],
    default: &'static str,
    env: Option<&'static str>,
) -> Spec {
    Spec { key, section, label, backing, values, default, env }
}

const OFF_ON: &[(&str, &str)] = &[("0", "Выкл"), ("1", "Вкл")];

/// Streamed-memory and card budgets: auto plus every step of 512 MiB the
/// old steppers walked, plus the round values the F1 menu offers.
const BUDGETS: &[(&str, &str)] = &[
    ("", "Авто"),
    ("512", "512 МБ"), ("1024", "1024 МБ"), ("1536", "1536 МБ"), ("2000", "2000 МБ"),
    ("2048", "2048 МБ"), ("2560", "2560 МБ"), ("3000", "3000 МБ"), ("3072", "3072 МБ"),
    ("3200", "3200 МБ"), ("3584", "3584 МБ"), ("4000", "4000 МБ"), ("4096", "4096 МБ"), ("4608", "4608 МБ"),
    ("5000", "5000 МБ"), ("5120", "5120 МБ"), ("5632", "5632 МБ"), ("6000", "6000 МБ"),
    ("6144", "6144 МБ"), ("6656", "6656 МБ"), ("7168", "7168 МБ"), ("7680", "7680 МБ"),
    ("8192", "8192 МБ"), ("8704", "8704 МБ"), ("9216", "9216 МБ"), ("9728", "9728 МБ"),
    ("10240", "10240 МБ"), ("10752", "10752 МБ"), ("11264", "11264 МБ"), ("11776", "11776 МБ"),
    ("12288", "12288 МБ"), ("12800", "12800 МБ"), ("13312", "13312 МБ"), ("13824", "13824 МБ"),
    ("14336", "14336 МБ"), ("14848", "14848 МБ"), ("15360", "15360 МБ"), ("15872", "15872 МБ"),
    ("16384", "16384 МБ"),
];

const CONSOLE: &[(&str, &str)] = &[("series-x", "Series X"), ("series-s", "Series S")];
const PROMPTS: &[(&str, &str)] =
    &[("auto", "Авто"), ("xbox", "Xbox"), ("playstation", "PlayStation"), ("keys", "Клавиши")];
const SENS: &[(&str, &str)] = &[
    ("0.25", "0.25"), ("0.5", "0.5"), ("0.75", "0.75"), ("1", "1"),
    ("1.25", "1.25"), ("1.5", "1.5"), ("2", "2"), ("3", "3"),
];
const AUTO_CENTER: &[(&str, &str)] = &[("1", "Вкл"), ("auto", "Авто"), ("0", "Выкл")];
const HEAP: &[(&str, &str)] = &[("", "По умолчанию"), ("1024", "1024 МиБ"), ("2048", "2048 МиБ"), ("4095", "4095 МиБ")];
const SEE: &[(&str, &str)] = &[
    ("0", "0 %"), ("10", "10 %"), ("20", "20 %"), ("30", "30 %"), ("40", "40 %"),
    ("50", "50 %"), ("60", "60 %"), ("70", "70 %"), ("80", "80 %"),
];
const TEXT: &[(&str, &str)] =
    &[("small", "Мелкий"), ("medium", "Средний"), ("large", "Крупный"), ("xlarge", "Огромный")];
const WINDOW: &[(&str, &str)] = &[("windowed", "Оконный"), ("borderless", "Без рамки")];
const LISTED: &[(&str, &str)] =
    &[("all", "Все"), ("drawn", "Только рисованные"), ("none", "Без прогрева")];

use Section::{Graphics, Launch, Untested};

/// Every row, in page order: launch options, the tested picture
/// settings, then the untested quality fields — the F1 menu's own order.
static SPECS: &[Spec] = &[
    // ---------------------------------------------------------- launch
    v("console", Launch, "Консоль", Backing::Menu, CONSOLE, "series-x", None),
    v("stream_budget", Launch, "Потоковая память", Backing::Menu, BUDGETS, "", None),
    v("card_budget", Launch, "Видеопамять", Backing::Menu, BUDGETS, "", None),
    v("heap", Launch, "Шейдерная куча NVIDIA", Backing::Heap, HEAP, "", None),
    v("display_mode", Launch, "Режим окна", Backing::Menu, WINDOW, "windowed", Some("MINDFUCKERY_DISPLAY_MODE")),
    v("stretch", Launch, "Растяжение картинки", Backing::Menu, OFF_ON, "0", Some("MINDFUCKERY_STRETCH")),
    v("prompts", Launch, "Подсказки кнопок", Backing::Menu, PROMPTS, "auto", Some("MINDFUCKERY_PROMPTS")),
    v("ds_triggers", Launch, "Триггеры DualShock", Backing::Menu, OFF_ON, "0", Some("MINDFUCKERY_DS_TRIGGERS")),
    v("mfg_unlocker", Launch, "MFG Unlocker", Backing::Menu, OFF_ON, "0", Some("MINDFUCKERY_MFG_UNLOCKER")),
    v("perf_overlay", Launch, "Оверлей производительности", Backing::Menu, OFF_ON, "0", Some("MINDFUCKERY_PERF_OVERLAY")),
    v("advisor", Launch, "Советник запуска", Backing::Menu, &[("1", "Вкл"), ("0", "Выкл")], "1", Some("MINDFUCKERY_NO_ADVISOR")),
    v("listed", Launch, "Прогрев пайплайнов", Backing::Menu, LISTED, "all", Some("MINDFUCKERY_LISTED")),
    v("see", Launch, "Прозрачность меню", Backing::Menu, SEE, "20", None),
    v("text", Launch, "Размер текста меню", Backing::Menu, TEXT, "small", None),
    v("sensitivity", Launch, "Чувствительность мыши", Backing::Controls, SENS, "1", Some("MINDFUCKERY_MOUSE_SENS")),
    v("invert_y", Launch, "Инверсия Y", Backing::Controls, OFF_ON, "0", Some("MINDFUCKERY_MOUSE_INVERT_Y")),
    v("wheel_invert", Launch, "Инверсия колеса", Backing::Controls, OFF_ON, "0", Some("MINDFUCKERY_WHEEL_SCROLL_INVERT")),
    v("vehicle_auto_center", Launch, "Автоцентрирование камеры", Backing::Controls, AUTO_CENTER, "1", Some("MINDFUCKERY_VEHICLE_AUTO_CENTER")),
    // ------------------------------------------------------- graphics
    g("language", "Язык", Graphics),
    g("resolution", "Разрешение", Graphics),
    g("frame_rate", "Лимит кадров", Graphics),
    g("upscaler", "Апскейлер", Graphics),
    g("upscaler_mode", "Режим апскейлера", Graphics),
    g("upscaler_sharpening", "Резкость апскейлера", Graphics),
    g("hud_placement", "Положение HUD", Graphics),
    g("hud_scale", "Масштаб HUD", Graphics),
    g("exposure", "Экспозиция", Graphics),
    g("frame_generation", "Генерация кадров", Graphics),
    g("frame_generator", "Генератор кадров", Graphics),
    g("reflex", "NVIDIA Reflex", Graphics),
    g("texture_detail", "Детализация текстур", Graphics),
    g("nvapi_cvv", "NVIDIA CVV", Graphics),
    g("first_person", "Вид от первого лица", Graphics),
    g("scaling_mode", "Масштаб рендера (титул)", Graphics),
    g("taa", "Temporal AA", Graphics),
    g("motion_blur", "Размытие движения", Graphics),
    g("motion_blur_limit", "Лимит размытия", Graphics),
    g("motion_blur_scale", "Сила размытия", Graphics),
    g("gamma", "Гамма", Graphics),
    g("sync_interval", "Интервал синхронизации", Graphics),
    // ------------------------------------------------------- untested
    g("desired_fps", "Желаемый FPS", Untested),
    g("directional_shadow_quality", "Тени солнца", Untested),
    g("global_illumination_quality", "Глобальное освещение", Untested),
    g("graphics_quality_preset", "Пресет качества", Untested),
    g("lighting_quality", "Освещение", Untested),
    g("local_shadow_quality", "Локальные тени", Untested),
    g("mirror_quality", "Зеркала", Untested),
    g("particle_quality", "Частицы", Untested),
    g("reflection_quality", "Отражения", Untested),
    g("subsurface_scatter_quality", "Подповерхностное рассеивание", Untested),
    g("tessellation", "Тесселяция", Untested),
    g("texture_quality", "Качество текстур", Untested),
    g("volumetrics_quality", "Объёмные эффекты", Untested),
    g("water_quality", "Вода", Untested),
    g("async_compute_enabled", "Асинхронные вычисления", Untested),
    g("alpha_transmission", "Пропускание света", Untested),
    g("bvh_quality", "Качество структур RT", Untested),
    g("damage_models_enabled", "Модели повреждений", Untested),
    g("decal_quality", "Декали", Untested),
    g("decoration_resolution_shift", "Сдвиг декораций", Untested),
    g("deepsurface_quality", "Глубокие поверхности", Untested),
    g("directional_screen_space_shadow_quality", "SS-тени солнца", Untested),
    g("fur_display_quality", "Мех", Untested),
    g("grass_lod", "Дальность травы", Untested),
    g("hair_gpu_memory_budget", "Бюджет памяти волос", Untested),
    g("hair_simulation_quality", "Симуляция волос", Untested),
    g("lod_scale", "Дальность объектов", Untested),
    g("tex_lod_scale_global", "Дальность текстур (все)", Untested),
    g("tex_lod_scale_mat_high", "Дальность текстур (высокие)", Untested),
    g("tex_lod_scale_mat_med", "Дальность текстур (средние)", Untested),
    g("tex_lod_scale_mat_low", "Дальность текстур (низкие)", Untested),
    g("tex_lod_scale_buildings", "Дальность текстур (здания)", Untested),
    g("tex_lod_scale_objects", "Дальность текстур (объекты)", Untested),
    g("tex_lod_scale_hd", "Дальность текстур (HD)", Untested),
    g("tex_lod_scale_orphan_hd", "Дальность текстур (одиночн. HD)", Untested),
    g("tex_lod_scale_lod", "Дальность текстур (дальние)", Untested),
    g("tex_lod_scale_slod1", "Дальность текстур (дальние 1)", Untested),
    g("tex_lod_scale_slod2", "Дальность текстур (дальние 2)", Untested),
    g("tex_lod_scale_slod3", "Дальность текстур (дальние 3)", Untested),
    g("tex_lod_scale_slod4", "Дальность текстур (дальние 4)", Untested),
    g("small_cull_threshold", "Порог отсечения мелких", Untested),
    g("max_tex_upgrades_per_frame", "Обновлений текстур за кадр", Untested),
    g("texture_streaming_quality", "Качество стриминга текстур", Untested),
    g("lens_flares_screen_res_div_exponent", "Разрешение бликов", Untested),
    g("ped_max_texture_quality", "Текстуры людей (лимит)", Untested),
    g("ped_prop_max_texture_quality", "Текстуры пропсов людей", Untested),
    g("pom_quality", "Parallax occlusion", Untested),
    g("rt_directional_shadows", "RT-тени солнца", Untested),
    g("rt_local_shadows", "RT-тени локальные", Untested),
    g("rt_lod_light_shadows", "RT-дальние источники", Untested),
    g("rt_dynamic_shadows", "RT-тени движущихся", Untested),
    g("shadow_alpha_shadow_quality", "Тени прозрачных", Untested),
    g("shadow_alpha_tinted_shadows", "Оттенённые тени", Untested),
    g("shadow_grass_shadows", "Тени травы", Untested),
    g("shadow_long_shadows", "Длинные тени", Untested),
    g("shadow_particle_shadows", "Тени частиц", Untested),
    g("shadow_soft_shadows", "Мягкие тени", Untested),
    g("sharpen_intensity", "Резкость (доп.)", Untested),
    g("ssro_sample_count", "Сэмплы SSR/SSAO", Untested),
    g("transfer_queues_enabled", "Очереди передачи", Untested),
    g("tree_quality", "Деревья", Untested),
    g("tree_tessellation_enabled", "Тесселяция деревьев", Untested),
    g("imposter_quality", "Импостеры", Untested),
    g("vehicle_lod_bias", "Детализация транспорта", Untested),
    g("vehicle_max_texture_quality", "Текстуры транспорта (лимит)", Untested),
    g("vehicle_hd_count", "HD-транспорт", Untested),
    g("volumetrics_lighting_quality", "Свет объёмных эффектов", Untested),
    g("volumetrics_raymarch_resolution_unclamped", "Полное разрешение объёмных", Untested),
    g("water_lighting_quality", "Свет воды", Untested),
    g("water_reflection_res_x", "Отражение воды (ширина)", Untested),
    g("water_reflection_res_y", "Отражение воды (высота)", Untested),
    g("water_reflection_ssr", "SSR на воде", Untested),
    g("water_simulation_quality", "Симуляция воды", Untested),
    g("water_surface_wave_sim_quality", "Симуляция волн", Untested),
    g("water_tessellation_quality", "Тесселяция воды", Untested),
    g("weapon_max_texture_quality", "Текстуры оружия (лимит)", Untested),
    g("world_height_shadow_quality", "Тени карты высот", Untested),
    g("map_msaa", "MSAA карты", Untested),
    g("vrs_enabled", "Variable-rate shading", Untested),
    g("timecycle_quality", "Качество времени суток", Untested),
    g("manual_mip_bias", "Сдвиг mip-текстур", Untested),
];

static ROWS: LazyLock<Vec<Row>> = LazyLock::new(|| {
    SPECS
        .iter()
        .map(|spec| Row {
            setting: if spec.backing == Backing::Game {
                SETTINGS.iter().find(|s| s.key == spec.key && s.page == spec_page(spec))
            } else {
                None
            },
            spec: Spec {
                key: spec.key,
                section: spec.section,
                label: spec.label,
                backing: spec.backing,
                values: spec.values,
                default: spec.default,
                env: spec.env,
            },
        })
        .collect()
});

fn spec_page(spec: &Spec) -> Page {
    match spec.section {
        Section::Graphics => Page::Picture,
        Section::Untested => Page::Untested,
        Section::Launch => Page::Picture,
    }
}

/// Every row, in page order.
pub fn rows() -> &'static [Row] {
    &ROWS
}

/// The row's index by its file key.
pub fn index_of(key: &str) -> Option<usize> {
    ROWS.iter().position(|r| r.key() == key)
}

impl Row {
    pub fn key(&self) -> &'static str {
        self.spec.key
    }
    pub fn section(&self) -> Section {
        self.spec.section
    }
    pub fn label(&self) -> &'static str {
        self.spec.label
    }
    pub fn backing(&self) -> Backing {
        self.spec.backing
    }

    /// How many values the row steps through.
    pub fn count(&self) -> usize {
        match self.spec.backing {
            Backing::Game => self.setting.map_or(1, |s| sorted(s).len() + 1),
            _ => self.spec.values.len(),
        }
    }

    /// The choice order of a game setting: by value, like the F1 menu.
    fn order(&self) -> Vec<usize> {
        self.setting.map_or_else(Vec::new, sorted)
    }

    /// What the row shows for a selection.
    pub fn display(&self, sel: usize) -> String {
        match self.spec.backing {
            Backing::Game => {
                if sel == 0 {
                    return "По умолчанию".to_owned();
                }
                self.order()
                    .get(sel - 1)
                    .and_then(|&i| self.setting.map(|s| s.choices[i].text))
                    .unwrap_or("?")
                    .to_owned()
            }
            _ => self
                .spec
                .values
                .get(sel)
                .map_or_else(|| "?".to_owned(), |v| v.1.to_owned()),
        }
    }

    /// The value written to the row's file; `None` removes the key.
    pub fn file_value(&self, sel: usize) -> Option<String> {
        match self.spec.backing {
            Backing::Game => {
                if sel == 0 {
                    return Some("default".to_owned());
                }
                self.order()
                    .get(sel - 1)
                    .and_then(|&i| self.setting.map(|s| s.choices[i].text))
                    .map(str::to_owned)
            }
            _ => self
                .spec
                .values
                .get(sel)
                .and_then(|v| (!v.0.is_empty()).then(|| v.0.to_owned())),
        }
    }

    /// The environment pair PLAY passes for a selection, if any.
    pub fn env_pair(&self, sel: usize) -> Option<(String, String)> {
        let setting = self.setting?;
        let env = setting.env?;
        if sel == 0 {
            return None;
        }
        let &i = self.order().get(sel - 1)?;
        let choice = setting.choices[i];
        // The upscaler scale's env takes the fraction, not the name.
        let value = if env == "MINDFUCKERY_UPSCALER_SCALE" {
            choice.value.to_string()
        } else {
            choice.text.to_owned()
        };
        Some((env.to_owned(), value))
    }

    /// The MiB the heap row asks for at launch (`None`: leave it).
    pub fn heap_mb(&self, sel: usize) -> Option<u32> {
        if self.spec.backing != Backing::Heap {
            return None;
        }
        self.spec.values.get(sel)?.0.parse().ok()
    }

    /// The budget a stream/card row stands for (`None`: auto).
    pub fn budget_mb(&self, sel: usize) -> Option<u64> {
        if !matches!(self.spec.key, "stream_budget" | "card_budget") {
            return None;
        }
        self.spec.values.get(sel)?.0.parse().ok()
    }

    /// Whether an environment variable or the command line fixes the row.
    pub fn locked(&self) -> bool {
        let var = match self.spec.backing {
            Backing::Game => self.setting.and_then(|s| s.env),
            _ => self.spec.env,
        };
        var.is_some_and(|v| std::env::var_os(v).is_some_and(|x| !x.is_empty()))
    }

    /// The selection a kept file value stands for.
    pub fn selection_of(&self, kept: Option<&str>) -> usize {
        let Some(kept) = kept.map(str::trim).filter(|k| !k.is_empty()) else {
            return self.default_sel();
        };
        match self.spec.backing {
            Backing::Game => self.game_selection(kept),
            _ => {
                if kept.eq_ignore_ascii_case("auto") || kept.eq_ignore_ascii_case("default") {
                    return self.default_sel();
                }
                self.spec
                    .values
                    .iter()
                    .position(|v| v.0 == kept)
                    .unwrap_or_else(|| self.default_sel())
            }
        }
    }

    /// The selection a missing key means.
    pub fn default_sel(&self) -> usize {
        match self.spec.backing {
            Backing::Game => 0,
            _ => self
                .spec
                .values
                .iter()
                .position(|v| v.0 == self.spec.default)
                .unwrap_or(0),
        }
    }

    fn game_selection(&self, kept: &str) -> usize {
        if kept.eq_ignore_ascii_case("default") {
            return 0;
        }
        let Some(setting) = self.setting else { return 0 };
        let order = self.order();
        for (pos, &i) in order.iter().enumerate() {
            let c = setting.choices[i];
            if c.text.eq_ignore_ascii_case(kept) {
                return pos + 1;
            }
            if let Ok(n) = kept.parse::<f64>() {
                if (c.value - n).abs() < 1e-4 {
                    return pos + 1;
                }
            }
        }
        0
    }
}

/// A setting's choices sorted by value (the F1 menu's step order).
fn sorted(s: &Setting) -> Vec<usize> {
    let mut order: Vec<usize> = (0..s.choices.len()).collect();
    order.sort_by(|&a, &b| s.choices[a].value.total_cmp(&s.choices[b].value));
    order
}

// ------------------------------------------------------------- files

/// The three files a title's settings live in.
#[derive(Clone)]
pub struct Files {
    /// `settings.ini`.
    pub settings: PathBuf,
    /// `menu_style.ini`, beside it.
    pub menu: PathBuf,
    /// `controls.ini`.
    pub controls: PathBuf,
}

/// `Game/TitleId` (hex) out of the title's `MicrosoftGame.config`.
fn title_id(manifest: &str) -> Option<u32> {
    let at = manifest.find("TitleId")?;
    let rest = &manifest[at..];
    let start = rest.find('>')? + 1;
    let digits: String = rest[start..].chars().take_while(char::is_ascii_hexdigit).collect();
    u32::from_str_radix(&digits, 16).ok().filter(|&id| id != 0)
}

/// The `controls.ini` the layer reads: the same places `gameinput` looks.
fn controls_path() -> PathBuf {
    let mut places = Vec::new();
    if let Ok(p) = std::env::var("MINDFUCKERY_CONTROLS_INI")
        && !p.trim().is_empty()
    {
        places.push(PathBuf::from(p.trim()));
    }
    let exe = std::env::current_exe().ok();
    if let Some(root) = exe.as_deref().and_then(|e| e.parent()).and_then(|p| p.parent()) {
        places.push(root.join("controls.ini"));
        places.push(root.join("data").join("7952987A").join("controls.ini"));
    }
    let beside = exe.as_deref().and_then(|e| e.parent()).map(|b| b.join("controls.ini"));
    places.extend(beside.clone());
    if let Ok(cwd) = std::env::current_dir() {
        places.push(cwd.join("controls.ini"));
    }
    places.into_iter().find(|p| p.is_file()).or(beside).unwrap_or_else(|| PathBuf::from("controls.ini"))
}

/// The title's settings files for the picked exe; `None` without a
/// manifest or a data dir.
pub fn resolve(exe: &Path) -> Option<Files> {
    let dir = exe.parent()?;
    let manifest = std::fs::read_to_string(dir.join("MicrosoftGame.config")).ok()?;
    let id = title_id(&manifest)?;
    let data = mindfuckery_core::Config::load().ok()?.data_dir;
    let settings = data.join(format!("{id:08X}")).join("settings.ini");
    Some(Files {
        menu: settings.with_file_name("menu_style.ini"),
        settings,
        controls: controls_path(),
    })
}

/// The last `key = value` of an ini text (comments after `;`/`#` cut).
fn ini_get(text: &str, key: &str) -> Option<String> {
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once('=')?;
            let v = v.split([';', '#']).next().unwrap_or("");
            (k.trim() == key).then(|| v.trim().to_owned())
        })
        .last()
        .filter(|v| !v.is_empty())
}

/// `key = value` in place of the key's last line; a missing key goes at
/// the end of `section` (or at the end of the file when `section` is
/// empty). Lines are kept as they are.
fn ini_set(lines: &mut Vec<String>, key: &str, value: Option<&str>, section: &str) {
    let line = format!("{key} = {}", value.unwrap_or(""));
    if let Some(i) = lines.iter().rposition(|l| ini_key(l) == Some(key)) {
        match value {
            Some(_) => lines[i] = line,
            None => {
                lines.remove(i);
            }
        }
        return;
    }
    let Some(value) = value else { return };
    let line = format!("{key} = {value}");
    if section.is_empty() {
        lines.push(line);
        return;
    }
    let header = format!("[{section}]");
    match lines.iter().position(|l| l.trim() == header) {
        Some(start) => {
            let end = lines[start + 1..]
                .iter()
                .position(|l| l.trim().starts_with('['))
                .map_or(lines.len(), |n| start + 1 + n);
            let after = (start + 1..end)
                .rev()
                .find(|&i| ini_key(&lines[i]).is_some())
                .unwrap_or(start);
            lines.insert(after + 1, line);
        }
        None => {
            lines.push(String::new());
            lines.push(header);
            lines.push(line);
        }
    }
}

/// The `key` of a `key = value` line.
fn ini_key(line: &str) -> Option<&str> {
    let t = line.trim();
    if t.starts_with([';', '#', '[']) {
        return None;
    }
    let (key, _) = t.split_once('=')?;
    Some(key.trim())
}

/// The section of `settings.ini` a game row's key lives in.
fn game_section(row: &Row) -> &'static str {
    match row.setting.map(|s| s.page) {
        Some(Page::Untested) => "untested",
        _ => "picture",
    }
}

/// Rewrites an ini file through a temp copy.
fn write_ini(path: &Path, edits: &[(String, Option<String>, &'static str)]) -> bool {
    let mut lines: Vec<String> = std::fs::read_to_string(path)
        .map(|t| t.lines().map(str::to_owned).collect())
        .unwrap_or_default();
    for (key, value, section) in edits {
        ini_set(&mut lines, key, value.as_deref(), section);
    }
    let mut text = lines.join("\n");
    text.push('\n');
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, text).is_ok() && std::fs::copy(&temp, path).is_ok() && {
        let _ = std::fs::remove_file(temp);
        true
    }
}

/// One row's edits for its file: (key, value, section).
fn edits(row: &Row, sel: usize) -> (String, Option<String>, &'static str) {
    let section = match row.backing() {
        Backing::Game => game_section(row),
        _ => "",
    };
    (row.key().to_owned(), row.file_value(sel), section)
}

/// Writes one row's selection into its file.
pub fn write_selection(files: &Files, row: &Row, sel: usize) {
    let (key, value, section) = edits(row, sel);
    let path = match row.backing() {
        Backing::Game => &files.settings,
        Backing::Menu => &files.menu,
        Backing::Controls | Backing::Heap => &files.controls,
    };
    let _ = write_ini(path, &[(key, value, section)]);
}

/// Writes every row's selection into the files (PLAY and import).
pub fn write_all(files: &Files, sels: &[usize]) {
    let mut by_file: [Vec<(String, Option<String>, &'static str)>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for (row, &sel) in ROWS.iter().zip(sels.iter()) {
        if row.backing() == Backing::Heap {
            continue;
        }
        let slot = match row.backing() {
            Backing::Game => 0,
            Backing::Menu => 1,
            _ => 2,
        };
        by_file[slot].push(edits(row, sel));
    }
    let _ = write_ini(&files.settings, &by_file[0]);
    let _ = write_ini(&files.menu, &by_file[1]);
    let _ = write_ini(&files.controls, &by_file[2]);
}

/// Reads the files into the selection list (what F1 last wrote).
pub fn sync(files: &Files, sels: &mut [usize]) {
    let settings = std::fs::read_to_string(&files.settings).unwrap_or_default();
    let menu = std::fs::read_to_string(&files.menu).unwrap_or_default();
    let controls = std::fs::read_to_string(&files.controls).unwrap_or_default();
    for (i, row) in ROWS.iter().enumerate() {
        if i >= sels.len() {
            break;
        }
        let kept = match row.backing() {
            Backing::Game => ini_get(&settings, row.key()),
            Backing::Menu => ini_get(&menu, row.key()),
            Backing::Controls => ini_get(&controls, row.key()),
            Backing::Heap => None,
        };
        sels[i] = row.selection_of(kept.as_deref());
    }
}

// ------------------------------------------------------------- share

/// The share text: every row as a `key = value` line under section
/// comments; a config may carry only some of them and import still works.
pub fn export(sels: &[usize]) -> String {
    let mut out = String::from("# Конфиг mindfuckery — настройки F1\n");
    let mut section = None;
    for (row, &sel) in ROWS.iter().zip(sels.iter()) {
        if row.backing() == Backing::Heap {
            // The heap is a driver profile, not a file: share it by name.
            if let Some(mb) = row.heap_mb(sel) {
                out.push_str(&format!("# memory\nshader_heap = {mb}\n"));
            }
            continue;
        }
        if section != Some(row.section()) {
            section = Some(row.section());
            let name = match row.section() {
                Section::Launch => "launch",
                Section::Graphics => "graphics",
                Section::Untested => "untested",
            };
            out.push_str(&format!("\n# [{name}]\n"));
        }
        let value = match row.backing() {
            Backing::Game => row.file_value(sel).unwrap_or_else(|| "default".to_owned()),
            _ => row.spec.values.get(sel).map_or_else(
                || "default".to_owned(),
                |v| {
                    if v.0.is_empty() {
                        "auto".to_owned()
                    } else {
                        v.0.to_owned()
                    }
                },
            ),
        };
        out.push_str(&format!("{} = {}\n", row.key(), value));
    }
    out
}

/// What an import did.
pub struct Report {
    /// Rows set from the text.
    pub applied: usize,
    /// Lines whose key no row knows.
    pub unknown: usize,
    /// Lines whose key is known but whose value is not.
    pub bad: usize,
}

/// Applies `key = value` lines of a share text to `sels`; unknown keys
/// and bad values are counted, the rest set. Returns the report.
pub fn import(text: &str, sels: &mut [usize]) -> Report {
    let mut report = Report { applied: 0, unknown: 0, bad: 0 };
    for line in text.lines() {
        let t = line.split([';', '#']).next().unwrap_or("").trim();
        let Some((key, value)) = t.split_once('=') else { continue };
        let (key, value) = (key.trim(), value.trim());
        if key.is_empty() || value.is_empty() {
            continue;
        }
        if key == "shader_heap" {
            if let Some(i) = index_of("heap") {
                let sel = ROWS[i]
                    .spec
                    .values
                    .iter()
                    .position(|v| v.0 == value || (value == "default" && v.0.is_empty()))
                    .unwrap_or(0);
                if sels[i] != sel {
                    sels[i] = sel;
                    report.applied += 1;
                }
            } else {
                report.unknown += 1;
            }
            continue;
        }
        let Some(i) = index_of(key) else {
            report.unknown += 1;
            continue;
        };
        let row = &ROWS[i];
        let sel = if key == "stream_budget" || key == "card_budget" {
            if value == "auto" {
                0
            } else {
                row.spec
                    .values
                    .iter()
                    .position(|v| v.0 == value)
                    .unwrap_or_else(|| {
                        report.bad += 1;
                        sels[i]
                    })
            }
        } else {
            row.selection_of(Some(value))
        };
        // A game row whose value matches nothing falls back to default;
        // that is a bad value only when the text was not "default".
        if matches!(row.backing(), Backing::Game) && sel == 0 && !value.eq_ignore_ascii_case("default") {
            let known = row.setting.is_some_and(|s| {
                s.choices.iter().any(|c| {
                    c.text.eq_ignore_ascii_case(value)
                        || value.parse::<f64>().is_ok_and(|n| (c.value - n).abs() < 1e-4)
                })
            });
            if !known {
                report.bad += 1;
                continue;
            }
        }
        if sels[i] != sel {
            sels[i] = sel;
            report.applied += 1;
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_game_row_resolves_its_setting() {
        for row in rows() {
            if row.backing() == Backing::Game {
                assert!(row.setting.is_some(), "{}: no settings-table entry", row.key());
            }
        }
    }

    #[test]
    fn keys_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for row in rows() {
            assert!(seen.insert(row.key()), "duplicate key {}", row.key());
        }
    }

    #[test]
    fn export_import_round_trip() {
        let mut sels: Vec<usize> = rows().iter().map(|r| r.count().saturating_sub(1)).collect();
        // A heap pick and a budget pick too.
        if let Some(i) = index_of("heap") {
            sels[i] = 2;
        }
        if let Some(i) = index_of("stream_budget") {
            sels[i] = 5;
        }
        let text = export(&sels);
        let mut back: Vec<usize> = rows().iter().map(|r| r.default_sel()).collect();
        let report = import(&text, &mut back);
        assert_eq!(report.bad, 0);
        assert_eq!(back, sels);
    }

    #[test]
    fn import_ignores_unknown_and_partial() {
        let mut sels: Vec<usize> = rows().iter().map(Row::default_sel).collect();
        let report = import("upscaler = fsr\nmade_up_key = 1\ngamma = bogus\n", &mut sels);
        assert_eq!(report.applied, 1);
        assert_eq!(report.unknown, 1);
        assert_eq!(report.bad, 1);
        let i = index_of("upscaler").unwrap();
        assert!(sels[i] > 0);
    }
}
