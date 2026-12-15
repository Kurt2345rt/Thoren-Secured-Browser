//! What this PC is made of, read to say whether it can run the AI and which model suits it. It is
//! read here and used here: nothing of it is sent anywhere (PRIVACY.md).

use serde_json::{json, Value};
use windows::core::HSTRING;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

const GB: u64 = 1 << 30;

fn processor() -> String {
    let key = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0");
    let name: String = key.and_then(|k| k.get_value("ProcessorNameString")).unwrap_or_default();
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The graphics card with the most memory of its own.
fn graphics() -> (String, u64) {
    let class = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey("SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}");
    let Ok(class) = class else { return Default::default() };
    let mut best: (String, u64) = Default::default();
    for name in class.enum_keys().flatten() {
        let Ok(card) = class.open_subkey(&name) else { continue };
        let Ok(named) = card.get_value::<String, _>("DriverDesc") else { continue };
        let memory: u64 = card.get_value("HardwareInformation.qwMemorySize").unwrap_or(0);
        if best.0.is_empty() || memory > best.1 {
            best = (named, memory);
        }
    }
    best
}

fn free_space() -> u64 {
    let mut free = 0u64;
    let at = HSTRING::from(crate::store::root_dir().ancestors().find(|p| p.exists()).map(|p| p.to_path_buf()).unwrap_or_default().as_os_str());
    let _ = unsafe { GetDiskFreeSpaceExW(&at, Some(&mut free), None, None) };
    free
}

/// Whether the AI runs here: "good", "ok", "low" or "full" (no room), and the sentence for it.
/// `have_engine` is whether the program that runs the models is here already.
pub fn verdict(memory: u64, graphics: u64, free: u64, have_engine: bool) -> (&'static str, &'static str) {
    // Windows reports a little less than a PC is sold with.
    let memory = (memory + GB / 2) / GB;
    let needed = if have_engine { 3 } else { 8 };
    if free < needed * GB {
        ("full", "There is not enough free space for the AI. Free some up first.")
    } else if memory < 7 {
        ("low", "This PC has little memory. Only the smallest model will run, and slowly.")
    } else if memory >= 15 && graphics >= 6 * GB {
        ("good", "This PC runs the AI well.")
    } else if memory >= 15 {
        ("ok", "This PC can run the AI. Without a strong graphics card the answers come slowly.")
    } else {
        ("ok", "This PC can run the smaller models.")
    }
}

/// For the pages that show it.
pub fn report() -> Value {
    let (card, card_memory) = graphics();
    let (memory, free) = (crate::limits::total_memory(), free_space());
    let have_engine = crate::ollama::installed();
    let (level, text) = verdict(memory, card_memory, free, have_engine);
    json!({
        "processor": processor(),
        "cores": std::thread::available_parallelism().map_or(0, |n| n.get()),
        "memory": (memory + GB / 2) / GB,
        "graphics": card,
        "graphicsMemory": (card_memory + GB / 2) / GB,
        "free": free / GB,
        "level": level,
        "verdict": text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_a_pc_can_do() {
        let level = |memory: u64, card: u64, free: u64, engine: bool| verdict(memory * GB - GB / 8, card * GB, free * GB, engine).0;
        assert_eq!(level(16, 8, 100, false), "good");
        assert_eq!(level(16, 0, 100, false), "ok");
        assert_eq!(level(8, 8, 100, false), "ok");
        assert_eq!(level(4, 0, 100, false), "low");
        assert_eq!(level(16, 8, 5, false), "full");
        assert_eq!(level(16, 8, 5, true), "good");
    }
}
