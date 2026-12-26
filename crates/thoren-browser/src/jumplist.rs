//! The menu a right click on Thoren's taskbar button shows: new windows, and pages opened lately.
//!
//! The recent pages are left out in a kids profile and when history is cleared on exit, and the
//! list is made again when history is cleared. A Tor window never writes it.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{DestinationList, EnumerableObjectCollection, ICustomDestinationList, IShellLinkW, ShellLink};

use crate::{family, history, pages, profiles, store, tor};

/// How many pages the Recent part holds.
const RECENT: usize = 8;

static LAST: AtomicU64 = AtomicU64::new(0);

/// Makes the list again on a thread of its own.
pub fn refresh() {
    std::thread::spawn(refresh_now);
}

/// Like `refresh`, at most once a minute: for every page visited.
pub fn refresh_later() {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if now.saturating_sub(LAST.load(Ordering::Relaxed)) >= 60 {
        LAST.store(now, Ordering::Relaxed);
        refresh();
    }
}

/// Makes the list again before returning: for the moment the program ends.
pub fn refresh_now() {
    // The installed browser only: a Tor window keeps nothing.
    if tor::is_window() || cfg!(test) {
        return;
    }
    let kid = family::window_is_kid();
    let hide = kid || store::Settings::load().b("clear_on_exit");
    let recent = if hide { Vec::new() } else { newest(&history::all()) };
    let files = if hide { Vec::new() } else { crate::media::recent_files() };
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if let Err(e) = build(kid, &files, &recent) {
            thoren_core::log::write(format!("Thoren Browser: the taskbar menu could not be made ({e})"));
        }
        if com.is_ok() {
            CoUninitialize();
        }
    }
}

/// Takes the list away again, on uninstall.
pub fn remove() {
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if let Ok(list) = CoCreateInstance::<_, ICustomDestinationList>(&DestinationList, None, CLSCTX_INPROC_SERVER) {
            let _ = list.DeleteList(PCWSTR::null());
        }
        if com.is_ok() {
            CoUninitialize();
        }
    }
}

/// The pages opened last, newest first and each once: (address, name).
fn newest(visits: &[history::Visit]) -> Vec<(String, String)> {
    let mut seen = std::collections::HashSet::new();
    visits
        .iter()
        .rev()
        .filter(|v| safe_argument(&v.url) && !pages::is_internal(&v.url) && seen.insert(v.url.as_str()))
        .take(RECENT)
        .map(|v| {
            let title = v.title.trim();
            (v.url.clone(), if title.is_empty() { v.url.clone() } else { title.to_string() })
        })
        .collect()
}

/// A web address that can go on a command line in quotes without ending them.
fn safe_argument(url: &str) -> bool {
    store::is_web_url(url) && !url.contains('"') && !url.ends_with('\\') && url.len() < 1800
}

unsafe fn build(kid: bool, files: &[std::path::PathBuf], recent: &[(String, String)]) -> windows::core::Result<()> {
    let exe = std::env::current_exe().map_err(|_| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
    // The profile in use, so that the entries open in it.
    let profile = if profiles::current() == profiles::FIRST { String::new() } else { format!("--profile {} ", profiles::current()) };
    let list: ICustomDestinationList = CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
    let mut slots = 0u32;
    // What someone removed from the list by hand: Windows refuses a list that brings it back.
    let removed: IObjectArray = list.BeginList(&mut slots)?;
    let mut gone = Vec::new();
    for i in 0..removed.GetCount().unwrap_or(0) {
        if let Ok(link) = removed.GetAt::<IShellLinkW>(i) {
            let mut text = [0u16; 2048];
            if link.GetArguments(&mut text).is_ok() {
                gone.push(String::from_utf16_lossy(&text[..text.iter().position(|c| *c == 0).unwrap_or(text.len())]));
            }
        }
    }
    // Files opened lately, the way Windows lists them for other programs.
    let opened: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
    let mut any_file = false;
    for path in files {
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
        // After "--" nothing is read as a switch. A Windows file name cannot hold a quote.
        let arguments = format!("{profile}-- \"{}\"", path.display());
        if !gone.contains(&arguments) && arguments.len() < 1800 {
            opened.AddObject(&link(&exe, &arguments, &name)?)?;
            any_file = true;
        }
    }
    if any_file {
        let _ = list.AppendCategory(w!("Recent files"), &opened.cast::<IObjectArray>()?);
    }
    let pages: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
    let mut any = false;
    for (url, title) in recent {
        let arguments = format!("{profile}\"{url}\"");
        if !gone.contains(&arguments) {
            pages.AddObject(&link(&exe, &arguments, title)?)?;
            any = true;
        }
    }
    if any {
        // Refused when Windows is set not to show recent items: the tasks still go in.
        let _ = list.AppendCategory(w!("Recent pages"), &pages.cast::<IObjectArray>()?);
    }
    let tasks: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
    let wanted: &[(&str, &str)] = if kid {
        &[("New window", "--new-window")]
    } else {
        &[("New window", "--new-window"), ("New private window", "--private-window"), ("New Tor window", "--tor-window")]
    };
    for (title, argument) in wanted {
        tasks.AddObject(&link(&exe, &format!("{profile}{argument}"), title)?)?;
    }
    list.AddUserTasks(&tasks.cast::<IObjectArray>()?)?;
    list.CommitList()
}

/// One entry: Thoren started with these arguments, shown with this name and Thoren's icon.
unsafe fn link(exe: &Path, arguments: &str, title: &str) -> windows::core::Result<IShellLinkW> {
    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
    let path = HSTRING::from(exe);
    link.SetPath(&path)?;
    link.SetArguments(&HSTRING::from(arguments))?;
    link.SetIconLocation(&path, 0)?;
    let store: IPropertyStore = link.cast()?;
    let name: String = title.chars().filter(|c| !c.is_control()).take(80).collect();
    store.SetValue(&PKEY_Title, &PROPVARIANT::from(name.as_str()))?;
    store.Commit()?;
    Ok(link)
}

#[cfg(test)]
mod tests {
    use super::{newest, safe_argument};
    use crate::history::Visit;

    fn visit(url: &str, title: &str) -> Visit {
        Visit { time: 0, url: url.into(), title: title.into() }
    }

    #[test]
    fn recent_pages_are_newest_first_and_each_once() {
        let list = [visit("https://a.example/", "A"), visit("https://b.example/", ""), visit("https://a.example/", "A again")];
        assert_eq!(newest(&list), [("https://a.example/".to_string(), "A again".to_string()), ("https://b.example/".to_string(), "https://b.example/".to_string())]);
    }

    #[test]
    fn an_address_cannot_break_out_of_its_quotes() {
        assert!(safe_argument("https://a.example/?q=1&b=2"));
        for wrong in ["https://a.example/\" --no-sandbox", "https://a.example/\\", "file:///c:/x", "--private-window", ""] {
            assert!(!safe_argument(wrong), "{wrong}");
        }
    }
}
