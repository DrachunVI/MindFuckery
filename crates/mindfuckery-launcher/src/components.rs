//! Optional runtime pieces the launcher fetches once into
//! `%LOCALAPPDATA%\mindfuckery\components`: DittoSR (the `dittosr` upscaler
//! and frame generator of the game's F1 menu) and SDL3 (DualShock 4 /
//! DualSense pads through `MINDFUCKERY_SDL_PATH`). The payload embedded in
//! the executable covers the rest (D3D12, DLSS models, FidelityFX,
//! Streamline, the VC++ runtime).
//!
//! Downloads run on a background thread started by [`start`]; [`env_pairs`]
//! names the `MINDFUCKERY_*` folders for PLAY once the files are there.
//! An environment variable already set, or the release layout beside the
//! executable, still wins inside the game — these only fill the gaps.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::thread;

/// DittoSR release zip; the layer wants `build/amd_fidelityfx_dx12.dll`
/// and `dittosr.ini` of it in one folder.
const DITTO_URL: &str =
    "https://github.com/Vancete/DittoSR/releases/download/v0.7.0/DittoSR.zip";
const DITTO_SHA256: &str =
    "78e07d159ec1d749b91b44e123ac07d86f0da9a9438654fd474c1c7632c79040";
/// SDL 3.4's Windows binaries (the pad layer reads its 3.4 headers).
const SDL_URL: &str =
    "https://github.com/libsdl-org/SDL/releases/download/release-3.4.22/SDL3-3.4.22-win32-x64.zip";
const SDL_SHA256: &str =
    "274a51d063f1e66dc4a529af80e52e5f9de382be3f045b84f0560d76b277f417";

static START: Once = Once::new();

/// One downloadable piece: the zip's URL and digest, the files wanted out
/// of it (matched by name anywhere inside) and where each lands.
struct Component {
    name: &'static str,
    url: &'static str,
    sha256: &'static str,
    /// (file name inside the zip, path under `components/`)
    files: &'static [(&'static str, &'static str)],
}

const COMPONENTS: &[Component] = &[
    Component {
        name: "dittosr",
        url: DITTO_URL,
        sha256: DITTO_SHA256,
        files: &[
            ("amd_fidelityfx_dx12.dll", "dittosr/amd_fidelityfx_dx12.dll"),
            ("dittosr.ini", "dittosr/dittosr.ini"),
        ],
    },
    Component {
        name: "sdl3",
        url: SDL_URL,
        sha256: SDL_SHA256,
        files: &[("SDL3.dll", "SDL3.dll")],
    },
];

/// Kicks the fetch off on a background thread (once per process). Cheap to
/// call again: a second call does nothing.
pub fn start() {
    START.call_once(|| {
        thread::spawn(|| {
            let Some(root) = root() else { return };
            for component in COMPONENTS {
                ensure(component, &root);
            }
        });
    });
}

/// `MINDFUCKERY_*` env pairs for the components already on disk, for the
/// launch's settings. Variables the user set win, as everywhere else.
pub fn env_pairs() -> Vec<(String, String)> {
    let Some(root) = root() else { return Vec::new() };
    let mut out = Vec::new();
    let mut pair = |var: &str, dir: PathBuf| {
        if std::env::var_os(var).is_none() && dir.is_dir() {
            out.push((var.to_owned(), dir.display().to_string()));
        }
    };
    let ditto = root.join("dittosr");
    if ditto.join("amd_fidelityfx_dx12.dll").is_file() {
        pair("MINDFUCKERY_DITTOSR_PATH", ditto);
    }
    if root.join("SDL3.dll").is_file() {
        pair("MINDFUCKERY_SDL_PATH", root.clone());
    }
    out
}

/// `%LOCALAPPDATA%\mindfuckery\components` (the temp folder when there is
/// no local application data), like the payload's own root.
fn root() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    Some(base.join("mindfuckery").join("components"))
}

/// Brings one component onto disk unless its files are already there (or
/// its marker names another download).
fn ensure(component: &Component, root: &Path) {
    let ready = component.files.iter().all(|(_, rel)| root.join(rel).is_file());
    let marker = root.join(format!(".{}", component.name));
    let current = std::fs::read_to_string(&marker).ok().as_deref() == Some(component.url);
    if ready && current {
        return;
    }
    crate::push_log(format!("[components] fetching {}", component.name));
    match fetch(component, root) {
        Ok(()) => {
            crate::push_log(format!("[components] {} ready", component.name));
        }
        Err(e) => {
            debug(&format!("{}: {e}", component.name));
            crate::push_log(format!("[components] {} failed: {e}", component.name));
        }
    }
}

/// Downloads the zip, checks its digest, extracts the wanted files.
fn fetch(component: &Component, root: &Path) -> Result<(), String> {
    let work = std::env::temp_dir().join(format!("mindfuckery-{}", component.name));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let zip = work.join("pack.zip");
    let out = run(Command::new("curl")
        .args(["-fSL", "--connect-timeout", "10", "--retry", "2", "-o"])
        .arg(&zip)
        .arg(component.url))?;
    if !out.status.success() {
        return Err(format!("download failed ({})", out.status));
    }
    let bytes = std::fs::read(&zip).map_err(|e| e.to_string())?;
    if sha256_hex(&bytes) != component.sha256 {
        return Err(format!("digest mismatch: {}", sha256_hex(&bytes)));
    }
    let unpacked = work.join("unpacked");
    std::fs::create_dir_all(&unpacked).map_err(|e| e.to_string())?;
    unpack(&zip, &unpacked)?;
    debug(&format!("{}: unpacked {} entries", component.name, count_files(&unpacked)));
    for (name, rel) in component.files {
        let found = find_named(&unpacked, name).ok_or_else(|| format!("{name} not in the archive"))?;
        let to = root.join(rel);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::copy(&found, &to).map_err(|e| e.to_string())?;
    }
    std::fs::write(root.join(format!(".{}", component.name)), component.url).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&work);
    Ok(())
}

/// `curl`/`tar` output is not wanted; the status is what matters.
fn run(cmd: &mut Command) -> Result<std::process::Output, String> {
    cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().map_err(|e| e.to_string())
}

/// Unzips `zip` into `dir`: the inbox `tar.exe` is bsdtar and reads zip;
/// PowerShell's `Expand-Archive` is the fallback.
fn unpack(zip: &Path, dir: &Path) -> Result<(), String> {
    let system_root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    for tar in [system_root.join(r"System32\tar.exe"), PathBuf::from("tar")] {
        let out = Command::new(&tar)
            .arg("-xf")
            .arg(zip)
            .arg("-C")
            .arg(dir)
            .output();
        match out {
            Ok(o) if o.status.success() => return Ok(()),
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr).trim().to_owned();
                if !err.is_empty() {
                    debug(&format!("tar {}: {}", tar.display(), err));
                }
            }
            Err(e) => debug(&format!("tar {}: {e}", tar.display())),
        }
    }
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command"])
        .arg(format!(
            "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
            zip.display(),
            dir.display()
        ))
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    Err(if err.is_empty() { "unzip failed".to_owned() } else { err })
}

/// Diagnostics for the background fetch, beside the components.
fn debug(line: &str) {
    eprintln!("[components] {line}");
    if let Some(root) = root() {
        if let Some(parent) = root.parent() {
            let _ = std::fs::create_dir_all(parent);
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(parent.join("components-debug.log")) {
                let _ = writeln!(f, "{line}");
            }
        }
    }
}

/// Files under `dir`, recursively.
fn count_files(dir: &Path) -> usize {
    let mut n = 0;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            n += if path.is_dir() { count_files(&path) } else { 1 };
        }
    }
    n
}

/// The first file called `name` anywhere under `dir`.
fn find_named(dir: &Path, name: &str) -> Option<PathBuf> {
    for entry in std::fs::read_dir(dir).ok()? {
        let path = entry.ok()?.path();
        if path.is_dir() {
            if let Some(found) = find_named(&path, name) {
                return Some(found);
            }
        } else if path.file_name().is_some_and(|n| n == name) {
            return Some(path);
        }
    }
    None
}

/// SHA-256 of `data`, lowercase hex — the digests GitHub publishes for
/// release assets.
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            *word = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    h.iter().map(|v| format!("{v:08x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::sha256_hex;

    #[test]
    fn sha256_known_answer() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
