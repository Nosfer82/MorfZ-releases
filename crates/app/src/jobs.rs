//! The queue. Each file has its own engine; the old file is only read, and a new one gets its name when it is whole.
use crate::{engines::{self, Group}, formats::{self, Device, Wish}, halves::{self, MARK}, links, media, pictures};
use serde::Deserialize;
use serde_json::json;
use std::{collections::{HashMap, VecDeque}, fs, io::{BufRead, BufReader, Read}, path::{Path, PathBuf}, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering::Relaxed}}, time::Duration};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Deserialize)]
pub struct Job {
    pub id: u64,
    pub path: PathBuf,
    pub format: String,
    pub device: Device,
    pub wish: Wish,
    /// Where to; nothing is beside the old file, and for links the user's downloads.
    pub folder: Option<PathBuf>,
    #[serde(default)]
    pub link: Option<Link>,
}
/// Then `path` is empty and the file is fetched first.
#[derive(Debug, Clone, Deserialize)]
pub struct Link {
    pub url: String,
    pub title: String,
    pub image: bool,
    pub count: u32,
    /// With the user's own account, because they asked for it.
    pub account: bool,
}
#[derive(Default)]
pub struct Live {
    pub stop: AtomicBool,
    link: bool,
    /// The running engine, for holding and ending it.
    group: Mutex<Option<Group>>,
}
impl Live {
    pub fn take(&self, g: Option<Group>) {
        *self.group.lock().unwrap() = g;
    }
    pub fn kill(&self) {
        if let Some(g) = &*self.group.lock().unwrap() {
            g.kill();
        }
    }
    fn hold(&self, on: bool) {
        if let Some(g) = &*self.group.lock().unwrap() {
            g.hold(on);
        }
    }
}
#[derive(Default)]
pub struct Queue {
    waiting: Mutex<VecDeque<Job>>,
    live: Mutex<HashMap<u64, Arc<Live>>>,
    most: Mutex<usize>,
    held: AtomicBool,
}
impl Queue {
    pub fn add(&self, jobs: Vec<Job>, most: usize) {
        *self.most.lock().unwrap() = most.clamp(1, 8);
        self.waiting.lock().unwrap().extend(jobs);
    }
    /// Without a number: all of them.
    pub fn stop(&self, id: Option<u64>) -> Vec<u64> {
        let mut gone = vec![];
        self.waiting.lock().unwrap().retain(|j| { let keep = id.is_some_and(|i| i != j.id); if !keep { gone.push(j.id) } keep });
        for (_, l) in self.live.lock().unwrap().iter().filter(|x| id.is_none_or(|i| i == *x.0)) {
            l.stop.store(true, Relaxed);
            l.hold(false);
        }
        gone
    }
    pub fn hold(&self, on: bool) {
        self.held.store(on, Relaxed);
        for l in self.live.lock().unwrap().values() {
            l.hold(on);
        }
    }
    pub fn busy(&self) -> bool {
        !self.live.lock().unwrap().is_empty() || !self.waiting.lock().unwrap().is_empty()
    }
}
/// Starts as many as may run together.
pub fn pump(app: &AppHandle) {
    let q = app.state::<Queue>();
    let mut live = q.live.lock().unwrap();
    while !q.held.load(Relaxed) && live.len() < *q.most.lock().unwrap() {
        // Two links at a time: sites shut out those who ask for more.
        let many = live.values().filter(|l| l.link).count() >= 2;
        let mut waiting = q.waiting.lock().unwrap();
        let Some(job) = waiting.iter().position(|j| j.link.is_none() || !many).and_then(|i| waiting.remove(i)) else { break };
        drop(waiting);
        let l = Arc::new(Live { link: job.link.is_some(), ..Default::default() });
        live.insert(job.id, l.clone());
        let app = app.clone();
        std::thread::spawn(move || {
            let id = job.id;
            // The PC does not fall asleep in the middle of a film.
            unsafe { windows_sys::Win32::System::Power::SetThreadExecutionState(0x8000_0001) };
            let home = app.state::<crate::Home>().0.clone();
            let r = run(&home, &job, &l, |share, speed, coming| drop(app.emit("job", json!({"id": id, "share": share, "speed": speed, "coming": coming}))), |d| drop(app.emit("job", json!({"id": id, "instead": d}))));
            app.state::<Queue>().live.lock().unwrap().remove(&id);
            let _ = app.emit("job", match r { Ok((p, n)) => json!({"id": id, "done": p, "bytes": n}), Err(e) => json!({"id": id, "error": e}) });
            pump(&app);
            if !app.state::<Queue>().busy() {
                let _ = app.emit("idle", ());
            }
        });
    }
}
/// A name nobody has yet: "film.mp4", then "film (2).mp4".
fn free(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    (1..).map(|n| dir.join(if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} ({n}).{ext}") })).find(|p| !p.exists()).unwrap()
}
/// Gives the finished file its name without ever taking the place of another.
fn settle(part: &Path, dir: &Path, stem: &str, ext: &str) -> Result<PathBuf, String> {
    for _ in 0..50 {
        let to = free(dir, stem, ext);
        // `rename` would replace a file that came in between; a second name for the same file does not.
        match fs::hard_link(part, &to) {
            Ok(()) => { let _ = fs::remove_file(part); return Ok(to) }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            // FAT and some network drives know no second names.
            Err(_) => return fs::rename(part, &to).map(|_| to).map_err(|_| "write".into()),
        }
    }
    Err("write".into())
}
/// A short word for the window, and the engine's own last words for those who want them.
fn why(said: &str) -> String {
    let l = said.to_lowercase();
    let k = if l.contains("no space left") { "space" } else if l.contains("permission denied") || l.contains("read-only") { "write" } else if l.contains("invalid data") || l.contains("moov atom") || l.contains("corrupt") || l.contains("improper image header") { "damaged" } else { "failed" };
    let last: Vec<_> = said.lines().filter(|l| !l.trim().is_empty()).collect();
    format!("{k}|{}", last[last.len().saturating_sub(3)..].join("\n").chars().take(600).collect::<String>())
}
/// A name that Windows takes, out of what a site calls the film.
fn clean(name: &str) -> String {
    let n: String = name.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).collect();
    let n: String = n.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(110).collect();
    let n = n.trim_matches([' ', '.']);
    let base = n.split('.').next().unwrap_or("").to_uppercase();
    let taken = ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str()) || base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")) && base.ends_with(|c: char| c.is_ascii_digit());
    if n.is_empty() { "download".into() } else if taken { format!("_{n}") } else { n.into() }
}
/// Where links go when the user has chosen no folder.
pub fn downloads() -> Option<PathBuf> {
    use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath}};
    unsafe {
        let mut p = std::ptr::null_mut();
        if SHGetKnownFolderPath(&FOLDERID_Downloads, 0, std::ptr::null_mut(), &mut p) != 0 {
            return None;
        }
        let n = (0..).take_while(|i| *p.add(*i) != 0).count();
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
        CoTaskMemFree(p.cast());
        Some(s.into())
    }
}
/// Gone with all that is in it when the work ends, however it ends.
struct Nest(PathBuf, #[allow(dead_code)] Option<halves::Note>);
impl Drop for Nest {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
/// The new files and their size together. `tell` hears the share, the speed, and whether it is still being fetched.
pub fn run(home: &Path, j: &Job, live: &Live, tell: impl Fn(f64, f64, bool), instead: impl Fn(&str)) -> Result<(PathBuf, u64), String> {
    let dir = j.folder.clone().or_else(|| if j.link.is_some() { downloads() } else { j.path.parent().map(Path::to_path_buf) }).ok_or("write|")?;
    fs::create_dir_all(&dir).map_err(|_| "write|")?;
    let Some(l) = &j.link else {
        return convert(home, j, &j.path, &j.path.file_stem().unwrap_or_default().to_string_lossy(), &dir, j.wish, live, &|a, b| tell(a, b, false), &instead);
    };
    let at = dir.join(format!("{}-{}.morfz", *MARK, j.id));
    let note = halves::note(home, &at);
    let nest = Nest(at, note);
    fs::create_dir_all(&nest.0).map_err(|_| "write|")?;
    let get = || links::fetch(home, &l.url, l.account, l.image, &j.format, j.wish.height, l.count, &nest.0, live, &|a, b| tell(a, b, true));
    // Sites refuse now and then for no reason; the second try, a little later, usually goes well.
    let files = match get() {
        Err(e) if e.starts_with("link|") => {
            for _ in 0..40 {
                if live.stop.load(Relaxed) {
                    return Err("stopped|".into());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            get()
        }
        r => r,
    }?;
    // Photo pages often call the picture by its file name.
    let title = if l.image { l.title.rsplit_once('.').filter(|x| ["jpg", "jpeg", "png", "webp", "gif"].contains(&x.1.to_lowercase().as_str())).map_or(l.title.as_str(), |x| x.0) } else { &l.title };
    let (stem, n) = (clean(title), files.len());
    let (mut first, mut bytes, mut bad) = (None, 0, None);
    for (i, f) in files.iter().enumerate() {
        let stem = if n > 1 { format!("{stem} {:02}", i + 1) } else { stem.clone() };
        match convert(home, j, f, &stem, &dir, Wish { same: true, ..j.wish }, live, &|a, b| tell((i as f64 + a) / n as f64, b, false), &instead) {
            Ok((p, b)) => { first = first.or(Some(p)); bytes += b; }
            Err(e) if e.starts_with("stopped") => return Err(e),
            // Between photos there may be a short film; it is kept as it came.
            Err(_) if l.image => match settle_copy(f, &dir, &stem) { Ok((p, b)) => { first = first.or(Some(p)); bytes += b; } Err(e) => bad = Some(e) },
            Err(e) => bad = Some(e),
        }
    }
    first.map(|p| (p, bytes)).ok_or_else(|| bad.unwrap_or("failed|".into()))
}
fn settle_copy(f: &Path, dir: &Path, stem: &str) -> Result<(PathBuf, u64), String> {
    let (n, ext) = (f.metadata().map_or(0, |m| m.len()), f.extension().unwrap_or_default().to_string_lossy().into_owned());
    settle(f, dir, stem, &ext).map(|p| (p, n))
}
#[allow(clippy::too_many_arguments)]
fn convert(home: &Path, j: &Job, from: &Path, stem: &str, dir: &Path, wish: Wish, live: &Live, tell: &impl Fn(f64, f64), instead: &impl Fn(&str)) -> Result<(PathBuf, u64), String> {
    let m = media::read(from).map_err(|e| format!("{e}|"))?;
    let (ext, mux) = formats::container(&j.format, &m).ok_or("failed|")?;
    let part = dir.join(format!("{}-{}-{}.morfz", *MARK, j.id, stem.chars().take(40).collect::<String>()));
    let _note = halves::note(home, &part);
    let drop_part = |e: String| { let _ = fs::remove_file(&part); e };
    if formats::row(&j.format).is_some_and(|r| r.1 == "image") {
        if m.kind != "image" {
            return Err("nothing|".into());
        }
        if wish.same && m.video == mux && (wish.side == 0 || m.wide.max(m.high) <= wish.side) {
            return settle_copy(from, dir, stem);
        }
        pictures::make(pictures::recipe(&j.format, mux, &m, wish, from, &part), &live.stop).map_err(|e| drop_part(if live.stop.load(Relaxed) { "stopped|".into() } else { why(&e) }))?;
        let bytes = part.metadata().map_or(0, |m| m.len());
        // PDF can be written here but not read.
        let whole = if mux == "pdf" { fs::read(&part).is_ok_and(|b| b.starts_with(b"%PDF")) } else { settle_look(&part, mux) };
        if bytes == 0 || !whole {
            return Err(drop_part("failed|".into()));
        }
        return settle(&part, dir, stem, ext).map(|p| (p, bytes)).map_err(drop_part);
    }
    if m.kind == "image" {
        return Err("nothing|".into());
    }
    let mut device = j.device;
    loop {
        let args = formats::recipe(&j.format, &m, device, wish).ok_or("nothing|")?;
        match once(from, &args, mux, &part, &m, live, tell) {
            Ok(()) => break,
            // A card can refuse a film that the processor can still make.
            Err(e) if device != Device::Cpu && !["stopped", "space", "write"].iter().any(|k| e.starts_with(k)) => {
                device = Device::Cpu;
                instead("cpu");
            }
            Err(e) => return Err(drop_part(e)),
        }
    }
    let bytes = part.metadata().map_or(0, |m| m.len());
    settle(&part, dir, stem, ext).map(|p| (p, bytes)).map_err(drop_part)
}
/// The half file has no ending that tells its kind, so it is said.
fn settle_look(part: &Path, mux: &str) -> bool {
    let mut n = std::ffi::OsString::from(format!("{mux}:"));
    n.push(part);
    engines::ask("magick", &["identify".as_ref(), "-ping".as_ref(), n.as_os_str()], Duration::from_secs(60)).is_some()
}
fn once(from: &Path, args: &[String], mux: &str, part: &Path, m: &media::Media, live: &Live, tell: &impl Fn(f64, f64)) -> Result<(), String> {
    let mut c = engines::command("ffmpeg");
    c.args(["-v", "error", "-nostats", "-stats_period", "0.25", "-progress", "pipe:1", "-y", "-i"]).arg(from).args(args).args(["-f", mux]).arg(part);
    let (mut child, group) = engines::start(&mut c).map_err(|_| "engine|")?;
    live.take(Some(group));
    let (out, mut err) = (child.stdout.take().ok_or("engine|")?, child.stderr.take().ok_or("engine|")?);
    // The end is kept: a damaged file can complain thousands of times.
    let words = std::thread::spawn(move || {
        let (mut all, mut b) = (vec![], [0u8; 4096]);
        while let Ok(n @ 1..) = err.read(&mut b) {
            all.extend_from_slice(&b[..n]);
            if all.len() > 64 << 10 {
                all.drain(..all.len() - (16 << 10));
            }
        }
        String::from_utf8_lossy(&all).into_owned()
    });
    let (send, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || BufReader::new(out).lines().map_while(Result::ok).take_while(|l| send.send(l.clone()).is_ok()).count());
    let (mut at, mut speed) = (0.0, 0.0);
    loop {
        if live.stop.load(Relaxed) {
            live.kill();
        }
        match lines.recv_timeout(Duration::from_millis(100)) {
            Ok(l) => match l.split_once('=') {
                Some(("out_time_us", v)) => at = v.trim().parse::<f64>().map_or(at, |t| t / 1e6),
                Some(("speed", v)) => speed = v.trim().trim_end_matches('x').parse().unwrap_or(speed),
                Some(("progress", _)) => tell(if m.duration > 0.0 { (at / m.duration).clamp(0.0, 1.0) } else { 0.0 }, speed),
                _ => {}
            },
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
    }
    let ok = child.wait().is_ok_and(|s| s.success());
    live.take(None);
    let said = words.join().unwrap_or_default();
    if live.stop.load(Relaxed) {
        return Err("stopped|".into());
    }
    if !ok {
        return Err(why(&said));
    }
    // It said yes; whether the new file is whole is looked at all the same.
    let new = media::read(part).map_err(|_| why(&said))?;
    if m.duration > 2.0 && new.duration > 0.0 && new.duration < m.duration * 0.97 - 1.0 {
        return Err(format!("short|{}|{}", new.duration.round(), m.duration.round()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const M: &str = "E:/study/samples/modern/";
    fn go(p: &str, f: &str, to: &Path, d: Device) -> Result<(PathBuf, u64), String> {
        if std::env::var_os("MORFZ_ENGINES").is_none() {
            unsafe { std::env::set_var("MORFZ_ENGINES", concat!(env!("CARGO_MANIFEST_DIR"), "/../../engines")) };
        }
        run(&to.join("home"), &Job { id: 1, path: p.into(), format: f.into(), device: d, wish: Wish { quality: 0, height: 360, slow: false, side: 100, same: false }, folder: Some(to.into()), link: None }, &Live::default(), |_, _, _| (), |_| ())
    }
    #[test]
    fn every_format_can_be_made_and_read_again() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        let films: Vec<_> = formats::ALL.iter().filter(|r| r.1 != "image").collect();
        let bad: Vec<String> = std::thread::scope(|s| {
            let all: Vec<_> = films.chunks(8).map(|some| s.spawn(move || some.iter().filter_map(|r| {
                let to = dir.join(r.0);
                match go(&format!("{M}with_sub.mkv"), r.0, &to, Device::Cpu) {
                    Err(e) => Some(format!("{}: {e}", r.0)),
                    Ok((p, _)) => {
                        let m = media::read(&p).unwrap();
                        let texts = ["matroska", "mp4", "mov", "webm"].contains(&r.3) || r.0 == "copy";
                        (m.kind != r.1 || r.1 == "video" && r.0 != "gif" && m.audio.is_empty() || texts && m.texts.is_empty()).then(|| format!("{}: {m:?}", r.0))
                    }
                }
            }).collect::<Vec<_>>())).collect();
            all.into_iter().flat_map(|t| t.join().unwrap()).collect()
        });
        assert!(bad.is_empty(), "{}", bad.join("\n"));
        assert!(!fs::read_dir(d.path()).unwrap().flatten().any(|x| fs::read_dir(x.path()).unwrap().flatten().any(|f| f.path().extension().is_some_and(|e| e == "morfz"))), "no half files stay");
    }
    #[test]
    fn hdr_odd_files_and_sound() {
        let d = tempfile::tempdir().unwrap();
        let (_, hdr) = (go(&format!("{M}hdr10.mkv"), "mp4_hevc", d.path(), Device::Cpu).unwrap(), media::read(&d.path().join("hdr10.mp4")).unwrap());
        assert!(hdr.hdr && hdr.deep, "{hdr:?}");
        let (p, _) = go(&format!("{M}hdr10.mkv"), "mp4_h264", d.path(), Device::Cpu).unwrap();
        assert!(p.ends_with("hdr10 (2).mp4") && !media::read(&p).unwrap().hdr, "never over another file, and light for an ordinary screen");
        for f in ["xvid_mp3.avi", "wmv2.wmv", "h264.ts", "h264.flv", "vp9_opus.webm"] {
            go(&format!("{M}{f}"), "mp4_h264", &d.path().join(f), Device::Cpu).unwrap();
            go(&format!("{M}{f}"), "copy", &d.path().join(f), Device::Cpu).unwrap();
        }
        assert!(go("E:/study/samples/broken/random-bytes.mp4", "mp4_h264", d.path(), Device::Cpu).is_err());
        assert!(go(&format!("{M}h264_ac3.mkv"), "mp4_h264", Path::new("Q:/none"), Device::Cpu).unwrap_err().starts_with("write"));
    }
    #[test]
    fn a_card_that_cannot_gives_way() {
        let d = tempfile::tempdir().unwrap();
        // No PC has all three cards for AV1; one of these must fall back, and all must end well.
        for c in [Device::Nvidia, Device::Intel, Device::Amd] {
            assert_eq!(media::read(&go(&format!("{M}h264_ac3.mkv"), "mp4_av1", d.path(), c).unwrap().0).unwrap().video, "av1");
        }
    }
    #[test]
    fn pictures_in_every_format() {
        let d = tempfile::tempdir().unwrap();
        // Names that ImageMagick could take for orders.
        let from = d.path().join("φωτό [1] 100% & @μία.png");
        unsafe { std::env::set_var("MORFZ_ENGINES", concat!(env!("CARGO_MANIFEST_DIR"), "/../../engines")) };
        engines::ask("magick", &["-size".as_ref(), "300x200".as_ref(), "gradient:red-transparent".as_ref(), from.as_os_str()], Duration::from_secs(20)).unwrap();
        for r in formats::ALL.iter().filter(|r| r.1 == "image") {
            let (p, n) = go(&from.to_string_lossy(), r.0, &d.path().join(r.0), Device::Cpu).unwrap_or_else(|e| panic!("{}: {e}", r.0));
            assert!(n > 0 && p.file_stem() == from.file_stem());
            if r.0 != "pdf" {
                let m = media::read(&p).unwrap();
                assert_eq!((m.kind.as_str(), m.wide), ("image", if r.0 == "ico" { 256 } else { 100 }), "{}", r.0);
            }
        }
        for f in ["heif__alpha.heic", "heif-conformance__C002.heic", "psd__duotone-color.psd"] {
            go(&format!("E:/study/samples/fate/{f}"), "jpg", d.path(), Device::Cpu).unwrap_or_else(|e| panic!("{f}: {e}"));
        }
        // A camera's RAW, made by hand in tools/samples: the whole picture has to come, not a preview.
        let raw = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/samples/tiny.dng");
        let m = media::read(Path::new(raw)).unwrap();
        assert!(m.kind == "image" && m.wide >= 300 && m.high >= 220, "{m:?}");
        assert_eq!(media::read(&go(raw, "png", d.path(), Device::Cpu).unwrap().0).unwrap().wide, 100);
        assert!(go(&format!("{M}h264_ac3.mkv"), "jpg", d.path(), Device::Cpu).is_err() && go(&from.to_string_lossy(), "mp3", d.path(), Device::Cpu).is_err());
        fs::write(d.path().join("bad.jpg"), "not a picture").unwrap();
        assert!(go(&d.path().join("bad.jpg").to_string_lossy(), "png", d.path(), Device::Cpu).is_err());
    }
    #[test]
    fn what_fits_is_taken_as_it_is() {
        let m = media::read(Path::new(&format!("{M}h264_aac.mp4"))).unwrap();
        let w = |same, height| Wish { quality: 1, height, slow: false, side: 0, same };
        let has = |id: &str, w, x: &str| formats::recipe(id, &m, Device::Cpu, w).unwrap().join(" ").contains(x);
        assert!(has("mp4_h264", w(true, 0), "-c:v copy") && has("mp4_h264", w(true, 0), "-c:a copy") && has("m4a", w(true, 0), "-c:a copy"));
        assert!(has("mp4_h264", w(true, 100), "libx264") && has("mp4_h264", w(false, 0), "libx264") && has("mp4_hevc", w(true, 0), "libx265"));
    }
    #[test]
    fn names_from_sites() {
        assert_eq!([clean("a/b: \"c\"?  d."), clean("..."), clean("con"), clean("COM1.x"), clean("Γάτα 😺")], ["a b c d", "download", "_con", "_COM1.x", "Γάτα 😺"]);
        assert!(downloads().is_some());
    }
    #[test]
    fn stopping_leaves_nothing() {
        let d = tempfile::tempdir().unwrap();
        let l = Live::default();
        l.stop.store(true, Relaxed);
        let j = Job { id: 1, path: format!("{M}h264_ac3.mkv").into(), format: "mkv_vvc".into(), device: Device::Cpu, wish: Wish { quality: 2, height: 0, slow: false, side: 0, same: false }, folder: Some(d.path().into()), link: None };
        let home = tempfile::tempdir().unwrap();
        assert!(run(home.path(), &j, &l, |_, _, _| (), |_| ()).unwrap_err().starts_with("stopped"));
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0);
        assert_eq!(fs::read_dir(home.path().join("halves")).unwrap().count(), 0, "written down, and taken back");
    }
    #[test]
    fn troubles_in_words() {
        assert!(why("x: No space left on device").starts_with("space|") && why("moov atom not found").starts_with("damaged|") && why("").starts_with("failed|"));
    }
}
