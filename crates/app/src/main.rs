#![cfg_attr(not(test), windows_subsystem = "windows")]
//! MorfZ changes films, sound and pictures into other formats.
mod accounts;
mod agent;
mod check;
mod engines;
mod formats;
mod halves;
mod install;
mod jobs;
mod links;
mod mcp;
mod media;
mod newer;
mod pictures;
mod settings;
mod update;

use serde_json::{Value, json};
use std::{path::PathBuf, sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed}}};
use tauri::{AppHandle, Emitter, Manager, State, Theme, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, window::{Color, Effect, EffectsBuilder}};
use windows_sys::Win32::{Globalization::GetUserDefaultUILanguage, System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories}};

pub struct Home(PathBuf);
/// Ends looking at links when the window goes.
static GONE: AtomicBool = AtomicBool::new(false);
#[derive(Default)]
struct Checking {
    on: AtomicBool,
    stop: AtomicBool,
}

fn greek() -> bool {
    unsafe { GetUserDefaultUILanguage() & 0x3FF == 0x08 }
}
#[tauri::command]
fn start(home: State<Home>) -> Value {
    json!({
        "settings": settings::load(&home.0, "settings.json"), "check": settings::load(&home.0, "check.json"),
        "greek": greek(), "version": env!("CARGO_PKG_VERSION"), "exe": std::env::current_exe().unwrap_or_default(),
        "engine": engines::dir().join("ffmpeg.exe").is_file(),
        "files": std::env::args().skip(1).filter(|a| !a.starts_with("--")).collect::<Vec<_>>(),
        "accounts": accounts::signed(&home.0), "downloads": jobs::downloads(),
        "formats": formats::ALL.iter().map(|r| json!({"id": r.0, "codec": r.4})).collect::<Vec<_>>(),
    })
}
#[tauri::command]
fn save(home: State<Home>, value: Value) -> Result<(), String> {
    settings::save(&home.0, "settings.json", &value)
}
#[tauri::command]
fn set_look(window: WebviewWindow, theme: String, glass: String) -> Result<(), String> {
    let t = match theme.as_str() { "light" => Some(Theme::Light), "dark" => Some(Theme::Dark), _ => None };
    let fx = (glass != "solid").then(|| EffectsBuilder::new().effect(Effect::Acrylic).build());
    window.set_theme(t).and_then(|_| window.set_effects(fx)).map_err(|e| e.to_string())
}
#[tauri::command]
async fn choose(window: WebviewWindow, folder: bool) -> Vec<String> {
    let d = rfd::AsyncFileDialog::new().set_parent(&window);
    let l = if folder { d.pick_folder().await.into_iter().collect() } else { d.pick_files().await.unwrap_or_default() };
    l.iter().map(|f| f.path().to_string_lossy().into_owned()).collect()
}
const SUBS: [&str; 4] = ["srt", "ass", "ssa", "vtt"];
#[tauri::command]
async fn choose_subs(window: WebviewWindow, folder: Option<PathBuf>, many: bool) -> Vec<String> {
    let mut d = rfd::AsyncFileDialog::new().set_parent(&window).add_filter("Subtitles", &SUBS);
    if let Some(f) = folder.filter(|f| f.is_dir()) {
        d = d.set_directory(f);
    }
    let l = if many { d.pick_files().await.unwrap_or_default() } else { d.pick_file().await.into_iter().collect() };
    l.iter().map(|f| f.path().to_string_lossy().into_owned()).collect()
}
/// The subtitle files that lie in the folders of these films, not deeper.
#[tauri::command]
async fn subs_beside(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    tauri::async_runtime::spawn_blocking(move || beside(&paths)).await.unwrap_or_default()
}
fn beside(films: &[PathBuf]) -> Vec<PathBuf> {
    let dirs: std::collections::BTreeSet<_> = films.iter().filter_map(|p| p.parent()).collect();
    let mut l: Vec<_> = dirs.into_iter().take(200).filter_map(|d| std::fs::read_dir(d).ok()).flat_map(|r| r.flatten().map(|e| e.path())).filter(|p| p.extension().is_some_and(|e| SUBS.iter().any(|k| e.eq_ignore_ascii_case(k))) && p.is_file()).take(5000).collect();
    l.sort();
    l
}
#[tauri::command]
async fn detect_crop(path: PathBuf) -> Result<(u32, u32, u32, u32), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let m = media::read(&path).map_err(|_| "unknown".to_string())?;
        if m.kind != "video" {
            return Err("nothing".into());
        }
        formats::detect_crop(&path, m.duration, m.wide, m.high, &AtomicBool::new(false), |_| ()).ok_or_else(|| "failed".into())
    })
    .await
    .map_err(|_| "failed".to_string())?
}
/// All files in these places, folders with what is in them. A link to another folder is not followed: it may lead in a circle.
fn files(l: &[PathBuf], most: usize) -> Vec<PathBuf> {
    let (mut out, mut open) = (vec![], l.iter().rev().cloned().collect::<Vec<_>>());
    while let Some(p) = open.pop() {
        if out.len() >= most {
            break;
        }
        if l.contains(&p) && p.is_dir() || p.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            let mut inner: Vec<_> = std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()).collect();
            inner.sort_by_key(|p| std::cmp::Reverse(p.to_string_lossy().to_lowercase()));
            open.extend(inner);
        } else if p.is_file() {
            out.push(p);
        }
    }
    out
}
/// At most so many, and whether there were more.
fn taken(l: &[PathBuf], most: usize) -> (Vec<PathBuf>, bool) {
    let mut l = files(l, most + 1);
    let more = l.len() > most;
    l.truncate(most);
    (l, more)
}
/// Looks into the files, a few at a time; the window hears "seen" for each one. Gives how many are taken, and whether there were more.
#[tauri::command]
async fn add(handle: AppHandle, paths: Vec<PathBuf>, first: usize) -> (usize, bool) {
    let single = paths.iter().all(|p| p.is_file());
    let (l, more) = tauri::async_runtime::spawn_blocking(move || taken(&paths, 5000)).await.unwrap_or_default();
    let (n, l, next) = (l.len(), Arc::new(l), Arc::new(AtomicUsize::new(0)));
    for _ in 0..6.min(n) {
        let (l, next, h) = (l.clone(), next.clone(), handle.clone());
        std::thread::spawn(move || {
            while let Some((i, p)) = Some(next.fetch_add(1, Relaxed)).and_then(|i| Some((i, l.get(i)?))) {
                let m = media::read(p);
                // In a folder lie many other things; only what was chosen by itself is worth a word.
                let _ = h.emit("seen", json!({"id": first + i, "path": p, "media": m.as_ref().ok(), "single": single}));
            }
        });
    }
    (n, more)
}
/// What is behind a link; the window hears "found".
#[tauri::command]
fn look(handle: AppHandle, id: u64, url: String, account: bool) {
    std::thread::spawn(move || {
        let r = links::look(&handle.state::<Home>().0, &url, account, &GONE);
        let _ = handle.emit("found", match r { Ok((l, more)) => json!({"id": id, "list": l, "more": more}), Err(e) => json!({"id": id, "error": e}) });
    });
}
/// Opens the site's own sign-in page in a window of its own, which forgets everything when it closes. The window hears "account".
#[tauri::command]
async fn sign_in(handle: AppHandle, site: String) -> Result<(), String> {
    let s = accounts::site(&site).ok_or("site")?;
    if let Some(w) = handle.get_webview_window("signin") {
        let _ = w.set_focus();
        return Ok(());
    }
    let w = WebviewWindowBuilder::new(&handle, "signin", WebviewUrl::External(s.start.parse().map_err(|_| "site")?)).title(s.id).inner_size(520.0, 760.0).center().incognito(true)
        .on_navigation(|u| ["https", "about", "blob", "data"].contains(&u.scheme()))
        // The address is always to be seen: a password is only typed where it belongs.
        .on_page_load(|w, p| drop(w.set_title(&format!("https://{}", p.url().host_str().unwrap_or("")))))
        .build().map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let (home, mut bad) = (handle.state::<Home>().0.clone(), None);
        loop {
            std::thread::sleep(std::time::Duration::from_millis(1200));
            if handle.get_webview_window("signin").is_none() {
                break;
            }
            // Not on the window's own thread, which has to answer this.
            let Ok(l) = w.cookies() else { continue };
            match accounts::keep(&home, s, &accounts::text(s, &l)) {
                Err(e) if e == "notsigned" => {}
                r => {
                    bad = r.err();
                    let _ = w.destroy();
                    break;
                }
            }
        }
        let _ = handle.emit("account", json!({"site": s.id, "signed": accounts::signed(&home), "error": bad}));
    });
    Ok(())
}
#[tauri::command]
fn sign_out(home: State<Home>, site: String) -> Result<Vec<&'static str>, String> {
    accounts::forget(&home.0, &site).map(|_| accounts::signed(&home.0))
}
/// Cookies that the user has saved from a browser, for a site that does not let one sign in here.
#[tauri::command]
async fn cookie_file(window: WebviewWindow, home: State<'_, Home>, site: String) -> Result<Vec<&'static str>, String> {
    let s = accounts::site(&site).ok_or("site")?;
    let Some(f) = rfd::AsyncFileDialog::new().set_parent(&window).add_filter("cookies.txt", &["txt"]).pick_file().await else { return Ok(accounts::signed(&home.0)) };
    let t = std::fs::read(f.path()).ok().filter(|b| b.len() < 8 << 20).ok_or("notsigned")?;
    accounts::keep(&home.0, s, &String::from_utf8_lossy(&t))?;
    Ok(accounts::signed(&home.0))
}
#[tauri::command]
async fn renew(q: State<'_, jobs::Queue>) -> Result<String, String> {
    if q.busy() {
        return Err("busy|".into());
    }
    tauri::async_runtime::spawn_blocking(links::renew).await.map_err(|_| "failed|".to_string())?
}
#[tauri::command]
fn go(handle: AppHandle, jobs: Vec<jobs::Job>, most: usize) {
    handle.state::<jobs::Queue>().add(jobs, most);
    jobs::pump(&handle);
}
#[tauri::command]
fn stop(handle: AppHandle, id: Option<u64>) -> Vec<u64> {
    let gone = handle.state::<jobs::Queue>().stop(id);
    if id.is_none() {
        handle.state::<jobs::Queue>().hold(false);
    }
    gone
}
#[tauri::command]
fn hold(handle: AppHandle, on: bool) {
    handle.state::<jobs::Queue>().hold(on);
    jobs::pump(&handle);
}
/// The window hears "check" with how far it is, and at the end with what was found.
#[tauri::command]
fn check_pc(handle: AppHandle) {
    let c = handle.state::<Checking>();
    if c.on.swap(true, Relaxed) {
        return;
    }
    c.stop.store(false, Relaxed);
    std::thread::spawn(move || {
        let (c, home) = (handle.state::<Checking>(), handle.state::<Home>().0.clone());
        let r = check::run(&std::env::temp_dir().join(format!("MorfZ-{}", std::process::id())), &c.stop, |share, codec, device| drop(handle.emit("check", json!({"share": share, "codec": codec, "device": device}))));
        c.on.store(false, Relaxed);
        let _ = handle.emit("check", match r {
            Ok(x) => { let _ = settings::save(&home, "check.json", &json!(x)); json!({"done": x}) }
            Err(e) => json!({"error": e}),
        });
    });
}
#[tauri::command]
fn stop_check(c: State<Checking>) {
    c.stop.store(true, Relaxed)
}
/// Who would make each codec, for each way of choosing.
#[tauri::command]
fn advice(check: check::Check) -> Value {
    let one = |rank: &str| json!(formats::HARD.map(|k| (k, check::best(&check, k, rank))).into_iter().collect::<std::collections::BTreeMap<_, _>>());
    json!({"fast": one("fast"), "balanced": one("balanced"), "small": one("small"), "together": check::together(&check)})
}
#[tauri::command]
fn show_item(path: PathBuf) {
    let s = path.to_string_lossy();
    if path.exists() && !s.contains('"') && !s.chars().any(char::is_control) {
        use std::os::windows::process::CommandExt;
        let explorer = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("explorer.exe");
        let _ = std::process::Command::new(explorer).raw_arg(format!("/select,\"{s}\"")).spawn();
    }
}
#[tauri::command]
fn exit(app: AppHandle) {
    GONE.store(true, Relaxed);
    app.state::<jobs::Queue>().stop(None);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while app.state::<jobs::Queue>().busy() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("MorfZ-{}", std::process::id())));
    app.exit(0)
}

fn main() {
    // Files that lie beside a film are never taken for parts of the program.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
    // For AI agents; see agent.rs.
    if std::env::args_os().nth(1).is_some_and(|x| x == "--mcp") {
        return mcp::run(agent::Converter::new(settings::home()));
    }
    if tauri::webview_version().is_err() {
        return install::no_webview();
    }
    if let Some(a) = std::env::args().skip(1).find(|a| a == "--setup" || a == "--uninstall") {
        return install::run(a == "--uninstall");
    }
    let home = settings::home();
    let mut context = tauri::generate_context!();
    if std::env::var_os("MORFZ_DATA").is_some() {
        context.config_mut().identifier = "app.morfz.test".into();
    }
    let own = std::env::var_os("MORFZ_DATA").is_some() || home.ends_with("data");
    let web = home.join("web");
    let old = home.clone();
    std::thread::spawn(move || halves::tidy(&old));
    tauri::Builder::default()
        .manage(Home(home))
        .manage(jobs::Queue::default())
        .manage(Checking::default())
        .invoke_handler(tauri::generate_handler![start, save, set_look, choose, choose_subs, subs_beside, detect_crop, add, look, sign_in, sign_out, cookie_file, renew, go, stop, hold, check_pc, stop_check, advice, show_item, exit, newer::update_look, newer::update_go, newer::update_stop, newer::update_page])
        .setup(move |app| {
            let mut w = WebviewWindowBuilder::new(app, "main", WebviewUrl::default());
            if own {
                w = w.data_directory(web);
            }
            // The window under the page is painted with nothing, so that the glass shows; hidden until the page is drawn.
            w.title("MorfZ").inner_size(1280.0, 800.0).min_inner_size(760.0, 520.0).decorations(false).transparent(true).background_color(Color(0, 0, 0, 0)).shadow(true).visible(false).center().enable_clipboard_access().build()?;
            Ok(())
        })
        .on_window_event(|w, e| {
            if w.label() != "main" {
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let _ = w.emit("closing", w.state::<jobs::Queue>().busy());
            }
        })
        .run(context)
        .expect("MorfZ could not start");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn subtitles_beside_films() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("β/x.srt")).unwrap();
        for n in ["α.mkv", "α.SRT", "β/1.mkv", "β/1.el.ass", "β/n.txt"] {
            std::fs::write(d.path().join(n), "").unwrap();
        }
        let of = |l: &[&str]| beside(&l.iter().map(|n| d.path().join(n)).collect::<Vec<_>>()).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!((of(&["α.mkv"]), of(&["α.mkv", "β/1.mkv", "β/2.mkv"]), of(&["γ/1.mkv"])), (vec!["α.SRT".into()], vec!["α.SRT".to_string(), "1.el.ass".into()], vec![]));
    }
    #[test]
    fn folders_give_their_files() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("β/γ")).unwrap();
        for n in ["β/2.mp3", "β/γ/1.mkv", "a.png"] {
            std::fs::write(d.path().join(n), "").unwrap();
        }
        let l = files(&[d.path().join("a.png"), d.path().join("β")], 10);
        assert_eq!(l.iter().map(|p| p.file_name().unwrap().to_str().unwrap()).collect::<Vec<_>>(), ["a.png", "2.mp3", "1.mkv"]);
        assert_eq!(files(&[d.path().to_path_buf()], 2).len(), 2);
        std::fs::create_dir(d.path().join("ω")).unwrap();
        for (most, n, more) in [(2, 2, true), (3, 3, false), (4, 3, false)] {
            let (l, m) = taken(&[d.path().to_path_buf()], most);
            assert_eq!((l.len(), m), (n, more), "at most {most}");
        }
    }
}
