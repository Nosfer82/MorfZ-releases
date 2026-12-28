//! MorfZ-Setup.exe: unpacks MorfZ into a new temporary folder, lets it install itself, and cleans up.
//! Needs nothing but Windows itself, so it also starts where Microsoft's C++ files are missing.
#![windows_subsystem = "windows"]
use std::{fs, io::Cursor, path::Path, process::Command, ptr::null_mut, time::Duration};
use windows_sys::Win32::{Globalization::GetUserDefaultUILanguage, System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories}, UI::WindowsAndMessaging::{MB_ICONWARNING, MessageBoxW}};

const PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.zip"));

fn say(en: &str, el: &str) {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let t = if unsafe { GetUserDefaultUILanguage() } & 0x3FF == 0x08 { el } else { en };
    unsafe { MessageBoxW(null_mut(), wide(t).as_ptr(), wide("MorfZ").as_ptr(), MB_ICONWARNING) };
}
fn unpack(to: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut z = zip::ZipArchive::new(Cursor::new(PAYLOAD))?;
    for i in 0..z.len() {
        let mut f = z.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        // Files of the program and of its folders "tools" and "licences", never deeper.
        let name = f.enclosed_name().filter(|n| n.components().count() <= 2).ok_or("name")?;
        if let Some(d) = name.parent() {
            fs::create_dir_all(to.join(d))?;
        }
        std::io::copy(&mut f, &mut fs::File::create_new(to.join(name))?)?;
    }
    Ok(())
}
fn main() {
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
    let done = tempfile::Builder::new().prefix("MorfZ-setup-").tempdir().map_err(Into::into).and_then(|t| {
        unpack(t.path())?;
        let exe = t.path().join("MorfZ.exe");
        Command::new(&exe).arg("--setup").args(std::env::args().skip(1).filter(|a| a == "--update")).current_dir(t.path()).status()?;
        for _ in 0..20 {
            if fs::remove_file(&exe).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Ok::<_, Box<dyn std::error::Error>>(())
    });
    if done.is_err() {
        say("MorfZ could not be unpacked. Copy the installer again, and check that the disk is not full.", "Το MorfZ δεν αποσυμπιέστηκε. Αντίγραψε ξανά το πρόγραμμα εγκατάστασης και έλεγξε ότι ο δίσκος δεν είναι γεμάτος.");
    }
}
