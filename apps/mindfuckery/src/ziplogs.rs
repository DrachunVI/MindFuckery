//! `mindfuckery zip-logs`: bundles the latest logs and settings into a single `.zip`
//! with the Windows username stripped out for safe bug reporting.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};

fn sanitize_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut copied = 0;
    let sep = ['/', '\\'];
    for (i, _) in input.match_indices(sep) {
        if i < copied {
            continue;
        }
        // Only absolute paths. Leave ordinary asset folders like data/users/ intact.
        if input[..i]
            .ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '\\'))
        {
            continue;
        }
        if input[i..].starts_with("//")
            && (input[..i].ends_with("http:") || input[..i].ends_with("https:"))
        {
            continue;
        }
        let path = input[i..].trim_start_matches(sep);
        let Some(end) = path.find(sep) else { continue };
        let root = &path[..end];
        if !root.eq_ignore_ascii_case("Users") && !root.eq_ignore_ascii_case("home") {
            continue;
        }
        let rest = path[end..].trim_start_matches(sep);
        let user = rest
            .split(['/', '\\', '"', '\r', '\n', '\t', '\0'])
            .next()
            .unwrap_or_default();
        // Preserve a trailing diagnostic. A space alone can be part of the name.
        let user = user.split_once(": ").map_or(user, |(name, _)| name);
        if user.is_empty() || matches!(user, "." | ".." | "<user>") {
            continue;
        }
        let start = input.len() - rest.len();
        out.push_str(&input[copied..start]);
        out.push_str("<user>");
        copied = start + user.len();
    }
    out.push_str(&input[copied..]);
    out
}

/// The components of a profile folder's path (`D:\Profiles\Alice` gives
/// `D:`, `Profiles`, `Alice`), for [`redact_profile`]; `None` for a path
/// with no folder above its last component, where there is nothing to tell
/// the profile's name from any other word.
fn profile_components(profile: &str) -> Option<Vec<&str>> {
    let parts: Vec<&str> = profile
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .collect();
    (parts.len() >= 2).then_some(parts)
}

/// Where `component` ends in `text` if `text` starts with it, compared
/// without regard to case.
fn component_end(text: &str, component: &str) -> Option<usize> {
    let mut rest = text.char_indices();
    let mut end = 0;
    for wanted in component.chars() {
        let (at, found) = rest.next()?;
        if !found.to_lowercase().eq(wanted.to_lowercase()) {
            return None;
        }
        end = at + found.len_utf8();
    }
    Some(end)
}

/// Whether a path component can end where `rest` begins: at the end of the
/// text, at a separator, or at a character that closes a path in a log
/// line. A letter, a digit or another character of a name means a longer
/// name that only starts alike (`Alice2`, `Alice.bak`), which is not the
/// profile's.
fn ends_component(rest: &str) -> bool {
    let mut chars = rest.chars();
    match chars.next() {
        None => true,
        Some('.') => chars.next().is_none_or(char::is_whitespace),
        Some(c) => {
            c.is_whitespace()
                || matches!(
                    c,
                    '/' | '\\' | '"' | '\'' | '\0' | ':' | ',' | ';' | ')' | ']' | '}' | '<' | '>' | '|' | '?' | '*'
                )
        }
    }
}

/// `input` with the last component of the user's own profile folder
/// replaced by `<user>` wherever the folder's whole path is written:
/// in any case, with either separator, and with separators doubled as an
/// escaped path has them. [`sanitize_text`] knows a profile by the folder
/// above it (`Users`, `home`); this one knows the folder Windows gives
/// (`USERPROFILE`), which can be anywhere (`D:\Profiles\Alice`) and need not
/// be named as the account is.
fn redact_profile(input: &str, profile: &str) -> String {
    let Some(parts) = profile_components(profile) else {
        return input.to_owned();
    };
    let sep = ['/', '\\'];
    let mut out = String::with_capacity(input.len());
    let mut copied = 0;
    for (start, _) in input.char_indices() {
        if start < copied {
            continue;
        }
        // Not in the middle of a longer word (`XD:\Profiles\Alice`).
        if input[..start].ends_with(char::is_alphanumeric) {
            continue;
        }
        let mut at = start;
        let mut name = start;
        let mut matched = true;
        for (i, part) in parts.iter().enumerate() {
            if i > 0 {
                let after = input[at..].trim_start_matches(sep);
                if after.len() == input.len() - at {
                    matched = false;
                    break;
                }
                at = input.len() - after.len();
            }
            name = at;
            match component_end(&input[at..], part) {
                Some(len) => at += len,
                None => {
                    matched = false;
                    break;
                }
            }
        }
        if matched && ends_component(&input[at..]) {
            out.push_str(&input[copied..name]);
            out.push_str("<user>");
            copied = at;
        }
    }
    out.push_str(&input[copied..]);
    out
}

/// The user's profile folder as Windows gives it (`USERPROFILE`), read once.
fn own_profile() -> Option<&'static str> {
    static PROFILE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    PROFILE
        .get_or_init(|| std::env::var("USERPROFILE").ok().filter(|p| !p.trim().is_empty()))
        .as_deref()
}

/// Every redaction of a text entry: the user's own profile folder by its
/// exact path ([`redact_profile`]), then profile folders by where they
/// lie ([`sanitize_text`]).
fn redact(input: &str, profile: Option<&str>) -> String {
    match profile {
        Some(profile) => sanitize_text(&redact_profile(input, profile)),
        None => sanitize_text(input),
    }
}

#[cfg(test)]
mod profile_redaction_tests {
    use super::{redact, redact_profile};

    #[test]
    fn a_profile_outside_users_is_redacted_by_its_exact_path() {
        // No `Users` or `home` above it, and not named as the account is:
        // only the path Windows gives finds it.
        let profile = r"D:\Profiles\Alice";
        for (input, expected) in [
            (r"cache D:\Profiles\Alice\AppData\Local\mindfuckery", r"cache D:\Profiles\<user>\AppData\Local\mindfuckery"),
            (r"d:/profiles/ALICE/x", r"d:/profiles/<user>/x"),
            (r#"{"path":"D:\\Profiles\\Alice\\file"}"#, r#"{"path":"D:\\Profiles\\<user>\\file"}"#),
            ("folder=D:\\Profiles\\Alice\r\nnext", "folder=D:\\Profiles\\<user>\r\nnext"),
            (r"D:\Profiles\Alice: access denied", r"D:\Profiles\<user>: access denied"),
            (r"D:\Profiles\Alice", r"D:\Profiles\<user>"),
            (r"a D:\Profiles\Alice\x b D:/Profiles/Alice/y", r"a D:\Profiles\<user>\x b D:/Profiles/<user>/y"),
            (r"left D:\Profiles\Alice.", r"left D:\Profiles\<user>."),
        ] {
            assert_eq!(redact_profile(input, profile), expected);
            // What is redacted stays as it is.
            assert_eq!(redact_profile(expected, profile), expected);
            assert_eq!(redact(input, Some(profile)), expected);
        }
    }

    #[test]
    fn a_longer_name_that_starts_alike_is_left_alone() {
        let profile = r"D:\Profiles\Alice";
        for input in [
            r"D:\Profiles\Alice2\file",
            r"D:\Profiles\Alice.bak\file",
            r"D:\Profiles\Alice_old",
            r"D:\Profiles\Alicia\file",
            r"XD:\Profiles\Alice\file",
            r"D:\Profiles2\Alice\file",
            r"D:\Profiles",
            r"Alice opened D:\Profiles",
            "",
        ] {
            assert_eq!(redact_profile(input, profile), input, "{input}");
        }
    }

    #[test]
    fn short_and_unicode_names_and_other_drives_are_redacted() {
        assert_eq!(redact_profile(r"E:\P\A\log", r"E:\P\A"), r"E:\P\<user>\log");
        assert_eq!(redact_profile(r"E:\P\AB\log", r"E:\P\A"), r"E:\P\AB\log");
        assert_eq!(
            redact_profile(r"x:\хранилище\ЖЕНЯ\play.log", r"X:\Хранилище\Женя"),
            r"x:\хранилище\<user>\play.log"
        );
        assert_eq!(
            redact_profile(r"\\server\share\Tést-user\cache", r"\\server\share\Tést-user"),
            r"\\server\share\<user>\cache"
        );
    }

    #[test]
    fn a_profile_with_no_folder_above_it_redacts_nothing() {
        for profile in ["", "Alice", r"D:\", "/"] {
            assert_eq!(redact_profile(r"D:\ Alice D:\Alice", profile), r"D:\ Alice D:\Alice");
        }
    }

    #[test]
    fn the_exact_path_and_the_common_folders_are_both_redacted() {
        // The account's name differs from its folder's, and a second
        // profile is named on the same line.
        let line = r"C:\Users\Bob\x and D:\Profiles\Alice\y";
        assert_eq!(
            redact(line, Some(r"D:\Profiles\Alice")),
            r"C:\Users\<user>\x and D:\Profiles\<user>\y"
        );
        // Without a profile folder to go by, the common folders still are.
        assert_eq!(redact(line, None), r"C:\Users\<user>\x and D:\Profiles\Alice\y");
        // A profile under `Users` is redacted once, not twice.
        assert_eq!(
            redact(r"C:\Users\Alice\x", Some(r"C:\Users\Alice")),
            r"C:\Users\<user>\x"
        );
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Writes a standard uncompressed (Store) ZIP file containing `(name, bytes)` entries.
/// The text of a log or settings file whatever its encoding: UTF-16 by its
/// byte order mark (LE or BE), UTF-8 without its mark, and anything else as
/// UTF-8 with the bytes that are not UTF-8 replaced, so no file is left out of
/// the zip for its encoding. A UTF-16 file cut off after an odd byte ends
/// in U+FFFD for it.
fn decode_text(bytes: &[u8]) -> String {
    let utf16 = |rest: &[u8], word: fn([u8; 2]) -> u16| {
        let words = rest.chunks_exact(2).map(|c| word([c[0], c[1]]));
        let mut text: String = char::decode_utf16(words)
            .map(|c| c.unwrap_or('\u{FFFD}'))
            .collect();
        if !rest.len().is_multiple_of(2) {
            text.push('\u{FFFD}');
        }
        text
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// Adds the file at `path`, decoded ([`decode_text`]) and redacted
/// ([`redact`]), to `entries` as `zip_name`; a file that cannot be
/// read is left out.
fn add_text_file(entries: &mut Vec<(String, Vec<u8>)>, zip_name: String, path: &Path) {
    if let Ok(bytes) = fs::read(path) {
        let clean = redact(&decode_text(&bytes), own_profile());
        entries.push((zip_name, clean.into_bytes()));
    }
}

fn write_zip(dest: &Path, entries: &[(String, Vec<u8>)]) -> Result<()> {
    let mut f = File::create(dest).with_context(|| format!("creating {}", dest.display()))?;
    let mut central = Vec::new();
    let mut offset = 0u32;

    for (name, data) in entries {
        let name_bytes = name.as_bytes();
        let crc = crc32(data);
        let size = data.len() as u32;

        // Local file header
        let mut local = Vec::with_capacity(30 + name_bytes.len());
        local.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        local.extend_from_slice(&20u16.to_le_bytes()); // version needed
        const UTF8_NAMES: u16 = 1 << 11;
        local.extend_from_slice(&UTF8_NAMES.to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes()); // method = Store
        local.extend_from_slice(&0u16.to_le_bytes()); // mod time
        local.extend_from_slice(&0u16.to_le_bytes()); // mod date
        local.extend_from_slice(&crc.to_le_bytes());
        local.extend_from_slice(&size.to_le_bytes());
        local.extend_from_slice(&size.to_le_bytes());
        local.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes()); // extra len
        local.extend_from_slice(name_bytes);

        f.write_all(&local)?;
        f.write_all(data)?;

        // Central directory header
        central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&UTF8_NAMES.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // method = Store
        central.extend_from_slice(&0u16.to_le_bytes()); // mod time
        central.extend_from_slice(&0u16.to_le_bytes()); // mod date
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central.extend_from_slice(&0u16.to_le_bytes()); // disk start
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);

        offset = offset.wrapping_add((local.len() + data.len()) as u32);
    }

    let cd_offset = offset;
    let cd_size = central.len() as u32;
    f.write_all(&central)?;

    // End of central directory record
    let count = entries.len() as u16;
    f.write_all(&0x0605_4B50u32.to_le_bytes())?;
    f.write_all(&0u16.to_le_bytes())?;
    f.write_all(&0u16.to_le_bytes())?;
    f.write_all(&count.to_le_bytes())?;
    f.write_all(&count.to_le_bytes())?;
    f.write_all(&cd_size.to_le_bytes())?;
    f.write_all(&cd_offset.to_le_bytes())?;
    f.write_all(&0u16.to_le_bytes())?;
    Ok(())
}

/// The controls file mindfuckery reads, the first of its places that is a file,
/// in the order `gameinput::mouse` tries them: `MINDFUCKERY_CONTROLS_INI`
/// (`explicit`, trimmed), `<root>\controls.ini`,
/// `<root>\data\7952987A\controls.ini`, `<bin>\controls.ini`, then the working folder's (`cwd`).
fn controls_file(
    explicit: Option<&str>,
    root: &Path,
    bin_dir: &Path,
    cwd: Option<&Path>,
) -> Option<PathBuf> {
    let explicit = explicit.map(str::trim).filter(|p| !p.is_empty()).map(PathBuf::from);
    explicit
        .into_iter()
        .chain([
            root.join("controls.ini"),
            root.join("data").join("7952987A").join("controls.ini"),
            bin_dir.join("controls.ini"),
        ])
        .chain(cwd.map(|d| d.join("controls.ini")))
        .find(|p| p.is_file())
}

/// The data folders to take each title's `crashes.log` and `settings.ini`
/// from, with the folder name they get in the zip: the one mindfuckery uses
/// (`configured`, `mindfuckery_core::Config`'s: `MINDFUCKERY_DATA_DIR`, else the user's
/// folder) as `data`, and without the variable (`env_set`) the folder beside
/// mindfuckery as well, which the launchers point the variable at.
fn data_dirs(configured: Option<PathBuf>, env_set: bool, root: &Path) -> Vec<(&'static str, PathBuf)> {
    let beside = root.join("data");
    match configured {
        Some(dir) if env_set || dir == beside => vec![("data", dir)],
        Some(dir) => vec![("data", dir), ("data-beside-mindfuckery", beside)],
        None => vec![("data", beside)],
    }
}

pub fn run() -> Result<()> {
    let exe = std::env::current_exe().context("locating mindfuckery.exe")?;
    let bin_dir = exe.parent().unwrap_or_else(|| Path::new("."));
    let root = bin_dir.parent().unwrap_or(bin_dir);

    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut add_file = |zip_name: String, path: &Path| add_text_file(&mut entries, zip_name, path);

    // 1. logs\*.log beside mindfuckery
    for dir in [root.join("logs"), bin_dir.join("logs")] {
        if let Ok(rd) = fs::read_dir(&dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("log")) {
                    if let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned()) {
                        add_file(format!("logs/{name}"), &p);
                    }
                }
            }
        }
    }

    // 2. options.ini & controls.ini
    let options = root.join("options.ini");
    if options.is_file() {
        add_file("options.ini".to_owned(), &options);
    }
    let explicit = std::env::var("MINDFUCKERY_CONTROLS_INI").ok();
    if let Some(controls) = controls_file(explicit.as_deref(), root, bin_dir, std::env::current_dir().ok().as_deref()) {
        add_file("controls.ini".to_owned(), &controls);
    }

    // 3. data\*\crashes.log & settings.ini
    let configured = mindfuckery_core::Config::load().ok().map(|c| c.data_dir);
    let env_set = std::env::var_os("MINDFUCKERY_DATA_DIR").is_some_and(|v| !v.is_empty());
    for (prefix, data_dir) in data_dirs(configured, env_set, root) {
        if let Ok(rd) = fs::read_dir(&data_dir) {
            for ent in rd.flatten() {
                let sub = ent.path();
                if sub.is_dir() {
                    let title_id = sub.file_name().unwrap_or_default().to_string_lossy();
                    for fname in ["crashes.log", "settings.ini"] {
                        let p = sub.join(fname);
                        if p.is_file() {
                            add_file(format!("{prefix}/{title_id}/{fname}"), &p);
                        }
                    }
                }
            }
        }
    }

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let out_dir = if root.join("logs").is_dir() {
        root.join("logs")
    } else {
        root.to_path_buf()
    };
    let zip_path = out_dir.join(format!("mindfuckery-logs-{stamp}.zip"));
    write_zip(&zip_path, &entries)?;

    for (name, _) in &entries {
        println!("in the zip: {name}");
    }
    if entries.is_empty() {
        println!("No log files found yet.");
    }
    let kb = fs::metadata(&zip_path).map_or(0, |m| m.len()).div_ceil(1024);
    println!("Logs zipped ({kb} KB, Windows username stripped): {}", zip_path.display());
    Ok(())
}

#[cfg(test)]
mod encoding_tests {
    use super::{add_text_file, decode_text};

    #[test]
    fn unicode_entry_names_are_marked_as_utf8_in_both_headers() {
        let name = "logs/日本語.log";
        let dest = std::env::temp_dir().join(format!("mindfuckery-zip-utf8-{}.zip", std::process::id()));
        super::write_zip(&dest, &[(name.to_owned(), Vec::new())]).unwrap();
        let zip = std::fs::read(&dest).unwrap();
        std::fs::remove_file(dest).unwrap();
        let central = 30 + name.len();
        for (flags, filename) in [(6, 30), (central + 8, central + 46)] {
            assert_ne!(u16::from_le_bytes([zip[flags], zip[flags + 1]]) & (1 << 11), 0);
            assert_eq!(&zip[filename..filename + name.len()], name.as_bytes());
        }
    }

    /// A play.log written as UTF-16 LE (with its byte order mark) goes into
    /// the zip, decoded, with the profile path in it redacted. It was left
    /// out before: `fs::read_to_string` refused it and nothing said so.
    #[test]
    fn a_utf16_play_log_is_included_and_redacted() {
        let user = std::env::var("USERNAME").expect("USERNAME, which the redaction reads");
        assert!(user.len() >= 2, "a USERNAME the redaction acts on");
        let text = format!(r"INFO mods: C:\Users\{user}\Mindfuckery\bin\mindfuckery.exe")
            + "\r\nERROR device removed\r\n";
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        let dir = std::env::temp_dir().join(format!("mindfuckery-ziplogs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        let path = dir.join("play.log");
        std::fs::write(&path, &bytes).expect("the log written");
        let mut entries = Vec::new();
        add_text_file(&mut entries, "logs/play.log".to_owned(), &path);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(entries.len(), 1, "the log is in the zip");
        let got = String::from_utf8(entries[0].1.clone()).expect("UTF-8 in the zip");
        assert_eq!(
            got,
            r"INFO mods: C:\Users\<user>\Mindfuckery\bin\mindfuckery.exe".to_owned()
                + "\r\nERROR device removed\r\n"
        );
    }

    #[test]
    fn every_encoding_decodes() {
        let be: Vec<u8> = [0xFE, 0xFF]
            .into_iter()
            .chain("é ok".encode_utf16().flat_map(u16::to_be_bytes))
            .collect();
        assert_eq!(decode_text(&be), "é ok", "UTF-16 BE");
        // Cut off after an odd byte, and a lone surrogate: each a U+FFFD.
        assert_eq!(
            decode_text(&[0xFF, 0xFE, b'o', 0, b'k', 0, b'!']),
            "ok\u{FFFD}"
        );
        assert_eq!(decode_text(&[0xFF, 0xFE, 0x00, 0xD8, b'a', 0]), "\u{FFFD}a");
        assert_eq!(
            decode_text(b"\xEF\xBB\xBFkey = 1"),
            "key = 1",
            "UTF-8 without its mark"
        );
        assert_eq!(decode_text("plain é".as_bytes()), "plain é");
        // A code-page byte (0xE9, é in Windows-1252) is replaced, the rest kept.
        assert_eq!(
            decode_text(b"caf\xE9 crash at +0x19f4f58"),
            "caf\u{FFFD} crash at +0x19f4f58"
        );
    }
}

#[cfg(test)]
mod place_tests {
    use super::{controls_file, data_dirs};
    use std::path::{Path, PathBuf};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mindfuckery-ziplogs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        dir
    }

    /// The controls file mindfuckery loads, in mindfuckery's order: `MINDFUCKERY_CONTROLS_INI`,
    /// beside the folder of `bin`, the title's data folder there, then `bin`.
    #[test]
    fn the_controls_file_is_the_one_mindfuckery_reads() {
        let root = scratch("controls");
        let bin = root.join("bin");
        let title = root.join("data").join("7952987A");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&title).unwrap();
        assert_eq!(controls_file(None, &root, &bin, None), None);
        // The working folder comes last, as in the game's loader.
        let cwd = root.join("cwd");
        std::fs::create_dir_all(&cwd).unwrap();
        std::fs::write(cwd.join("controls.ini"), "w").unwrap();
        assert_eq!(controls_file(None, &root, &bin, Some(&cwd)), Some(cwd.join("controls.ini")));
        std::fs::write(bin.join("controls.ini"), "a").unwrap();
        assert_eq!(controls_file(None, &root, &bin, None), Some(bin.join("controls.ini")));
        assert_eq!(controls_file(None, &root, &bin, Some(&cwd)), Some(bin.join("controls.ini")));
        std::fs::write(title.join("controls.ini"), "b").unwrap();
        assert_eq!(controls_file(None, &root, &bin, None), Some(title.join("controls.ini")));
        std::fs::write(root.join("controls.ini"), "c").unwrap();
        assert_eq!(controls_file(None, &root, &bin, None), Some(root.join("controls.ini")));
        let elsewhere = root.join("mine.ini");
        std::fs::write(&elsewhere, "d").unwrap();
        let given = format!(" {} ", elsewhere.display());
        assert_eq!(controls_file(Some(&given), &root, &bin, None), Some(elsewhere.clone()));
        // A path given that is not there: mindfuckery goes on to its own places.
        let missing = root.join("missing.ini").display().to_string();
        assert_eq!(controls_file(Some(&missing), &root, &bin, None), Some(root.join("controls.ini")));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Without `MINDFUCKERY_DATA_DIR` mindfuckery keeps its data in the user's folder
    /// (`mindfuckery_core::Config`): that one is taken, and the folder beside mindfuckery
    /// too, as the launchers use it. With the variable, that folder only.
    #[test]
    fn the_data_folders_are_the_ones_mindfuckery_writes() {
        let root = Path::new("L:/Mindfuckery");
        let user = PathBuf::from("U:/AppData/Local/mindfuckery/data");
        assert_eq!(
            data_dirs(Some(user.clone()), false, root),
            vec![("data", user.clone()), ("data-beside-mindfuckery", root.join("data"))]
        );
        let set = PathBuf::from("D:/saves");
        assert_eq!(data_dirs(Some(set.clone()), true, root), vec![("data", set)]);
        // The launchers point the variable beside mindfuckery: one folder, once.
        assert_eq!(data_dirs(Some(root.join("data")), false, root), vec![("data", root.join("data"))]);
        assert_eq!(data_dirs(None, false, root), vec![("data", root.join("data"))]);
    }
}
