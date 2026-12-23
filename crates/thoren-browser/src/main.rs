//! Thoren Browser. The program is in the library (lib.rs), so CEF's bootstrap program can load it
//! as a DLL and run it inside its sandbox; this is the same program started directly, for
//! development.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    thoren_browser::run()
}
