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
    /// Paused. An engine that begins meanwhile waits too.
    held: AtomicBool,
    /// The running engine, for holding and ending it.
    group: Mutex<Option<Arc<Group>>>,
}
impl Live {
    pub fn take(&self, g: Option<Arc<Group>>) {
        let mut now = self.group.lock().unwrap();
        if let Some(g) = g.as_ref().filter(|_| self.held()) {
            g.hold(true);
        }
        *now = g;
    }
    pub fn held(&self) -> bool {
        self.held.load(Relaxed)
    }
    pub fn kill(&self) {
        if let Some(g) = &*self.group.lock().unwrap() {
            g.kill();
        }
    }
    fn hold(&self, on: bool) {
        let now = self.group.lock().unwrap();
        // Windows counts how often a program was stopped, so never twice.
        if self.held.swap(on, Relaxed) != on && let Some(g) = &*now {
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
    (1..).map(|n| dir.join(fit(stem, &if n == 1 { format!(".{ext}") } else { format!(" ({n}).{ext}") }))).find(|p| !p.exists()).unwrap()
}
/// Windows takes 255 letters for a name. One that would be longer loses letters at its end, before what tells it from others.
fn fit(stem: &str, end: &str) -> String {
    let (most, mut n) = (255usize.saturating_sub(end.encode_utf16().count()), 0);
    let short: String = stem.chars().take_while(|c| { n += c.len_utf16(); n <= most }).collect();
    if short.len() == stem.len() { format!("{stem}{end}") } else { format!("{}{end}", short.trim_end_matches([' ', '.'])) }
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
        return convert(home, j, &j.path, &j.path.file_stem().unwrap_or_default().to_string_lossy(), &dir, j.wish.clone(), live, &|a, b| tell(a, b, false), &instead);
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
        match convert(home, j, f, &stem, &dir, Wish { same: true, ..j.wish.clone() }, live, &|a, b| tell((i as f64 + a) / n as f64, b, false), &instead) {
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
    let (ext, mux) = formats::container(&j.format, &m, &wish.opts).ok_or("failed|")?;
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
        pictures::make(pictures::recipe(&j.format, mux, &m, wish, from, &part), live).map_err(|e| drop_part(if live.stop.load(Relaxed) { "stopped|".into() } else { why(&e) }))?;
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
    if m.duration > 0.0 && wish.opts.start.is_some_and(|s| s.is_finite() && s >= m.duration) {
        return Err(drop_part("trim|".into()));
    }
    let mut device = j.device;
    let mut wish = wish;
    let mut _subs = None;
    if let Some(sub_src) = wish.opts.sub_ext.clone().filter(|x| !x.is_empty()) {
        let sub_ext = Path::new(&sub_src).extension().and_then(|e| e.to_str()).filter(|e| e.chars().all(|c| c.is_ascii_alphanumeric())).unwrap_or("srt");
        // In a folder of its own that is written down like a half file, so that a crash leaves nothing. Not in the user's folder.
        let at = home.join(format!("{}-{}.subs.morfz", *MARK, j.id));
        let nest = Nest(at.clone(), halves::note(home, &at));
        fs::create_dir_all(&at).map_err(|_| "write|")?;
        wish.opts.sub_ext = Some(formats::ensure_utf8_sub(Path::new(&sub_src), &at.join(format!("s.{sub_ext}"))).map_err(|e| format!("{e}|"))?.to_string_lossy().into_owned());
        _subs = Some(nest);
    }
    if j.format == "copy" && mux == "matroska" {
        instead("mkv");
    }
    if wish.opts.crop_mode == "auto" && m.kind == "video" && j.format != "copy" {
        let det = formats::detect_crop(from, m.duration, m.wide, m.high, &live.stop, |g| live.take(g));
        if live.stop.load(Relaxed) {
            return Err(drop_part("stopped|".into()));
        }
        if let Some((t, b, l, r)) = det {
            wish.opts.crop_top = t;
            wish.opts.crop_bottom = b;
            wish.opts.crop_left = l;
            wish.opts.crop_right = r;
        }
    }
    loop {
        let plan = formats::recipe_plan(&j.format, Some(from), &m, device, wish.clone()).ok_or("nothing|")?;
        match once(from, &plan, mux, &part, live, tell) {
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
fn once(from: &Path, plan: &formats::Plan, mux: &str, part: &Path, live: &Live, tell: &impl Fn(f64, f64)) -> Result<(), String> {
    let mut c = engines::command("ffmpeg");
    c.args(["-v", "error", "-nostats", "-stats_period", "0.25", "-progress", "pipe:1", "-y", "-protocol_whitelist", "file,pipe"]).args(&plan.input_args).arg("-i").arg(from);
    for (extra_args, extra) in &plan.extra_inputs {
        c.args(["-protocol_whitelist", "file,pipe"]).args(extra_args).arg("-i").arg(extra);
    }
    c.args(&plan.output_args).args(["-f", mux]).arg(part);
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
                Some(("progress", _)) => tell(if plan.expected_duration > 0.0 { (at / plan.expected_duration).clamp(0.0, 1.0) } else { 0.0 }, speed),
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
    if plan.expected_duration > 2.0 && new.duration > 0.0 && new.duration < plan.expected_duration * 0.97 - 1.0 {
        return Err(format!("short|{}|{}", new.duration.round(), plan.expected_duration.round()));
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
        run(&to.join("home"), &Job { id: 1, path: p.into(), format: f.into(), device: d, wish: Wish { quality: 0, height: 360, slow: false, side: 100, same: false, opts: Default::default() }, folder: Some(to.into()), link: None }, &Live::default(), |_, _, _| (), |_| ())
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
        own(&["-f", "lavfi", "-i", "gradients=s=300x200:c0=red:c1=0xff000000:n=2,format=rgba", "-frames:v", "1"], &from);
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
        let w = |same, height| Wish { quality: 1, height, slow: false, side: 0, same, opts: Default::default() };
        let has = |id: &str, w, x: &str| formats::recipe(id, &m, Device::Cpu, w).unwrap().join(" ").contains(x);
        assert!(has("mp4_h264", w(true, 0), "-c:v copy") && has("mp4_h264", w(true, 0), "-c:a:0 copy") && has("m4a", w(true, 0), "-c:a:0 copy"));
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
        let j = Job { id: 1, path: format!("{M}h264_ac3.mkv").into(), format: "mkv_vvc".into(), device: Device::Cpu, wish: Wish { quality: 2, height: 0, slow: false, side: 0, same: false, opts: Default::default() }, folder: Some(d.path().into()), link: None };
        let home = tempfile::tempdir().unwrap();
        assert!(run(home.path(), &j, &l, |_, _, _| (), |_| ()).unwrap_err().starts_with("stopped"));
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0);
        assert_eq!(fs::read_dir(home.path().join("halves")).unwrap().count(), 0, "written down, and taken back");
    }
    #[test]
    fn troubles_in_words() {
        assert!(why("x: No space left on device").starts_with("space|") && why("moov atom not found").starts_with("damaged|") && why("").starts_with("failed|"));
    }
    #[test]
    fn options_work_with_ffmpeg() {
        if std::env::var_os("MORFZ_ENGINES").is_none() {
            unsafe { std::env::set_var("MORFZ_ENGINES", concat!(env!("CARGO_MANIFEST_DIR"), "/../../engines")) };
        }
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("src.mkv");
        let st = engines::command("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=duration=6:size=320x240:rate=25", "-f", "lavfi", "-i", "sine=frequency=440:duration=6", "-vf", "drawbox=x=0:y=0:w=320:h=30:color=black:t=fill,drawbox=x=0:y=210:w=320:h=30:color=black:t=fill", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"])
            .arg(&src)
            .status()
            .unwrap();
        assert!(st.success());
        let srt = d.path().join("test [1].srt");
        fs::write(&srt, "1\n00:00:00,000 --> 00:00:04,000\nHello MorfZ\n").unwrap();

        let home = d.path().join("home");
        // Trim + manual crop + rotate 90 + mute
        let j1 = Job {
            id: 1,
            path: src.clone(),
            format: "mp4_h264".into(),
            device: Device::Cpu,
            wish: Wish {
                quality: 0,
                opts: formats::Options {
                    start: Some(1.0),
                    end: Some(4.0),
                    crop_mode: "manual".into(),
                    crop_top: 30,
                    crop_bottom: 30,
                    rotate: 90,
                    mute: true,
                    ..Default::default()
                },
                ..Default::default()
            },
            folder: Some(d.path().join("out1")),
            link: None,
        };
        let (p1, _) = run(&home, &j1, &Live::default(), |_, _, _| (), |_| ()).unwrap();
        let m1 = media::read(&p1).unwrap();
        assert!((m1.duration - 3.0).abs() < 0.6, "trimmed duration: {m1:?}");
        assert_eq!((m1.wide, m1.high), (180, 320), "cropped & rotated: {m1:?}");
        assert!(m1.sounds.is_empty(), "muted: {m1:?}");

        // Auto-crop + external SRT burn-in + filters + audio mixdown/gain/drc/loudnorm
        let j2 = Job {
            id: 2,
            path: src.clone(),
            format: "mp4_h264".into(),
            device: Device::Cpu,
            wish: Wish {
                quality: 0,
                opts: formats::Options {
                    crop_mode: "auto".into(),
                    denoise: "light".into(),
                    sharpen: "light".into(),
                    deblock: "weak".into(),
                    grayscale: true,
                    sub_ext: Some(srt.to_string_lossy().into_owned()),
                    sub_burn: true,
                    audio_mixdown: "stereo".into(),
                    audio_gain_db: 2.0,
                    audio_drc: true,
                    audio_loudnorm: true,
                    ..Default::default()
                },
                ..Default::default()
            },
            folder: Some(d.path().join("out2")),
            link: None,
        };
        let (p2, _) = run(&home, &j2, &Live::default(), |_, _, _| (), |_| ()).unwrap();
        let m2 = media::read(&p2).unwrap();
        assert!(m2.high <= 184 && m2.high >= 170, "auto-cropped height: {m2:?}");
        assert_eq!(m2.channels, 2);
    }
    #[test]
    fn regressions_work_with_ffmpeg() {
        if std::env::var_os("MORFZ_ENGINES").is_none() {
            unsafe { std::env::set_var("MORFZ_ENGINES", concat!(env!("CARGO_MANIFEST_DIR"), "/../../engines")) };
        }
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");

        // Bug #1: Portrait rotated MP4 (coded 320x180, display_rotation -90 => display 180x320)
        let rot_src = d.path().join("portrait.mp4");
        let st = engines::command("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=duration=4:size=320x180:rate=25", "-f", "lavfi", "-i", "sine=frequency=440:duration=4", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"])
            .arg(&rot_src)
            .status()
            .unwrap();
        assert!(st.success());
        let rot_file = d.path().join("portrait_rot.mp4");
        let st2 = engines::command("ffmpeg")
            .args(["-v", "error", "-y", "-display_rotation", "-90", "-i"])
            .arg(&rot_src)
            .args(["-c", "copy"])
            .arg(&rot_file)
            .status()
            .unwrap();
        assert!(st2.success());
        let mr = media::read(&rot_file).unwrap();
        assert_eq!((mr.wide, mr.high), (180, 320), "display dims after rotation: {mr:?}");
        let jr = Job {
            id: 10,
            path: rot_file,
            format: "mp4_h264".into(),
            device: Device::Cpu,
            wish: Wish {
                quality: 0,
                opts: formats::Options { crop_mode: "auto".into(), ..Default::default() },
                ..Default::default()
            },
            folder: Some(d.path().join("rot_out")),
            link: None,
        };
        let (pr, _) = run(&home, &jr, &Live::default(), |_, _, _| (), |_| ()).unwrap();
        let mro = media::read(&pr).unwrap();
        assert_eq!((mro.wide, mro.high), (180, 320), "auto-crop must preserve portrait dims: {mro:?}");

        // Bug #7 & #8 & #9: apostrophe in filename + Windows-1253 Greek external SRT + trim bounds
        let apo_mkv = d.path().join("it's [1].mkv");
        let srt_cp1253 = d.path().join("it's [1].srt");
        // "1\n00:00:00,000 --> 00:00:04,000\nΚαλημέρα\n"
        let mut sub_bytes = b"1\n00:00:00,000 --> 00:00:04,000\n".to_vec();
        sub_bytes.extend_from_slice(&[0xCAu8, 0xE1, 0xEB, 0xE7, 0xEC, 0xDD, 0xF1, 0xE1, b'\n']);
        fs::write(&srt_cp1253, sub_bytes).unwrap();
        let st3 = engines::command("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=duration=4:size=320x240:rate=25", "-f", "lavfi", "-i", "sine=frequency=440:duration=4", "-sub_charenc", "CP1253", "-i"])
            .arg(&srt_cp1253)
            .args(["-map", "0:v", "-map", "1:a", "-map", "2:0", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-c:s", "srt"])
            .arg(&apo_mkv)
            .status()
            .unwrap();
        assert!(st3.success());

        // Embedded burn-in with apostrophe in MKV path + end past duration (Bug #7 + #9)
        let j_apo = Job {
            id: 11,
            path: apo_mkv.clone(),
            format: "mp4_h264".into(),
            device: Device::Cpu,
            wish: Wish {
                quality: 0,
                opts: formats::Options {
                    end: Some(99.0),
                    sub_burn: true,
                    sub_burn_track: Some(2),
                    ..Default::default()
                },
                ..Default::default()
            },
            folder: Some(d.path().join("apo_out")),
            link: None,
        };
        let (pa, _) = run(&home, &j_apo, &Live::default(), |_, _, _| (), |_| ()).unwrap();
        assert!(media::read(&pa).unwrap().duration >= 3.5);

        // External Windows-1253 SRT with apostrophe burned in + start past duration returns trim|
        let j_ext = Job {
            id: 12,
            path: apo_mkv.clone(),
            format: "mp4_h264".into(),
            device: Device::Cpu,
            wish: Wish {
                quality: 0,
                opts: formats::Options {
                    start: Some(1.0),
                    sub_ext: Some(srt_cp1253.to_string_lossy().into_owned()),
                    sub_burn: true,
                    audio_tracks: Some(vec![]), // Bug #3: empty => muted
                    ..Default::default()
                },
                ..Default::default()
            },
            folder: Some(d.path().join("ext_out")),
            link: None,
        };
        let (pe, _) = run(&home, &j_ext, &Live::default(), |_, _, _| (), |_| ()).unwrap();
        let me = media::read(&pe).unwrap();
        assert!(me.sounds.is_empty(), "empty audio_tracks should mute: {me:?}");

        let j_trim = Job {
            id: 13,
            path: apo_mkv.clone(),
            format: "mp4_h264".into(),
            device: Device::Cpu,
            wish: Wish {
                quality: 0,
                opts: formats::Options { start: Some(99.0), ..Default::default() },
                ..Default::default()
            },
            folder: Some(d.path().join("trim_out")),
            link: None,
        };
        assert_eq!(run(&home, &j_trim, &Live::default(), |_, _, _| (), |_| ()).unwrap_err(), "trim|");

        // Bug #6: explicit copy mode with audio_gain_db re-encodes audio cleanly
        let j_copy_fx = Job {
            id: 14,
            path: apo_mkv,
            format: "copy".into(),
            device: Device::Cpu,
            wish: Wish {
                quality: 0,
                opts: formats::Options { audio_gain_db: 3.0, sub_burn: true, sub_burn_track: Some(2), ..Default::default() },
                ..Default::default()
            },
            folder: Some(d.path().join("copy_out")),
            link: None,
        };
        let (pc, _) = run(&home, &j_copy_fx, &Live::default(), |_, _, _| (), |_| ()).unwrap();
        let mc = media::read(&pc).unwrap();
        assert!(!mc.sounds.is_empty() && !mc.texts.is_empty(), "copy with fx keeps sub track and audio: {mc:?}");
    }
    fn own(engine: &[&str], to: &Path) {
        unsafe { std::env::set_var("MORFZ_ENGINES", concat!(env!("CARGO_MANIFEST_DIR"), "/../../engines")) };
        assert!(engines::command("ffmpeg").args(["-v", "error", "-y"]).args(engine).arg(to).status().unwrap().success());
    }
    fn job(path: &Path, format: &str, to: &Path, opts: formats::Options) -> Job {
        Job { id: 1, path: path.into(), format: format.into(), device: Device::Cpu, wish: Wish { quality: 1, opts, ..Default::default() }, folder: Some(to.into()), link: None }
    }
    #[test]
    fn same_quality_never_makes_a_sound_anew() {
        use formats::{AudioTrackOpt, Options};
        let d = tempfile::tempdir().unwrap();
        let film = d.path().join("ήχοι.mkv");
        own(&["-f", "lavfi", "-i", "testsrc=s=160x120:d=2", "-f", "lavfi", "-i", "sine=d=2", "-map", "0", "-map", "1", "-map", "1", "-pix_fmt", "yuv420p", "-c:a:0", "aac", "-c:a:1", "flac"], &film);
        let said = std::cell::RefCell::new(vec![]);
        let mut n = 0;
        let mut go = |o: Options| { n += 1; said.borrow_mut().clear(); let (p, _) = run(&d.path().join("home"), &job(&film, "copy", &d.path().join(n.to_string()), o), &Live::default(), |_, _, _| (), |x| said.borrow_mut().push(x.to_string())).unwrap(); (p.extension().unwrap().to_string_lossy().into_owned(), media::read(&p).unwrap().audio_tracks.into_iter().map(|t| t.codec).collect::<Vec<_>>(), said.borrow().join("")) };
        let of = |e: &str, l: &[&str], s: &str| (e.to_string(), l.iter().map(|x| x.to_string()).collect::<Vec<_>>(), s.to_string());
        assert_eq!(go(Options::default()), of("mkv", &["aac", "flac"], "mkv"), "both as they were, and it is told");
        let only = |index, gain_db| Options { audio_tracks: Some(vec![AudioTrackOpt { index, gain_db, ..Default::default() }]), ..Default::default() };
        assert_eq!(go(only(1, 0.0)), of("mp4", &["aac"], ""), "what is left out does not matter");
        assert_eq!(go(only(2, 0.0)), of("mkv", &["flac"], "mkv"));
        assert_eq!(go(only(2, 3.0)), of("mp4", &["aac"], ""), "made anew only when something is done to it");
        assert_eq!(go(Options { mute: true, ..Default::default() }), of("mp4", &[], ""));
    }
    #[test]
    fn the_copy_of_a_subtitle_is_written_down() {
        let d = tempfile::tempdir().unwrap();
        let (film, home, out) = (d.path().join("μ.mkv"), d.path().join("home"), d.path().join("out"));
        own(&["-f", "lavfi", "-i", "testsrc2=s=1280x720:d=20", "-pix_fmt", "yuv420p", "-preset", "ultrafast"], &film);
        let with = |s: &str| formats::Options { sub_ext: Some(d.path().join(s).to_string_lossy().into_owned()), sub_burn: true, ..Default::default() };
        assert_eq!(run(&home, &job(&film, "mp4_h264", &out, with("none.srt")), &Live::default(), |_, _, _| (), |_| ()), Err("nosub|".into()));
        fs::write(d.path().join("a.srt"), "1\n00:00:00,000 --> 00:00:04,000\nα\n").unwrap();
        let l = Live::default();
        std::thread::scope(|s| {
            let j = job(&film, "mkv_vvc", &out, with("a.srt"));
            let (l, home) = (&l, &home);
            let h = s.spawn(move || run(home, &j, l, |_, _, _| (), |_| ()));
            let subs = || fs::read_dir(home).into_iter().flatten().flatten().map(|e| e.path()).find(|p| p.to_string_lossy().ends_with(".subs.morfz"));
            let end = std::time::Instant::now() + Duration::from_secs(10);
            while l.group.lock().unwrap().is_none() && std::time::Instant::now() < end { std::thread::sleep(Duration::from_millis(20)); }
            let at = subs().expect("beside the settings, not in the user's folder");
            assert!(fs::read_dir(&out).unwrap().flatten().all(|e| e.path().extension().is_some_and(|x| x == "morfz")));
            assert_eq!(fs::read_dir(home.join("halves")).unwrap().count(), 2, "the film and the subtitle");
            l.stop.store(true, Relaxed);
            assert!(h.join().unwrap().is_err() && !at.exists());
            assert_eq!(fs::read_dir(home.join("halves")).unwrap().count(), 0);
            // The same after a crash: only the note tells of it.
            fs::create_dir(&at).unwrap();
            fs::write(at.join("s.srt"), "x").unwrap();
            fs::write(home.join("halves").join(format!("{}-99.json", *MARK)), serde_json::to_vec(at.to_str().unwrap()).unwrap()).unwrap();
            halves::tidy(home);
            assert!(!at.exists());
        });
    }
    #[test]
    fn a_pause_holds_pictures_too() {
        let d = tempfile::tempdir().unwrap();
        let from = d.path().join("big.png");
        own(&["-f", "lavfi", "-i", "testsrc2=s=3000x2400,noise=alls=40", "-frames:v", "1"], &from);
        let l = Live::default();
        std::thread::scope(|s| {
            // Paused before it begins, as between two photos of an album.
            l.hold(true);
            let j = job(&from, "avif", &d.path().join("out"), Default::default());
            let (l, home) = (&l, d.path().join("home"));
            let h = s.spawn(move || run(&home, &j, l, |_, _, _| (), |_| ()));
            let end = std::time::Instant::now() + Duration::from_secs(10);
            while l.group.lock().unwrap().is_none() && std::time::Instant::now() < end { std::thread::sleep(Duration::from_millis(10)); }
            std::thread::sleep(Duration::from_secs(9));
            assert!(!h.is_finished(), "it waits");
            for on in [false, true, true, false] { l.hold(on); std::thread::sleep(Duration::from_millis(100)); }
            assert!(h.join().unwrap().is_ok(), "and goes on");
        });
    }
    #[test]
    fn a_name_that_is_too_long_is_made_to_fit() {
        let d = tempfile::tempdir().unwrap();
        for c in ["Ω", "😺"] {
            let stem = c.repeat(251 / c.encode_utf16().count());
            let units = |p: &Path| p.file_name().unwrap().to_string_lossy().encode_utf16().count();
            for want in ["", " (2)", " (3)"] {
                let part = d.path().join("part");
                fs::write(&part, "x").unwrap();
                let p = settle(&part, d.path(), &stem, "webm").unwrap();
                assert!(p.exists() && units(&p) <= 255 && p.to_string_lossy().ends_with(&format!("{want}.webm")), "{want}");
            }
        }
        assert_eq!(fit("film", ".mp4"), "film.mp4");
    }
    #[test]
    fn a_subtitle_from_outside_and_those_of_the_film() {
        use formats::Options;
        let d = tempfile::tempdir().unwrap();
        let at = |n: &str| d.path().join(n);
        for (n, w) in [("a", "FIRST"), ("b", "SECOND"), ("x", "OUTSIDE")] {
            fs::write(at(&format!("{n}.srt")), format!("1\n00:00:00,000 --> 00:00:02,000\n{w}\n")).unwrap();
        }
        let (a, b, x) = (at("a.srt"), at("b.srt"), at("x.srt").to_string_lossy().into_owned());
        own(&["-f", "lavfi", "-i", "color=s=160x120:d=2", "-i", a.to_str().unwrap(), "-i", b.to_str().unwrap(), "-map", "0", "-map", "1", "-map", "2", "-pix_fmt", "yuv420p", "-c:s", "srt", "-disposition:s:0", "default", "-disposition:s:1", "forced"], &at("two.mkv"));
        // Text, shown first, forced.
        let subs = |p: &Path| media::read(p).unwrap().sub_tracks.iter().enumerate().map(|(n, t)| { let o = engines::command("ffmpeg").args(["-v", "error", "-i"]).arg(p).args(["-map", &format!("0:s:{n}"), "-f", "srt", "-"]).output().unwrap(); (String::from_utf8_lossy(&o.stdout).lines().nth(2).unwrap_or("").trim().to_string(), t.default, t.forced) }).collect::<Vec<_>>();
        let mut n = 0;
        let mut go = |f: &str, o: Options| { n += 1; subs(&run(&at("home"), &job(&at("two.mkv"), f, &at(&n.to_string()), o), &Live::default(), |_, _, _| (), |_| ()).unwrap().0) };
        let (one, two, out) = (("FIRST".to_string(), false, false), ("SECOND".to_string(), false, true), ("OUTSIDE".to_string(), true, false));
        for f in ["mkv_h264", "copy", "mp4_h264"] {
            let with = |burn, only| Options { sub_ext: Some(x.clone()), sub_burn: burn, sub_only: only, ..Default::default() };
            // MP4 has no place for "forced" in every version of the engine; what matters there is which one is shown.
            let plain = |l: Vec<(String, bool, bool)>| l.into_iter().map(|t| (t.0, t.1, t.2 && f == "mkv_h264")).collect::<Vec<_>>();
            assert_eq!(plain(go(f, with(false, false))), plain(vec![one.clone(), two.clone(), out.clone()]), "{f}: all, and the outside one first");
            assert_eq!(plain(go(f, with(false, true))), plain(vec![out.clone()]), "{f}: only the outside one");
            if f != "copy" {
                // The engine marks the first one in an MP4 by itself; the window says that two may be seen.
                let l = plain(go(f, with(true, false))).into_iter().map(|t| (t.0, t.1 && f != "mp4_h264", t.2)).collect::<Vec<_>>();
                assert_eq!(l, plain(vec![one.clone(), two.clone()]), "{f}: burnt, and none shown over it");
                assert!(go(f, with(true, true)).is_empty(), "{f}: burnt, and no other");
            }
            assert_eq!(go(f, Options { sub_only: true, ..Default::default() }).len(), 2, "{f}: alone it takes nothing away");
        }
    }
    #[test]
    fn one_sound_of_several() {
        use formats::Options;
        let d = tempfile::tempdir().unwrap();
        let film = |n: &str, l: &[(&str, &str, bool)]| {
            let mut a: Vec<String> = ["-f", "lavfi", "-i", "testsrc=s=160x120:d=1", "-f", "lavfi", "-i", "sine=d=1", "-map", "0"].map(String::from).into();
            for _ in l { a.extend(["-map".into(), "1".into()]); }
            for (i, (lang, title, usual)) in l.iter().enumerate() {
                for x in [format!("language={lang}"), format!("title={title}")] { a.extend([format!("-metadata:s:a:{i}"), x]); }
                a.extend([format!("-disposition:a:{i}"), if *usual { "default" } else { "0" }.into()]);
            }
            a.extend(["-pix_fmt", "yuv420p", "-c:a", "aac"].map(String::from));
            let p = d.path().join(n);
            own(&a.iter().map(String::as_str).collect::<Vec<_>>(), &p);
            p
        };
        let films = [film("a.mkv", &[("eng", "", true), ("gre", "", false)]), film("b.mkv", &[("ell", "Σχόλια σκηνοθέτη", true), ("ell", "Ταινία", false), ("eng", "", false)]), film("c.mkv", &[("eng", "", true), ("fre", "", false)]), film("d.mkv", &[("und", "one", true), ("und", "two", false)])];
        let mut n = 0;
        let mut go = |p: &Path, f: &str, o: Options| { n += 1; let p = run(&d.path().join("home"), &job(p, f, &d.path().join(n.to_string()), o), &Live::default(), |_, _, _| (), |_| ()).unwrap().0; media::read(&p).unwrap().audio_tracks.iter().map(|t| (formats::lang_of(&t.lang), t.codec.clone(), t.default)).collect::<Vec<_>>() };
        let keep = |k: &str| Options { sound_keep: k.into(), ..Default::default() };
        for f in ["mp4_h264", "mkv_h264", "copy"] {
            assert_eq!(go(&films[0], f, keep("lang:el")), [("el".to_string(), "aac".to_string(), true)], "{f}: the one that stays is the usual one");
            assert_eq!(go(&films[1], f, keep("lang:el")).len(), 1);
            assert_eq!(go(&films[2], f, keep("lang:el")).len(), 2, "{f}: never without sound");
            assert_eq!((go(&films[3], f, keep("pos:2")).len(), go(&films[0], f, keep("pos:3")).len()), (1, 2));
        }
        let m = media::read(&films[1]).unwrap();
        assert_eq!((formats::keep_one(&m.audio_tracks, "lang:el"), formats::keep_one(&m.audio_tracks, "lang:de")), (Some(m.audio_tracks[1].index), None), "the film, not the commentary, although that one is marked");
        assert_eq!(go(&films[0], "mp3", keep("lang:el")).len(), 1);
        let own_list = Options { audio_tracks: Some(vec![formats::AudioTrackOpt { index: 1, ..Default::default() }]), ..keep("lang:el") };
        assert_eq!(go(&films[0], "mkv_h264", own_list)[0].0, "en", "a file's own choice wins");
        assert_eq!(["eng", "en-US", "English", "GRE", "und", "", "xyz"].map(formats::lang_of), ["en", "en", "en", "el", "", "", "xyz"]);
    }
}
