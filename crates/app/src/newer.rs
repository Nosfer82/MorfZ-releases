//! New versions: asks GitHub, fetches, and hands over to the installer. The same file in AndroidZ, MeshZ and MorfZ, apart from the name.
//! Master copy: `E:\projects\apps\shared\tauri\newer.rs`.
use crate::{install, update};
use serde_json::{Value, json};
use std::{process::Command, sync::atomic::{AtomicBool, Ordering::Relaxed}};
use tauri::{AppHandle, Emitter};

macro_rules! name { () => { "MorfZ" } }
static HALT: AtomicBool = AtomicBool::new(false);
static GOING: AtomicBool = AtomicBool::new(false);
struct Going;
impl Drop for Going {
    fn drop(&mut self) {
        GOING.store(false, Relaxed);
    }
}

fn page() -> update::App {
    // Tests ask a server on this PC, and only with a data folder of their own.
    #[cfg(any(test, debug_assertions))]
    let test = {
        let up = name!().to_uppercase();
        std::env::var(format!("{up}_UPDATE_URL")).ok().filter(|_| std::env::var_os(format!("{up}_DATA")).is_some())
    };
    #[cfg(not(any(test, debug_assertions)))]
    let test = None;
    update::App { repo: concat!("Nosfer82/", name!(), "-releases"), file: concat!(name!(), "-Setup.exe"), version: env!("CARGO_PKG_VERSION"), test }
}
/// Is there a newer version? `install` tells whether it can be put in place from here; a portable copy is renewed by hand.
#[tauri::command(async)]
pub fn update_look() -> Result<Value, String> {
    update::tidy(&page());
    update::look(&page()).map(|n| n.map_or(Value::Null, |n| json!({"version": n.version, "install": install::here()})))
}
/// Fetches the newer version, makes sure of it and starts its installer, which waits until this window is closed and then opens the new one.
#[tauri::command(async)]
pub fn update_go(handle: AppHandle) -> Result<(), String> {
    if !install::here() {
        return Err("portable".into());
    }
    if GOING.swap(true, Relaxed) {
        return Err("busy".into());
    }
    let _g = Going;
    HALT.store(false, Relaxed);
    let n = update::look(&page())?.ok_or("none")?;
    let f = update::fetch(&page(), &n, &HALT, |s| drop(handle.emit("update", s)))?;
    Command::new(f).arg("--update").spawn().map(drop).map_err(|e| e.to_string())
}
#[tauri::command]
pub fn update_stop() {
    HALT.store(true, Relaxed)
}
#[tauri::command]
pub fn update_page() {
    let explorer = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("explorer.exe");
    let _ = Command::new(explorer).arg(concat!("https://github.com/Nosfer82/", name!(), "-releases/releases/latest")).spawn();
}
