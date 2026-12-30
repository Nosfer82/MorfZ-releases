//! Putting MorfZ on a PC and taking it off again, for one user and without administrator rights. Method from Kouti and TorrentZ.
//! Its engines are one folder that is MorfZ's own: renewed and removed as a whole. Settings go only when the person says so.
use crate::{engines, halves, settings};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{ffi::{OsStr, OsString}, fs, io, os::windows::{ffi::OsStrExt, process::CommandExt}, path::{Path, PathBuf}, process::Command, ptr::null, sync::atomic::{AtomicBool, Ordering}, time::Duration};
use tauri::{RunEvent, WebviewUrl, WebviewWindowBuilder, window::Color};
use windows_sys::Win32::{System::Registry::{HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RRF_RT_REG_SZ, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW}};

const EXE: &str = "MorfZ.exe";
/// Everything that is installed, and so everything that is ever removed. A test compares it with what is packed.
pub const FILES: [&str; 4] = [EXE, "GPL.txt", "Licences.txt", "Manual.html"];
const FOLDERS: [&str; 1] = ["engines"];
/// Beside the program while it installs.
const PACK: &str = "engines.zip";
const UNINSTALL: &str = "Microsoft\\Windows\\CurrentVersion\\Uninstall\\MorfZ";

fn testing() -> bool { std::env::var_os("MORFZ_DATA").is_some() }
use crate::greek;
fn wide(s: impl AsRef<OsStr>) -> Vec<u16> { s.as_ref().encode_wide().chain([0]).collect() }
fn exe_folder() -> PathBuf { std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf())).unwrap_or_default() }
fn same(a: &Path, b: &Path) -> bool { matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b) }

/// The part of the registry that is written; tests use another one.
struct Reg(String);
impl Reg {
    fn real() -> Self { Reg(if testing() { "Software\\MorfZTest" } else { "Software" }.into()) }
    fn raw(&self, key: &str, name: &str, kind: u32, p: *const std::ffi::c_void, n: usize) -> io::Result<()> {
        let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, wide(format!("{}\\{key}", self.0)).as_ptr(), wide(name).as_ptr(), kind, p, n as u32) };
        if r == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(r as i32)) }
    }
    fn set(&self, key: &str, name: &str, v: impl AsRef<OsStr>) -> io::Result<()> { let v = wide(v); self.raw(key, name, REG_SZ, v.as_ptr().cast(), v.len() * 2) }
    fn number(&self, key: &str, name: &str, v: u32) -> io::Result<()> { self.raw(key, name, REG_DWORD, (&raw const v).cast(), 4) }
    fn get(&self, key: &str, name: &str) -> Option<String> {
        let mut b = [0u16; 2048];
        let mut n = size_of_val(&b) as u32;
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(format!("{}\\{key}", self.0)).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, null::<u32>().cast_mut(), b.as_mut_ptr().cast(), &mut n) };
        (r == 0).then(|| String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]))
    }
    fn forget(&self) { unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(format!("{}\\{UNINSTALL}", self.0)).as_ptr()) }; }
    fn installed(&self) -> Option<PathBuf> { self.get(UNINSTALL, "InstallLocation").map(PathBuf::from).filter(|p| p.join(EXE).is_file()) }
    /// The entry in the list of programs in Windows Settings.
    fn listed(&self, dir: &Path) -> io::Result<()> {
        let exe = dir.join(EXE);
        let size: u64 = crate::files(&[dir.to_path_buf()], 20_000).iter().filter_map(|f| Some(fs::metadata(f).ok()?.len())).sum();
        for (n, v) in [("DisplayName", "MorfZ".into()), ("DisplayVersion", env!("CARGO_PKG_VERSION").into()), ("Publisher", "Nosfer82".into()), ("DisplayIcon", format!("{},0", exe.display())), ("InstallLocation", dir.display().to_string()), ("UninstallString", format!("\"{}\" --uninstall", exe.display()))] {
            self.set(UNINSTALL, n, v)?;
        }
        self.number(UNINSTALL, "EstimatedSize", (size / 1024) as u32)?;
        self.number(UNINSTALL, "NoModify", 1)?;
        self.number(UNINSTALL, "NoRepair", 1)
    }
}

/// Is this very file running, apart from us?
fn runs(exe: &Path) -> bool { any(exe, |_| true) }
/// The same, but only one with a window. Those that serve agents have none, and may go on with the old file.
fn works(exe: &Path) -> bool {
    use windows_sys::Win32::{Foundation::{HWND, LPARAM}, UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetWindowThreadProcessId}};
    unsafe extern "system" fn look(h: HWND, p: LPARAM) -> i32 {
        unsafe {
            let (want, mut of, mut name) = (&mut *(p as *mut (u32, bool)), 0, [0u16; 64]);
            GetWindowThreadProcessId(h, &mut of);
            let n = GetClassNameW(h, name.as_mut_ptr(), 64).max(0) as usize;
            // Every program made with Tauri has this one, seen by nobody.
            want.1 |= of == want.0 && String::from_utf16_lossy(&name[..n]) == "Tao Thread Event Target";
            !want.1 as i32
        }
    }
    any(exe, |id| {
        let mut want = (id, false);
        unsafe { EnumWindows(Some(look), &raw mut want as LPARAM) };
        want.1
    })
}
fn any(exe: &Path, also: impl Fn(u32) -> bool) -> bool {
    use windows_sys::Win32::{Foundation::{CloseHandle, INVALID_HANDLE_VALUE}, System::{Diagnostics::ToolHelp::*, Threading::{GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW}}};
    let (Ok(want), Some(name)) = (fs::canonicalize(exe), exe.file_name().map(|n| n.to_string_lossy().into_owned())) else { return false };
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE { return false }
        let mut p: PROCESSENTRY32W = std::mem::zeroed();
        p.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let (mut more, mut found) = (Process32FirstW(snap, &mut p) != 0, false);
        while more && !found {
            let len = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len());
            if p.th32ProcessID != GetCurrentProcessId() && String::from_utf16_lossy(&p.szExeFile[..len]).eq_ignore_ascii_case(&name) {
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, p.th32ProcessID);
                if !h.is_null() {
                    let (mut b, mut n) = (vec![0u16; 32768], 32768u32);
                    found = QueryFullProcessImageNameW(h, 0, b.as_mut_ptr(), &mut n) != 0 && fs::canonicalize(String::from_utf16_lossy(&b[..n as usize])).is_ok_and(|f| f == want) && also(p.th32ProcessID);
                    CloseHandle(h);
                }
            }
            more = Process32NextW(snap, &mut p) != 0;
        }
        CloseHandle(snap);
        found
    }
}
/// Nothing is replaced or removed under a program that runs. The person closes it.
fn at_rest(dir: &Path, removes: bool) -> Result<(), String> {
    let exe = dir.join(EXE);
    for _ in 0..if auto() { 100 } else { 0 } { if !works(&exe) { break } std::thread::sleep(Duration::from_millis(200)); }
    if if removes { runs(&exe) } else { works(&exe) } { Err("still_runs".into()) } else { Ok(()) }
}

/// A folder of its own: new, empty, or already MorfZ's. Never a portable copy, whose settings lie beside it.
fn suitable(dir: &Path) -> Result<(), &'static str> {
    if !dir.is_absolute() || dir.parent().is_none() || dir.to_string_lossy().starts_with("\\\\") { return Err("bad_folder") }
    if dir.join("portable").exists() { return Err("folder_portable") }
    match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("bad_folder"),
        Ok(mut l) => if l.next().is_none() || dir.join(EXE).is_file() { Ok(()) } else { Err("folder_used") },
    }
}
/// Unpacks them beside the old ones; nothing is replaced yet.
fn unpack(zip: &Path, dir: &Path) -> Result<PathBuf, String> {
    let to = dir.join("engines.new");
    let _ = fs::remove_dir_all(&to);
    let r = (|| {
        let mut z = zip::ZipArchive::new(io::BufReader::new(fs::File::open(zip)?))?;
        for i in 0..z.len() {
            let mut f = z.by_index(i)?;
            if f.is_dir() { continue }
            let p = to.join(f.enclosed_name().ok_or("name")?);
            fs::create_dir_all(p.parent().ok_or("name")?)?;
            io::copy(&mut f, &mut fs::File::create_new(p)?)?;
        }
        Ok::<_, Box<dyn std::error::Error>>(())
    })();
    r.map(|()| to.clone()).map_err(|e| { let _ = fs::remove_dir_all(&to); let _ = fs::remove_dir(dir); format!("disk: {e}") })
}
/// The user may have renewed the download tools since; the newer of the two stays, each for itself.
/// If one cannot say its version, or cannot be copied, the packed one is taken.
fn keep_newer(old: &Path, new: &Path, version: impl Fn(&Path, &str) -> Option<Vec<u64>>) {
    for (tool, at) in [("yt-dlp", "yt-dlp"), ("gallery-dl", "gallery-dl.exe")] {
        if !old.join(at).exists() || version(old, tool).zip(version(new, tool)).is_none_or(|(a, b)| a <= b) { continue }
        let part = new.join(format!("{tool}.kept"));
        if copy_all(&old.join(at), &part).and_then(|()| swap(&part, &new.join(at))).is_err() { clear(&part); }
    }
}
fn copy_all(from: &Path, to: &Path) -> io::Result<()> {
    if !from.is_dir() { return fs::copy(from, to).map(drop) }
    fs::create_dir_all(to)?;
    fs::read_dir(from)?.try_for_each(|e| { let e = e?; copy_all(&e.path(), &to.join(e.file_name())) })
}
/// A file or a folder.
fn clear(p: &Path) { let _ = fs::remove_dir_all(p); let _ = fs::remove_file(p); }
fn swap(new: &Path, at: &Path) -> io::Result<()> {
    let old = at.with_extension("old");
    clear(&old);
    let had = at.exists();
    // The tools in it were just asked for their version, and a virus scanner may still look at them.
    for _ in 0..20 { if !had || fs::rename(at, &old).is_ok() { break } std::thread::sleep(Duration::from_millis(100)); }
    if had && at.exists() { fs::rename(at, &old).inspect_err(|_| clear(new))?; }
    fs::rename(new, at).inspect_err(|_| if had { drop(fs::rename(&old, at)) })?;
    clear(&old);
    Ok(())
}
fn copy_files(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(f) = FILES.iter().find(|f| !from.join(f).is_file()) { return Err(io::Error::new(io::ErrorKind::NotFound, *f)) }
    let all = FILES;
    fs::create_dir_all(to)?;
    // All are there before the first one is replaced.
    let part = |f: &str| to.join(format!("{f}.new"));
    let r = all.iter().try_for_each(|f| fs::copy(from.join(f), part(f)).map(drop)).and_then(|()| all.iter().try_for_each(|f| put(&part(f), &to.join(f))));
    if r.is_err() { all.iter().for_each(|f| drop(fs::remove_file(part(f)))); }
    r
}
/// Puts a file in the place of another. One that an agent still uses cannot be replaced, but Windows lets it step aside;
/// the agent goes on with the old one until it starts again.
fn put(new: &Path, at: &Path) -> io::Result<()> {
    olds(at).for_each(|p| drop(fs::remove_file(p)));
    let Err(e) = fs::rename(new, at) else { return Ok(()) };
    let Some(aside) = olds(at).find(|p| !p.exists()) else { return Err(e) };
    fs::rename(at, &aside)?;
    fs::rename(new, at).inspect_err(|_| drop(fs::rename(&aside, at)))
}
fn olds(at: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    let at = at.as_os_str().to_owned();
    (1..20).map(move |n| [&at, OsStr::new(&format!(".old{n}"))].into_iter().collect::<OsString>().into())
}
/// By name only, so nothing else that lies in the folder is touched; a folder goes only when it is empty.
fn remove_files(dir: &Path) {
    for f in FILES.iter() { olds(&dir.join(f)).chain([dir.join(f)]).for_each(|p| drop(fs::remove_file(p))); }
    // Nobody else puts anything in there.
    if dir.join("engines\\ffmpeg.exe").is_file() { let _ = fs::remove_dir_all(dir.join("engines")); }
    for d in ["engines.new", "engines.old"] { let _ = fs::remove_dir_all(dir.join(d)); }
    let _ = fs::remove_dir(dir);
}
fn desktop() -> PathBuf {
    use windows::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_Desktop, KF_FLAG_DEFAULT, SHGetKnownFolderPath}};
    unsafe {
        if let Ok(p) = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None) {
            let s = p.to_string();
            CoTaskMemFree(Some(p.0.cast()));
            if let Ok(s) = s { return s.into() }
        }
    }
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Desktop")
}
fn links() -> [PathBuf; 2] {
    if testing() { return ["start.lnk", "desktop.lnk"].map(|n| settings::home().join(n)) }
    [PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Microsoft\\Windows\\Start Menu\\Programs\\MorfZ.lnk"), desktop().join("MorfZ.lnk")]
}
fn shortcut(exe: &Path, at: &Path) -> windows::core::Result<()> {
    use windows::{Win32::{System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile}, UI::Shell::{IShellLinkW, ShellLink}}, core::{HSTRING, Interface}};
    unsafe {
        let uninit = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let r = (|| {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_ALL)?;
            l.SetPath(&HSTRING::from(exe.as_os_str()))?;
            l.SetWorkingDirectory(&HSTRING::from(exe.parent().unwrap_or(exe).as_os_str()))?;
            l.cast::<IPersistFile>()?.Save(&HSTRING::from(at.as_os_str()), true)
        })();
        if uninit { CoUninitialize(); }
        r
    }
}
/// This program itself can only go once it has ended, and its last message may stay open for a while.
fn finish_later(dir: &Path) -> io::Result<()> {
    let names: Vec<_> = FILES.iter().filter(|f| dir.join(f).exists()).collect();
    if names.is_empty() { return Ok(()) }
    // The folder goes in as a variable, so that no character in it means anything to cmd.
    // cmd skips the rest of a line after an "if" that is not true, hence the brackets around each one.
    // Each file is tried until it is gone: a virus scanner may hold one a little longer than the others.
    let del = names.iter().map(|f| format!("(if exist \"{f}\" (ping -n 2 127.0.0.1 >nul & del /f /q \"{f}\"))")).collect::<Vec<_>>().join(" & ");
    let gone = names.iter().map(|f| format!("if not exist \"{f}\"")).collect::<Vec<_>>().join(" ");
    let inner = FOLDERS.map(|d| format!("(if exist \"{d}\" rd \"{d}\")")).join(" & ");
    let line = OsString::from(format!("/d /v:on /c \"cd /d \"!MORFZ_DIR!\" && (for /l %i in (1,1,7200) do @({del} & {gone} ({inner} & cd /d \"%SystemRoot%\" & rd \"!MORFZ_DIR!\" & exit)))\""));
    Command::new(PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32\\cmd.exe")).raw_arg(line).env("MORFZ_DIR", dir).current_dir(std::env::temp_dir()).creation_flags(0x0800_0000 /* no window */).spawn().map(drop)
}

static REMOVES: AtomicBool = AtomicBool::new(false);
/// Is this the installed copy? A portable one is not touched by an installer.
pub fn here() -> bool { Reg::real().installed().is_some_and(|d| same(&d, &exe_folder())) }
/// Started by the program itself, which is just closing.
fn auto() -> bool { std::env::args().any(|a| a == "--update") }

#[tauri::command(async)]
fn setup_state() -> Value {
    let at = Reg::real().installed();
    json!({
        "removes": REMOVES.load(Ordering::Relaxed),
        "language": if greek() { "el" } else { "en" },
        "version": env!("CARGO_PKG_VERSION"),
        "installed": at,
        "auto": at.is_some() && auto(),
        "folder": at.clone().unwrap_or_else(|| PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Programs\\MorfZ")),
        "start_menu": at.is_none() || links()[0].is_file(),
        // The user wants a shortcut from every installer, also when an older install had none.
        "desktop": true,
        "complete": exe_folder().join(PACK).is_file() && FILES.iter().all(|f| exe_folder().join(f).is_file()),
    })
}
#[derive(Deserialize)]
struct Choice { folder: PathBuf, start_menu: bool, desktop: bool }
#[tauri::command(async)]
fn setup_install(choice: Choice) -> Result<PathBuf, String> {
    let text = |e: io::Error| format!("disk: {e}");
    let dir = std::path::absolute(&choice.folder).map_err(text)?;
    suitable(&dir)?;
    if same(&exe_folder(), &dir) { return Err("bad_folder".into()) }
    let r = Reg::real();
    let before = r.installed();
    for d in before.iter().chain([&dir]) { at_rest(d, false)?; }
    let fresh = unpack(&exe_folder().join(PACK), &dir)?;
    keep_newer(&before.as_ref().unwrap_or(&dir).join(FOLDERS[0]), &fresh, engines::version);
    copy_files(&exe_folder(), &dir).map_err(text)?;
    swap(&fresh, &dir.join(FOLDERS[0])).map_err(text)?;
    r.listed(&dir).map_err(text)?;
    let exe = dir.join(EXE);
    for (on, at) in [choice.start_menu, choice.desktop].into_iter().zip(links()) {
        if on { shortcut(&exe, &at).map_err(|e| e.message())?; } else { let _ = fs::remove_file(at); }
    }
    if let Some(old) = before.filter(|o| !same(o, &dir)) { remove_files(&old); }
    Ok(dir)
}
#[tauri::command(async)]
fn setup_remove(keep: bool) -> Result<(), String> {
    let r = Reg::real();
    let dir = r.installed().ok_or("not_installed")?;
    at_rest(&dir, true)?;
    r.forget();
    links().iter().for_each(|l| drop(fs::remove_file(l)));
    halves::tidy(&settings::home());
    if !keep {
        // Only what MorfZ itself wrote, by name.
        let home = settings::home();
        for f in ["settings.json", "check.json"] { let _ = fs::remove_file(home.join(f)); }
        // The sign-ins, and what the download tools remember.
        for d in ["accounts", "cache", "halves"] { let _ = fs::remove_dir_all(home.join(d)); }
        let _ = fs::remove_dir(home);
        if !testing() { let _ = fs::remove_dir_all(PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("app.morfz").join("EBWebView")); }
    }
    remove_files(&dir);
    finish_later(&dir).map_err(|e| e.to_string())
}
#[tauri::command(async)]
fn choose_folder(window: tauri::WebviewWindow) -> Option<PathBuf> { rfd::FileDialog::new().set_parent(&window).pick_folder() }
#[tauri::command]
fn setup_open() -> Result<(), String> {
    let dir = Reg::real().installed().ok_or("not_installed")?;
    Command::new(dir.join(EXE)).current_dir(&dir).spawn().map(drop).map_err(|e| e.to_string())
}

/// `MorfZ.exe --setup` and `--uninstall`: only this window, no devices.
pub fn run(removes: bool) {
    REMOVES.store(removes, Ordering::Relaxed);
    let web = std::env::temp_dir().join(format!("MorfZ-setup-web-{}", std::process::id()));
    let at = web.clone();
    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![setup_state, setup_install, setup_remove, setup_open, crate::set_look, choose_folder])
        .setup(move |app| {
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("setup.html".into())).data_directory(at).title("MorfZ").inner_size(600.0, if removes { 330.0 } else { 400.0 })
                .resizable(false).decorations(false).transparent(true).background_color(Color(0, 0, 0, 0)).shadow(true).visible(false).center().build()?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("MorfZ setup could not start");
    app.run(move |_, e| if let RunEvent::Exit = e {
        // The browser part lets go of its files a moment after the window.
        for _ in 0..15 {
            if fs::remove_dir_all(&web).is_ok() || !web.exists() { break }
            std::thread::sleep(Duration::from_millis(200));
        }
    });
}

/// Windows shows web pages with a part of Edge; some older Windows 10 PCs do not have it. Offers Microsoft's own page.
pub fn no_webview() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONWARNING, MB_YESNO, MessageBoxW};
    let text = if greek() { "Το MorfZ χρειάζεται το Microsoft Edge WebView2, που λείπει από αυτόν τον υπολογιστή.\n\nΝα ανοίξει η σελίδα λήψης της Microsoft;" } else { "MorfZ needs Microsoft Edge WebView2, which this PC does not have.\n\nOpen Microsoft’s download page?" };
    if unsafe { MessageBoxW(std::ptr::null_mut(), wide(text).as_ptr(), wide("MorfZ").as_ptr(), MB_YESNO | MB_ICONWARNING) } == IDYES {
        let _ = Command::new("explorer.exe").arg("https://developer.microsoft.com/microsoft-edge/webview2/#download").spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn fill(d: &Path) { for f in FILES { let p = d.join(f); fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, "1").unwrap(); } }
    #[test]
    fn files_come_and_go_and_strange_ones_stay() {
        let t = tempfile::tempdir().unwrap();
        let (a, b) = (t.path().join("a"), t.path().join("Φάκελος b"));
        fs::create_dir(&a).unwrap();
        assert!(copy_files(&a, &b).is_err());
        assert!(!b.exists(), "nothing half done");
        fill(&a);
        copy_files(&a, &b).unwrap();
        fs::write(b.join("mine.txt"), "x").unwrap();
        assert!(suitable(&b).is_ok(), "an update");
        remove_files(&b);
        assert_eq!(fs::read_dir(&b).unwrap().count(), 1);
        assert_eq!(suitable(&b), Err("folder_used"));
        fs::remove_file(b.join("mine.txt")).unwrap();
        remove_files(&b);
        assert!(!b.exists());
        fs::write(a.join("portable"), "").unwrap();
        assert_eq!(suitable(&a), Err("folder_portable"));
        for p in ["E:\\", "relative", "\\\\server\\share\\x"] { assert_eq!(suitable(Path::new(p)), Err("bad_folder"), "{p}"); }
    }
    #[test]
    fn the_engines_are_renewed_as_a_whole() {
        let t = tempfile::tempdir().unwrap();
        let (zip, dir) = (t.path().join(PACK), t.path().join("M"));
        fs::write(&zip, "no zip").unwrap();
        assert!(unpack(&zip, &dir).is_err() && !dir.exists(), "nothing half done");
        for n in ["1", "2"] {
            use std::io::Write;
            let mut z = zip::ZipWriter::new(fs::File::create(&zip).unwrap());
            for f in ["ffmpeg.exe".to_string(), format!("yt-dlp/{n}.dll")] { z.start_file(f, zip::write::SimpleFileOptions::default()).unwrap(); z.write_all(n.as_bytes()).unwrap(); }
            z.finish().unwrap();
            swap(&unpack(&zip, &dir).unwrap(), &dir.join("engines")).unwrap();
            assert_eq!(fs::read_to_string(dir.join("engines/ffmpeg.exe")).unwrap(), n);
        }
        assert!(!dir.join("engines/yt-dlp/1.dll").exists() && fs::read_dir(&dir).unwrap().count() == 1);
        remove_files(&dir);
        assert!(!dir.exists());
    }
    #[test]
    fn a_renewed_tool_stays() {
        // Each tool says its version in a file: what was there, what is packed, what must stay.
        for (a, b, stays) in [("2", "1", "2"), ("1", "2", "2"), ("1", "1", "1"), ("?", "1", "1"), ("2", "?", "?"), ("", "1", "1")] {
            let t = tempfile::tempdir().unwrap();
            let (old, new) = (t.path().join("engines"), t.path().join("engines.new"));
            for (d, v) in [(&old, a), (&new, b)] {
                fs::create_dir_all(d.join("yt-dlp/_internal")).unwrap();
                if v.is_empty() { fs::remove_dir_all(d).unwrap(); continue }
                for f in ["yt-dlp/yt-dlp.exe".to_string(), format!("yt-dlp/_internal/{v}.dll").replace('?', "x"), "gallery-dl.exe".into()] { fs::write(d.join(f), v).unwrap(); }
                fs::write(d.join("ffmpeg.exe"), if d == &old { "old" } else { "new" }).unwrap();
            }
            let read = |d: &Path, f: &str| fs::read_to_string(d.join(f)).unwrap_or_default();
            keep_newer(&old, &new, |d, n| read(d, if n == "yt-dlp" { "yt-dlp/yt-dlp.exe" } else { "gallery-dl.exe" }).parse().ok().map(|v| vec![v]));
            assert_eq!([read(&new, "yt-dlp/yt-dlp.exe"), read(&new, "gallery-dl.exe"), read(&new, "ffmpeg.exe")], [stays, stays, "new"], "{a} and {b}");
            assert_eq!(fs::read_dir(new.join("yt-dlp/_internal")).unwrap().count(), 1, "the folder is of one version");
            assert_eq!(fs::read_dir(&new).unwrap().count(), 3, "nothing half stays");
            assert_eq!(read(&old, "gallery-dl.exe"), a, "the old ones are there until the swap");
        }
    }
    #[test]
    fn only_one_tool_was_renewed() {
        let t = tempfile::tempdir().unwrap();
        let (old, new) = (t.path().join("a"), t.path().join("b"));
        for (d, v) in [(&old, "old"), (&new, "new")] { fs::create_dir_all(d.join("yt-dlp")).unwrap(); for f in ["yt-dlp/yt-dlp.exe", "gallery-dl.exe"] { fs::write(d.join(f), v).unwrap(); } }
        keep_newer(&old, &new, |d, n| Some(vec![(d == old && n == "gallery-dl") as u64]));
        assert_eq!(["yt-dlp/yt-dlp.exe", "gallery-dl.exe"].map(|f| fs::read_to_string(new.join(f)).unwrap()), ["new", "old"]);
    }
    #[test]
    fn the_program_goes_after_it_ends() {
        use std::os::windows::fs::OpenOptionsExt;
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("A & B (1) %x% !y! ελ");
        fs::create_dir_all(d.join("engines")).unwrap();
        for f in [EXE, FILES[2]] { fs::write(d.join(f), "").unwrap(); }
        let hold = |f: &str| fs::OpenOptions::new().read(true).share_mode(1).open(d.join(f)).unwrap();
        let (running, server) = (hold(EXE), hold(FILES[2]));
        finish_later(&d).unwrap();
        std::thread::sleep(Duration::from_secs(3));
        assert!(d.join(EXE).exists());
        drop((running, server));
        let end = Instant::now() + Duration::from_secs(15);
        while d.exists() && Instant::now() < end { std::thread::sleep(Duration::from_millis(200)); }
        assert!(!d.exists());
    }
    #[test]
    fn the_list_in_windows_settings() {
        let r = Reg(format!("Software\\MorfZTest-{}", std::process::id()));
        let d = Path::new("E:\\Φάκελος & άλλα\\MorfZ");
        r.listed(d).unwrap();
        assert_eq!(r.get(UNINSTALL, "UninstallString").unwrap(), "\"E:\\Φάκελος & άλλα\\MorfZ\\MorfZ.exe\" --uninstall");
        assert!(r.installed().is_none(), "the program is not there");
        r.forget();
        assert_eq!(r.get(UNINSTALL, "DisplayName"), None);
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(&r.0).as_ptr()) };
    }
    #[test]
    fn a_shortcut_and_who_runs() {
        let t = tempfile::tempdir().unwrap();
        shortcut(&std::env::current_exe().unwrap(), &t.path().join("T.lnk")).unwrap();
        assert!(t.path().join("T.lnk").is_file());
        assert!(!runs(&std::env::current_exe().unwrap()), "we do not count ourselves");
        assert!(runs(Path::new("C:\\Windows\\explorer.exe")) && !runs(&t.path().join("explorer.exe")));
    }
}
