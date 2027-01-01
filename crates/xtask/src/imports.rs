//! What a Windows program needs in order to start: the libraries its import
//! tables name, and a check that each of them comes with Windows. What was
//! built on a computer with Visual Studio starts there whatever it names.

use std::fs;
use std::path::Path;

/// The libraries of Windows itself that the programs may name. Add one only
/// once it is known to be in System32 on a clean Windows, Server included. The
/// C and C++ runtimes aren't: they are linked in (.cargo/config.toml).
const OF_WINDOWS: &[&str] = &[
    "advapi32", "bcrypt", "bcryptprimitives", "combase", "comctl32", "coremessaging", "crypt32", "d2d1", "d3d11", "dcomp", "dwmapi", "dwrite",
    "dxgi", "gdi32", "imm32", "iphlpapi", "kernel32", "mmdevapi", "msvcrt", "ntdll", "ole32", "oleaut32", "opengl32", "setupapi", "shell32",
    "shlwapi", "uiautomationcore", "user32", "userenv", "windowscodecs", "ws2_32", "wtsapi32",
];

/// These may only be looked for when first called (delay-loaded): Media
/// Foundation is not part of Windows Server nor of the N editions.
const WHEN_CALLED: &[&str] = &["mf", "mfplat", "mfreadwrite"];

/// Fails, naming them, when a program needs libraries Windows doesn't bring.
pub fn check(programs: &[&str]) -> Result<(), String> {
    let mut wrong = Vec::new();
    for program in programs {
        let bytes = fs::read(Path::new(program)).map_err(|e| format!("{program}: {e}"))?;
        let (at_start, later) = read(&bytes).ok_or_else(|| format!("{program}: not a Windows program this can read"))?;
        let missing = unexpected(&at_start, &later);
        if !missing.is_empty() {
            wrong.push(format!("{program} needs {}", missing.join(", ")));
        } else {
            println!("{program}: only Windows' own libraries ({} at start, {} when called)", at_start.len(), later.len());
        }
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(format!("not all of these come with Windows:\n{}", wrong.join("\n")))
    }
}

/// Which of the names a clean Windows can't be counted on to have.
fn unexpected(at_start: &[String], later: &[String]) -> Vec<String> {
    let has = |list: &[&str], name: &str| {
        let name = name.to_ascii_lowercase();
        let name = name.strip_suffix(".dll").unwrap_or(&name);
        // API sets are names Windows answers itself; the C runtime's aren't
        // wanted, as it is linked in.
        list.contains(&name) || name.starts_with("api-ms-win-core-") || name.starts_with("api-ms-win-shcore-")
    };
    let mut missing: Vec<String> = at_start.iter().filter(|n| !has(OF_WINDOWS, n)).cloned().collect();
    missing.extend(later.iter().filter(|n| !has(OF_WINDOWS, n) && !has(WHEN_CALLED, n)).cloned());
    missing
}

/// The names in a program's import table and in its delay-load table.
fn read(pe: &[u8]) -> Option<(Vec<String>, Vec<String>)> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(pe.get(at..at + 2)?.try_into().ok()?) as usize);
    let u32_at = |at: usize| Some(u32::from_le_bytes(pe.get(at..at + 4)?.try_into().ok()?) as usize);
    let header = u32_at(0x3c)?;
    if pe.get(..2)? != b"MZ" || pe.get(header..header + 4)? != b"PE\0\0" {
        return None;
    }
    let sections = u16_at(header + 6)?;
    let optional = header + 24;
    // PE32 or PE32+: where the directories' count and table are.
    let directories = optional
        + match u16_at(optional)? {
            0x10b => 96,
            0x20b => 112,
            _ => return None,
        };
    let count = u32_at(directories - 4)?;
    let table = optional + u16_at(header + 20)?;
    let offset = |address: usize| {
        (0..sections).find_map(|i| {
            let section = table + i * 40;
            let (size, start, raw_size, raw) = (u32_at(section + 8)?, u32_at(section + 12)?, u32_at(section + 16)?, u32_at(section + 20)?);
            (address >= start && address < start + size.max(raw_size)).then(|| raw + (address - start))
        })
    };
    let text = |address: usize| {
        let from = pe.get(offset(address)?..)?;
        let end = from.iter().position(|&b| b == 0)?;
        Some(std::str::from_utf8(&from[..end]).ok()?.to_string())
    };
    // The names a directory lists: one entry of `size` bytes each, the name's
    // address at `name` in it, until an entry that has none.
    let names = |index: usize, size: usize, name: usize| -> Option<Vec<String>> {
        let mut found = Vec::new();
        let address = if index < count { u32_at(directories + index * 8)? } else { 0 };
        if address == 0 {
            return Some(found);
        }
        let mut entry = offset(address)?;
        loop {
            match u32_at(entry + name)? {
                0 => return Some(found),
                at => found.push(text(at)?),
            }
            entry += size;
        }
    };
    Some((names(1, 20, 12)?, names(13, 32, 4)?))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_runtime_to_install_first_is_found() {
        let list = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let at_start = list(&["KERNEL32.dll", "api-ms-win-core-path-l1-1-0.dll", "VCRUNTIME140.dll", "api-ms-win-crt-heap-l1-1-0.dll", "mfplat.dll"]);
        let later = list(&["mf.dll", "MSVCP140.dll"]);
        assert_eq!(super::unexpected(&at_start, &later), ["VCRUNTIME140.dll", "api-ms-win-crt-heap-l1-1-0.dll", "mfplat.dll", "MSVCP140.dll"]);
    }

    /// This test is built as the programs are, so it holds .cargo/config.toml.
    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    fn what_is_built_here_needs_nothing_installed() {
        let program = std::env::current_exe().unwrap();
        let (at_start, later) = super::read(&std::fs::read(program).unwrap()).unwrap();
        assert!(at_start.iter().any(|n| n.eq_ignore_ascii_case("kernel32.dll")), "{at_start:?}");
        assert_eq!(super::unexpected(&at_start, &later), Vec::<String>::new());
    }
}
