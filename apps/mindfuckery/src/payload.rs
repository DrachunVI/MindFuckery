//! The files the executable carries inside itself (`build.rs` `payload()`):
//! the DLLs the runtime loads — the D3D12 Agility SDK (`D3D12\`), the NGX
//! models (`dlss\`), FidelityFX (`fsr\`), Streamline (`streamline\`), the
//! VC++ runtime (`vc\`) — and the compiled replacement shaders
//! (`shader-replace\`). `LoadLibrary` needs a file on disk, so [`prepare`],
//! first thing in `main`, writes them once under
//! `%LOCALAPPDATA%\mindfuckery\payload` (the `.id` marker holds
//! [`PAYLOAD_ID`], a hash of every path and content; a new build's payload
//! extracts again) and points the `MINDFUCKERY_*` environment at them where
//! nothing outside the executable provides them:
//!
//! - an environment variable already set wins (`MINDFUCKERY_FSR_PATH`,
//!   `MINDFUCKERY_DLSS_PATH`, `MINDFUCKERY_STREAMLINE_DIR`,
//!   `MINDFUCKERY_DITTOSR_PATH`, `MINDFUCKERY_SHADER_REPLACE`,
//!   `MINDFUCKERY_SDL_PATH` is not embedded and stays unset);
//! - a folder beside the executable wins over the embedded copy, so files
//!   dropped into an existing package keep working;
//! - else the extracted copy is used.
//!
//! `D3D12\` is the exception the D3D12 loader makes: Windows reads the
//! `D3D12SDKPath` export when `d3d12.dll` first loads, so [`d3d12_core`]
//! prefers a `D3D12\` written beside the executable (the layout the release
//! package has always had) and `agility::choose` points the export at the
//! payload's folder only when the executable's folder cannot hold it.
//! `vc\` is loaded first thing so the FidelityFX and Streamline DLLs find
//! the runtime they import even though it is not beside them.

use std::path::{Path, PathBuf};

include!(concat!(env!("OUT_DIR"), "/payload.rs"));

/// The extracted payload's folder, once [`prepare`] ran (or `None` when
/// nothing is embedded or it cannot be written).
static ROOT: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();

/// Extracts the embedded files and wires the environment. Called first in
/// `main`, before `agility::choose` (which reads [`d3d12_core`]) and before
/// anything that can load one of the DLLs.
pub fn prepare() {
    ROOT.get_or_init(extract);
}

/// The payload's folder.
pub fn dir() -> Option<&'static Path> {
    ROOT.get_or_init(extract).as_deref()
}

/// `rel` inside the payload's folder (`"fsr/amd_fidelityfx_loader_dx12.dll"`).
pub fn path(rel: &str) -> Option<PathBuf> {
    dir().map(|root| root.join(rel))
}

/// Whether the payload embeds anything under `prefix` (`"fsr/"`).
fn embedded(prefix: &str) -> bool {
    FILES.iter().any(|f| f.path.starts_with(prefix))
}

fn extract() -> Option<PathBuf> {
    if FILES.is_empty() {
        return None;
    }
    let root = payload_root()?;
    if std::fs::read_to_string(root.join(".id")).ok().as_deref() != Some(PAYLOAD_ID) {
        if let Err(e) = write_all(&root) {
            eprintln!("payload: {e}; the embedded files are not used");
        }
    }
    wire(&root);
    preload_vc(&root);
    Some(root)
}

/// `%LOCALAPPDATA%\mindfuckery\payload`, `MINDFUCKERY_PAYLOAD_DIR` in its
/// place, the temp folder when there is no local application data.
fn payload_root() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("MINDFUCKERY_PAYLOAD_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    Some(base.join("mindfuckery").join("payload"))
}

fn write_all(root: &Path) -> std::io::Result<()> {
    for file in FILES {
        // A payload path is always relative (`dir/name`): anything else is
        // a build bug, and joining it could leave the payload's folder.
        if Path::new(file.path).is_absolute() || file.path.split('/').any(|s| s == "..") {
            continue;
        }
        let path = root.join(file.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, file.bytes)?;
    }
    // The marker last: a folder without it (or with another id) is written again.
    std::fs::write(root.join(".id"), PAYLOAD_ID)
}

/// `var` gets `path` unless it is already set (an explicit choice wins).
fn set_unless(var: &str, path: PathBuf) {
    if std::env::var_os(var).is_none() {
        // SAFETY: `main` calls this before any thread starts.
        unsafe { std::env::set_var(var, path) };
    }
}

/// The executable's own folder, where the release layout keeps `dlss\`,
/// `fsr\`, `D3D12\`, `shader-replace\` beside `mindfuckery.exe`.
fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf))
}

/// `dir/<marker>` when that file is there (a folder of the release layout).
fn has_file(dir: &Path, marker: &str) -> bool {
    dir.join(marker).is_file()
}

/// Points the `MINDFUCKERY_*` environment at the extracted copies where the
/// release layout and the environment leave a gap.
fn wire(root: &Path) {
    let exe = exe_dir();
    // FidelityFX: `MINDFUCKERY_FSR_PATH` names the folder of the loader.
    if std::env::var_os("MINDFUCKERY_FSR_PATH").is_none() && embedded("fsr/") {
        let beside = exe.as_deref().map(|d| d.join("fsr")).filter(|d| has_file(d, "amd_fidelityfx_loader_dx12.dll"));
        if let Some(dir) = beside.or_else(|| Some(root.join("fsr"))) {
            set_unless("MINDFUCKERY_FSR_PATH", dir);
        }
    }
    // DLSS: `MINDFUCKERY_DLSS_PATH` names the folder of the NGX models.
    if std::env::var_os("MINDFUCKERY_DLSS_PATH").is_none() && embedded("dlss/") {
        let beside = exe.as_deref().map(|d| d.join("dlss")).filter(|d| has_file(d, "nvngx_dlss.dll"));
        if let Some(dir) = beside.or_else(|| Some(root.join("dlss"))) {
            set_unless("MINDFUCKERY_DLSS_PATH", dir);
        }
    }
    // DittoSR: `MINDFUCKERY_DITTOSR_PATH`, else `dittosr\` beside the exe.
    if std::env::var_os("MINDFUCKERY_DITTOSR_PATH").is_none() && embedded("dittosr/") {
        let beside = exe.as_deref().map(|d| d.join("dittosr")).filter(|d| has_file(d, "amd_fidelityfx_dx12.dll"));
        if let Some(dir) = beside.or_else(|| Some(root.join("dittosr"))) {
            set_unless("MINDFUCKERY_DITTOSR_PATH", dir);
        }
    }
    // Streamline (`MINDFUCKERY_FG_BACKEND=streamline`): its own search is
    // `MINDFUCKERY_STREAMLINE_DIR`, then `streamline\`/`dlss\` beside the
    // exe — only when neither has the interposer does the embedded copy
    // get named.
    if std::env::var_os("MINDFUCKERY_STREAMLINE_DIR").is_none() && embedded("streamline/") {
        let beside = exe.as_deref().is_some_and(|d| {
            has_file(&d.join("streamline"), "sl.interposer.dll") || has_file(&d.join("dlss"), "sl.interposer.dll")
        });
        if !beside {
            set_unless("MINDFUCKERY_STREAMLINE_DIR", root.join("streamline"));
        }
    }
    // The replacement shaders: `MINDFUCKERY_SHADER_REPLACE`, else
    // `shader-replace\` beside the exe or `..\..\shader-replace` (the build
    // tree's layout), else the embedded copy.
    if std::env::var_os("MINDFUCKERY_SHADER_REPLACE").is_none() && embedded("shader-replace/") {
        let beside = exe.as_deref().is_some_and(|d| {
            d.join("shader-replace").is_dir()
                || d.parent().and_then(Path::parent).is_some_and(|p| p.join("shader-replace").is_dir())
        });
        if !beside {
            set_unless("MINDFUCKERY_SHADER_REPLACE", root.join("shader-replace"));
        }
    }
    // D3D12: the loader reads `D3D12SDKPath` = `.\D3D12\`, a folder beside
    // the executable — the two files go there when it does not exist yet
    // and the folder is writable. A `D3D12\` already there (the package's,
    // or a newer SDK) wins; where the executable's folder cannot be
    // written `agility::choose` points the export at the payload's.
    if embedded("D3D12/") && let Some(exe) = exe_dir() {
        let dir = exe.join("D3D12");
        if !has_file(&dir, "D3D12Core.dll") {
            for file in FILES.iter().filter(|f| f.path.starts_with("D3D12/")) {
                let to = dir.join(file.path.trim_start_matches("D3D12/"));
                let Some(parent) = to.parent() else { continue };
                if std::fs::create_dir_all(parent).is_err() {
                    continue;
                }
                // `.part` then rename: a reader never sees half a DLL.
                let part = to.with_extension("part");
                if std::fs::write(&part, file.bytes).is_ok() {
                    let _ = std::fs::rename(&part, &to);
                }
            }
        }
    }
}

/// Loads the embedded VC++ runtime (`vc\`) so DLLs that import it find it
/// already loaded, whatever folder they themselves were loaded from. A
/// system copy already loaded wins by name, as it always has.
fn preload_vc(root: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;
        for file in FILES.iter().filter(|f| f.path.starts_with("vc/") && f.path.ends_with(".dll")) {
            let path = root.join(&file.path);
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            // SAFETY: a terminated path to a file just written.
            unsafe { LoadLibraryW(wide.as_ptr()) };
        }
    }
}

/// The Agility SDK's `D3D12Core.dll`: `D3D12\` beside the executable when it
/// is there (written there by [`prepare_d3d12`] or shipped with the
/// package), else the embedded copy. `None` when neither has it.
pub fn d3d12_core() -> Option<(PathBuf, bool)> {
    if let Some(core) = exe_dir().map(|d| d.join("D3D12").join("D3D12Core.dll")).filter(|p| p.is_file()) {
        return Some((core, false));
    }
    path("D3D12/D3D12Core.dll").map(|p| (p, true))
}

/// The folder the D3D12 loader is pointed at when the Agility SDK comes
/// from the payload: `D3D12SDKPath` is read relative to the executable, so
/// the payload's folder is named relative to it where it can be (a
/// different drive leaves the absolute path, the loader's fallback).
pub fn d3d12_sdk_path(d3d12_dir: &Path) -> String {
    let dir = exe_dir()
        .and_then(|exe| relative(&exe, d3d12_dir))
        .unwrap_or_else(|| d3d12_dir.to_path_buf());
    let mut text = dir.to_string_lossy().replace('/', "\\");
    if !text.ends_with('\\') {
        text.push('\\');
    }
    text
}

/// `to` relative to `from` (`..` where needed), both absolute; `None` on
/// different drives or when either is not absolute.
fn relative(from: &Path, to: &Path) -> Option<PathBuf> {
    use std::path::Component;
    if !from.is_absolute() || !to.is_absolute() {
        return None;
    }
    let parts = |p: &Path| -> Vec<String> {
        p.components()
            .filter_map(|c| match c {
                Component::Prefix(_) | Component::RootDir => None,
                other => Some(other.as_os_str().to_string_lossy().to_lowercase()),
            })
            .collect()
    };
    // The drive must match: components() drops the prefix, so compare it.
    let prefix = |p: &Path| p.components().find_map(|c| match c {
        Component::Prefix(_) => Some(c.as_os_str().to_string_lossy().to_lowercase()),
        _ => None,
    });
    if prefix(from) != prefix(to) {
        return None;
    }
    let (f, t) = (parts(from), parts(to));
    let common = f.iter().zip(&t).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in common..f.len() {
        out.push("..");
    }
    for part in &t[common..] {
        out.push(part);
    }
    Some(out)
}
