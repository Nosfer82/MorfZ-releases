//! What this PC can do. Every way of making a film is really tried: a card may be listed and still not know a format.
use crate::{engines, formats::{self, Device, HARD}};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io::{BufRead, BufReader}, path::Path, process::Stdio, sync::atomic::{AtomicBool, Ordering::Relaxed}, time::{Duration, Instant}};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Check {
    pub cpu: String,
    pub threads: usize,
    /// "nvidia", "intel", "amd" with the card's own name.
    pub cards: BTreeMap<String, String>,
    /// Codec, then device: pictures a second at 1080p. What is missing does not work here.
    pub speeds: BTreeMap<String, BTreeMap<String, u32>>,
}
pub const NAMES: [(&str, Device); 4] = [("nvidia", Device::Nvidia), ("intel", Device::Intel), ("amd", Device::Amd), ("cpu", Device::Cpu)];

fn cards() -> BTreeMap<String, String> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    let mut l = BTreeMap::new();
    unsafe {
        let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return l };
        let mut i = 0;
        while let Ok(a) = f.EnumAdapters1(i) {
            i += 1;
            let Ok(d) = a.GetDesc1() else { continue };
            let who = match d.VendorId { 0x10DE => "nvidia", 0x8086 => "intel", 0x1002 | 0x1022 => "amd", _ => continue };
            let n = d.Description.iter().position(|c| *c == 0).unwrap_or(d.Description.len());
            l.entry(who.to_string()).or_insert(String::from_utf16_lossy(&d.Description[..n]));
        }
    }
    l
}
fn cpu() -> String {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let (mut b, mut n) = ([0u16; 128], 256u32);
    let ok = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0").as_ptr(), w("ProcessorNameString").as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), b.as_mut_ptr().cast(), &mut n) };
    if ok != 0 { String::new() } else { String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]).trim().into() }
}
/// Pictures a second, without the time a card needs to wake up.
fn speed(film: &Path, codec: &str, d: Device, most: Duration, stop: &AtomicBool) -> Option<u32> {
    let mut c = engines::command("ffmpeg");
    c.args(["-v", "error", "-nostats", "-stats_period", "0.1", "-progress", "pipe:1", "-stream_loop", "-1", "-i"]).arg(film).args(formats::picture(codec, d, 1, false, false)).args(["-an", "-f", "null", "-"]).stderr(Stdio::null());
    let (mut child, group) = engines::start(&mut c).ok()?;
    let out = child.stdout.take()?;
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || BufReader::new(out).lines().map_while(Result::ok).filter_map(|l| l.strip_prefix("frame=")?.trim().parse::<u32>().ok()).take_while(|n| tell.send((*n, Instant::now())).is_ok()).count());
    let begun = Instant::now();
    let (mut first, mut last) = (None, None);
    while !stop.load(Relaxed) {
        // A first picture may take a while on a card that sleeps; after that the clock runs.
        let left = match first { None => Duration::from_secs(8), Some((_, t)) => { let t: Instant = t; most.saturating_sub(t.elapsed()) } };
        if left.is_zero() || begun.elapsed() > Duration::from_secs(12) {
            break;
        }
        match told.recv_timeout(left) {
            Ok(x) if x.0 == 0 => {}
            Ok(x) => { first = first.or(Some(x)); last = Some(x); }
            Err(_) => break,
        }
    }
    group.kill();
    let _ = child.wait();
    let ((a, s), (b, e)) = (first?, last?);
    let t = (e - s).as_secs_f64();
    (b > a && t > 0.3).then(|| ((b - a) as f64 / t).round().max(1.0) as u32)
}
/// `tell` hears how far it is and what is tried now.
pub fn run(temp: &Path, stop: &AtomicBool, tell: impl Fn(f64, &str, &str)) -> Result<Check, String> {
    let mut c = Check { cpu: cpu(), threads: std::thread::available_parallelism().map_or(1, |n| n.get()), cards: cards(), ..Default::default() };
    tell(0.0, "", "");
    std::fs::create_dir_all(temp).map_err(|e| e.to_string())?;
    let film = temp.join("check.mp4");
    // Things that move, and grain as a camera makes it.
    engines::ask("ffmpeg", &["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=1920x1080:r=30:d=4,noise=alls=6:allf=t", "-c:v", "libx264", "-preset", "ultrafast", "-crf", "20", "-pix_fmt", "yuv420p", &film.to_string_lossy()], Duration::from_secs(60)).ok_or("engine")?;
    let all: Vec<_> = HARD.iter().chain(&["vvc"]).flat_map(|k| NAMES.iter().map(move |n| (*k, n.0, n.1))).filter(|x| x.1 == "cpu" || c.cards.contains_key(x.1) && x.0 != "vvc").collect();
    for (n, (codec, name, d)) in all.iter().enumerate() {
        if stop.load(Relaxed) {
            return Err("stopped".into());
        }
        tell(n as f64 / all.len() as f64, codec, name);
        // One after the other: together they would slow each other down.
        if let Some(f) = speed(&film, codec, *d, Duration::from_millis(1800), stop) {
            c.speeds.entry(codec.to_string()).or_default().insert(name.to_string(), f);
        }
    }
    let _ = std::fs::remove_file(film);
    Ok(c)
}
/// Who should make this codec. `rank` is "fast", "balanced" or "small".
pub fn best(c: &Check, codec: &str, rank: &str) -> Device {
    let Some(l) = c.speeds.get(codec) else { return Device::Cpu };
    let cpu = l.get("cpu").copied().unwrap_or(0);
    let top = NAMES.iter().filter_map(|n| Some((l.get(n.0)?, n.1))).max_by_key(|x| *x.0);
    match (rank, top) {
        ("small", _) if cpu > 0 => Device::Cpu,
        // A little faster is not worth waking a card for: the processor knows every kind of film.
        ("balanced", Some((f, _))) if cpu * 2 >= *f => Device::Cpu,
        (_, Some((_, d))) => d,
        _ => Device::Cpu,
    }
}
/// How many files at once: a card and the processor can share the work, but a small processor should not be split.
pub fn together(c: &Check) -> usize {
    let hard = c.speeds.values().flat_map(|l| l.keys()).filter(|k| *k != "cpu").collect::<std::collections::BTreeSet<_>>().len();
    match c.threads { 0..=5 => 1, 6..=15 => 1 + hard.min(1), _ => 2 + hard.min(1) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn who_does_what() {
        let mut c = Check { threads: 28, ..Default::default() };
        for (k, l) in [("h264", [("nvidia", 228), ("intel", 284), ("cpu", 119)]), ("hevc", [("nvidia", 314), ("intel", 125), ("cpu", 43)])] {
            c.speeds.insert(k.into(), l.map(|(a, b)| (a.to_string(), b)).into());
        }
        c.speeds.insert("av1".into(), [("cpu".to_string(), 100)].into());
        assert_eq!([best(&c, "h264", "balanced"), best(&c, "hevc", "balanced"), best(&c, "av1", "fast"), best(&c, "hevc", "small"), best(&c, "vp9", "fast")], [Device::Intel, Device::Nvidia, Device::Cpu, Device::Cpu, Device::Cpu]);
        c.speeds.get_mut("h264").unwrap().insert("cpu".into(), 150);
        assert_eq!(best(&c, "h264", "balanced"), Device::Cpu);
        assert_eq!((together(&c), together(&Check { threads: 4, ..Default::default() })), (3, 1));
    }
}
