//! Films, sounds and photos behind a link, with yt-dlp and gallery-dl.
use crate::{accounts, engines, formats, jobs::Live, media};
use serde::Serialize;
use serde_json::Value;
use std::{io::{BufRead, BufReader, Read}, path::{Path, PathBuf}, process::Command, sync::atomic::{AtomicBool, Ordering::Relaxed}, time::Duration};

#[derive(Debug, Clone, Default, Serialize)]
pub struct Found {
    pub url: String,
    pub title: String,
    pub site: String,
    pub kind: String,
    pub duration: f64,
    pub wide: u32,
    pub high: u32,
    /// How many photos.
    pub count: u32,
}
/// The most that one link gives. One more is asked for, to know whether there is more.
const FILMS: usize = 300;
const ALBUM: usize = 200;
const PHOTOS: [&str; 7] = ["jpg", "jpeg", "png", "webp", "gif", "avif", "heic"];

/// Only public addresses of the web: nothing that a tool could take for an option, a file, or a local/private network target.
pub fn proper(u: &str) -> Option<String> {
    let u = u.trim();
    let u = if u.starts_with("www.") { format!("https://{u}") } else { u.to_string() };
    let p = tauri::Url::parse(&u).ok()?;
    if !["http", "https"].contains(&p.scheme()) {
        return None;
    }
    let bad_v4 = |ip: std::net::Ipv4Addr| {
        let o = ip.octets();
        ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast() || (o[0] == 100 && (64..=127).contains(&o[1]))
    };
    let host = p.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local") || host.ends_with(".internal") {
        return None;
    }
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<std::net::Ipv4Addr>() {
        if bad_v4(ip) {
            return None;
        }
    } else if let Ok(ip) = bare.parse::<std::net::Ipv6Addr>() {
        let seg0 = ip.segments()[0];
        if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() || (seg0 & 0xfe00) == 0xfc00 || (seg0 & 0xffc0) == 0xfe80 {
            return None;
        }
        if let Some(v4) = ip.to_ipv4_mapped()
            && bad_v4(v4)
        {
            return None;
        }
    }
    Some(p.to_string())
}
fn film(home: &Path, cookies: Option<&Path>) -> Command {
    let mut c = engines::command("yt-dlp");
    c.args(["--ignore-config", "--no-playlist", "--color", "never", "--encoding", "utf-8", "--socket-timeout", "20", "--js-runtimes"]).arg(format!("deno:{}", engines::file("deno").display())).arg("--ffmpeg-location").arg(engines::dir()).arg("--cache-dir").arg(home.join("cache"));
    if let Some(p) = cookies {
        // Slower with an account, so that the site does not take it for a machine.
        c.arg("--cookies").arg(p).args(["--sleep-requests", "1", "--sleep-interval", "2", "--max-sleep-interval", "6"]);
    }
    c
}
fn photos(cookies: Option<&Path>, most: usize) -> Command {
    let mut c = engines::command("gallery-dl");
    c.args(["--config-ignore", "--no-input", "--range", &format!("1-{most}")]);
    if let Some(p) = cookies {
        c.arg("--cookies").arg(p).args(["--sleep-request", "1-3"]);
    }
    c
}
/// A short word for what a tool complained about.
fn why(said: &str) -> String {
    let l = said.to_lowercase();
    let has = |k: &[&str]| k.iter().any(|x| l.contains(x));
    let k = if has(&["drm"]) { "drm" } else if has(&["sign in", "log in", "login", "logged in", "cookies", "private", "authenticat", "age-restricted", "members-only", "registered users", "authorization"]) { "login" } else if has(&["429", "too many requests", "rate limit", "rate-limit"]) { "many" }
        else if has(&["getaddrinfo", "timed out", "connection refused", "failed to resolve", "network is unreachable", "connectionerror"]) { "offline" } else if has(&["not available in your", "geo restrict", "your country"]) { "country" } else if has(&["404", "410", "removed", "unavailable", "does not exist", "no longer available"]) { "gone" } else if has(&["unsupported url", "no suitable extractor", "no video", "no media"]) { "nolink" } else { "link" };
    let last: Vec<_> = said.lines().filter(|l| l.to_lowercase().contains("error")).collect();
    format!("{k}|{}", last.last().unwrap_or(&said.lines().last().unwrap_or("")).chars().take(400).collect::<String>())
}
fn text(v: &Value) -> Option<String> {
    v.as_str().map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|s| !s.is_empty())
}
fn one(v: &Value, asked: &str) -> Found {
    let n = |k: &str| v[k].as_f64().unwrap_or(0.0);
    let real = |c: &Value| c.as_str().is_some_and(|c| c != "none");
    // A flat list tells nothing about formats; then it is taken for a film.
    let film = v["formats"].as_array().is_none_or(|l| l.iter().any(|f| real(&f["vcodec"]) || f["vcodec"].is_null() && f["acodec"].is_null() && f["format_note"] != "storyboard" && !["mp3", "m4a", "ogg", "opus", "wav", "flac", "aac", "mhtml"].contains(&f["ext"].as_str().unwrap_or(""))));
    let site = v["extractor_key"].as_str().or(v["ie_key"].as_str()).unwrap_or("").to_string();
    let sound = ["Soundcloud", "Bandcamp"].iter().any(|s| site.starts_with(s));
    Found { url: v["webpage_url"].as_str().or(v["url"].as_str()).filter(|u| u.starts_with("http")).unwrap_or(asked).into(), title: text(&v["title"]).unwrap_or_else(|| asked.into()), site, kind: if film && !sound { "video" } else { "audio" }.into(), duration: n("duration"), wide: n("width") as u32, high: n("height") as u32, count: 0 }
}
/// Says whether a list had more than is taken from it.
fn flat(v: &Value, asked: &str, out: &mut Vec<Found>) -> bool {
    match v["entries"].as_array() {
        Some(l) => l.iter().take(FILMS).filter(|e| e.is_object()).fold(l.len() > FILMS, |more, e| flat(e, asked, out) || more),
        None => {
            out.push(one(v, asked));
            false
        }
    }
}
fn album(j: &Value, asked: &str) -> Result<(Found, bool), String> {
    let l = j.as_array().ok_or("link|")?;
    // The same ones that will be fetched; a short film between them counts for the tool, but is no photo.
    let all = || l.iter().filter(|x| x[0] == 3);
    let files: Vec<_> = all().take(ALBUM).filter(|x| x[2]["extension"].as_str().is_some_and(|e| PHOTOS.contains(&e.to_lowercase().as_str()))).collect();
    let Some(f) = files.first() else {
        return Err(l.iter().find(|x| x[0] == -1).map_or("nolink|".into(), |e| why(&e[1].to_string())));
    };
    let m = &f[2];
    let title = ["title", "desc", "description", "caption", "content", "filename"].iter().filter_map(|k| text(&m[k])).find(|t| !["photos", "timeline photos", "mobile uploads"].contains(&t.to_lowercase().as_str())).unwrap_or_else(|| asked.into());
    let n = |k: &str| m[k].as_u64().unwrap_or(0) as u32;
    Ok((Found { url: asked.into(), title: title.chars().take(120).collect(), site: m["category"].as_str().unwrap_or("").into(), kind: "image".into(), wide: n("width"), high: n("height"), count: files.len() as u32, ..Default::default() }, all().count() > ALBUM))
}
/// What is behind a link, and whether there is more than that; a playlist gives each of its films.
pub fn look(home: &Path, url: &str, account: bool, stop: &AtomicBool) -> Result<(Vec<Found>, bool), String> {
    let url = proper(url).ok_or("nolink|")?;
    let lent = if account { Some(accounts::lend(home, &url).ok_or("login|")?) } else { None };
    let cookies = lent.as_ref().map(|l| l.path.as_path());
    let pictures = || -> Result<(Vec<Found>, bool), String> {
        let (_, out, err) = engines::talk(photos(cookies, ALBUM + 1).args(["-j", "--", &url]), Duration::from_secs(90), stop).ok_or("offline|")?;
        serde_json::from_slice::<Value>(&out).map_err(|_| why(&err)).and_then(|j| album(&j, &url)).map(|(f, more)| (vec![f], more))
    };
    // TikTok's photo posts look like a sound to the film tool.
    if url.contains("tiktok.com") && url.contains("/photo/") && let Ok(f) = pictures() {
        return Ok(f);
    }
    let (ok, out, err) = engines::talk(film(home, cookies).args(["-J", "--flat-playlist", "-I", &format!("1:{}", FILMS + 1), "--", &url]), Duration::from_secs(90), stop).ok_or("offline|")?;
    if let Some(v) = Some(&out).filter(|_| ok).and_then(|o| serde_json::from_slice::<Value>(o).ok()).filter(|v| !v.is_null()) {
        let mut l = vec![];
        let more = flat(&v, &url, &mut l);
        // The film tool takes a lone photo for a film, and a TikTok photo post for a sound.
        let photo = v["ext"].as_str().is_some_and(|e| PHOTOS.contains(&e.to_lowercase().as_str()));
        if l.len() == 1 && (photo || l[0].kind == "audio" && url.contains("tiktok.com")) && let Ok(f) = pictures() {
            return Ok(f);
        }
        if !l.is_empty() {
            return Ok((l, more));
        }
    }
    let e = why(&err);
    if e.starts_with("offline") || e.starts_with("drm") {
        return Err(e);
    }
    match pictures() {
        Ok(f) => Ok(f),
        Err(p) if e.starts_with("nolink") => Err(p),
        Err(_) => Err(e),
    }
}
/// Fetches into an empty folder and says which files came. `tell` hears the share and bytes a second.
#[allow(clippy::too_many_arguments)]
pub fn fetch(home: &Path, url: &str, account: bool, image: bool, format: &str, height: u32, count: u32, dir: &Path, live: &Live, tell: &impl Fn(f64, f64)) -> Result<Vec<PathBuf>, String> {
    let url = proper(url).ok_or("nolink|")?;
    let lent = if account { Some(accounts::lend(home, &url).ok_or("login|")?) } else { None };
    let cookies = lent.as_ref().map(|l| l.path.as_path());
    let row = formats::row(format).ok_or("failed|")?;
    let mut c = if image { photos(cookies, ALBUM) } else { film(home, cookies) };
    if image {
        c.arg("-D").arg(dir).args(["--no-mtime", "--", &url]);
    } else {
        c.args(["--newline", "--progress", "--progress-template", "download:MZ|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(info.vcodec)s", "--embed-metadata", "--no-mtime", "--concurrent-fragments", "4", "--merge-output-format", "mkv"]);
        if row.1 == "audio" {
            c.args(["-f", "ba/b", "-S", match row.5 { "aac" => "acodec:aac", "opus" => "acodec:opus", _ => "abr" }]);
        } else {
            // What already comes in the wanted form need not be made again.
            let size = if height > 0 { format!("res:{height}") } else { "res".into() };
            c.args(["-S", &if row.4 == "copy" { size } else { format!("{size},fps,vcodec:{},acodec:{}", match row.4 { "hevc" => "h265", "av1" => "av01", "vp9" => "vp9", _ => "h264" }, if row.5 == "opus" { "opus" } else { "aac" }) }]);
        }
        c.arg("-P").arg(dir).args(["-o", "film.%(ext)s", "--", &url]);
    }
    let (mut child, group) = engines::start(&mut c).map_err(|_| "engine|")?;
    let (out, mut err) = (child.stdout.take().ok_or("engine|")?, child.stderr.take().ok_or("engine|")?);
    live.take(Some(group));
    let words = std::thread::spawn(move || { let mut b = vec![]; let _ = err.read_to_end(&mut b); String::from_utf8_lossy(&b).into_owned() });
    let (send, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || BufReader::new(out).split(b'\n').map_while(Result::ok).take_while(|l| send.send(String::from_utf8_lossy(l).into_owned()).is_ok()).count());
    let mut got = 0;
    loop {
        if live.stop.load(Relaxed) {
            live.kill();
        }
        match lines.recv_timeout(Duration::from_millis(100)) {
            Ok(l) if image => {
                got += (!l.trim().is_empty()) as u32;
                tell(got as f64 / count.max(1) as f64, 0.0);
            }
            Ok(l) => if let Some(v) = l.trim().strip_prefix("MZ|") {
                let v: Vec<_> = v.split('|').collect();
                let n = |i: usize| v.get(i).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0);
                let all = n(1).max(n(2));
                let part = if all > 0.0 { (n(0) / all).min(1.0) } else { 0.0 };
                // Picture and sound come one after the other; the picture is nearly everything.
                let sound = row.1 == "video" && v.get(4) == Some(&"none");
                tell(if sound { 0.92 + part * 0.08 } else if row.1 == "video" { part * 0.92 } else { part }, n(3));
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
    let mut l: Vec<_> = std::fs::read_dir(dir).map_err(|_| "write|")?.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().is_none_or(|e| e != "part" && e != "ytdl")).collect();
    l.sort();
    if image {
        l.retain(|p| media::read(p).is_ok_and(|m| m.kind == "image" || m.kind == "video"));
    }
    // Some of many photos may fail; those that came are kept.
    if l.is_empty() || !ok && !image { Err(why(&said)) } else { Ok(l) }
}
/// Asks both tools to renew themselves. Gives their versions afterwards.
pub fn renew() -> Result<String, String> {
    let no = AtomicBool::new(false);
    let mut bad = None;
    for n in ["yt-dlp", "gallery-dl"] {
        match engines::talk(engines::command(n).args([engines::alone(n), "-U"]), Duration::from_secs(240), &no) {
            Some((true, ..)) => {}
            Some((_, _, e)) => bad = Some(why(&e)),
            None => bad = Some("offline|".into()),
        }
    }
    let v = |n: &str| engines::ask(n, &["--version"], Duration::from_secs(30)).map(|b| String::from_utf8_lossy(&b).trim().to_string()).unwrap_or_default();
    bad.map_or_else(|| Ok(format!("yt-dlp {}, gallery-dl {}", v("yt-dlp"), v("gallery-dl"))), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_addresses_of_the_web() {
        assert_eq!(proper(" www.youtube.com/watch?v=1 ").as_deref(), Some("https://www.youtube.com/watch?v=1"));
        assert!(["--exec calc", "file:///c:/x", "C:\\x.mp4", "ftp://x/y", "", "javascript:1", "http://127.0.0.1/x", "http://169.254.169.254/latest", "http://192.168.1.1/a", "http://10.0.0.1/a", "http://100.64.0.1/a", "http://[::1]/a", "http://[::ffff:127.0.0.1]/a", "http://localhost:8080/x", "http://foo.local/x"].iter().all(|u| proper(u).is_none()));
    }
    /// By hand, over the internet: a free film of the Blender Foundation and a free photo.
    #[test]
    #[ignore]
    fn the_real_sites() {
        let d = tempfile::tempdir().unwrap();
        let no = AtomicBool::new(false);
        let u = "https://www.youtube.com/watch?v=aqz-KE-bpKQ";
        let l = look(d.path(), u, false, &no).unwrap().0;
        assert!(l.len() == 1 && l[0].title.contains("Big Buck Bunny") && l[0].kind == "video" && l[0].duration > 600.0, "{l:?}");
        let p = look(d.path(), "https://commons.wikimedia.org/wiki/File:Fronalpstock_big.jpg", false, &no).unwrap().0;
        assert!(p[0].kind == "image" && p[0].count == 1, "{p:?}");
        assert!(look(d.path(), "https://www.youtube.com/watch?v=xxxxxxxxxxx", false, &no).is_err());
        let last = std::cell::Cell::new(0.0);
        for (f, h, n) in [("mp4_h264", 360, "f"), ("opus", 0, "s")] {
            let dir = d.path().join(n);
            std::fs::create_dir(&dir).unwrap();
            let t = std::time::Instant::now();
            let got = fetch(d.path(), u, false, false, f, h, 1, &dir, &Live::default(), &|a, _| last.set(a)).unwrap();
            let m = media::read(&got[0]).unwrap();
            println!("{f}: {} {} {}x{} {} bytes in {:?}, share {}", m.video, m.audio, m.wide, m.high, m.bytes, t.elapsed(), last.get());
            assert!(m.duration > 600.0 && last.get() > 0.9 && if n == "f" { m.video == "h264" && m.high == 360 } else { m.audio == "opus" && m.kind == "audio" });
        }
    }
    #[test]
    fn more_than_is_taken_is_told() {
        let films = |n: usize| json!({"entries": (0..n).map(|i| json!({"title": "f", "url": format!("https://x/{i}")})).collect::<Vec<_>>()});
        let take = |v: &Value| { let mut l = vec![]; let more = flat(v, "https://x", &mut l); (l.len(), more) };
        assert_eq!([take(&films(FILMS)), take(&films(FILMS + 1))], [(300, false), (300, true)]);
        assert_eq!(take(&json!({"entries": [films(2), films(FILMS + 1)]})), (302, true), "a list in a list");
        let photos = |n: usize| album(&(0..n).map(|i| json!([3, format!("https://i/{i}"), {"extension": if i == 0 { "mp4" } else { "jpg" }}])).collect(), "https://t").map(|(f, more)| (f.count, more)).unwrap();
        assert_eq!([photos(ALBUM), photos(ALBUM + 1)], [(199, false), (199, true)], "only what will be fetched is counted");
    }
    #[test]
    fn troubles_and_kinds() {
        for (s, k) in [("ERROR: [youtube] x: Private video. Sign in if you've been granted access", "login"), ("ERROR: Unsupported URL: https://x", "nolink"), ("ERROR: This video is DRM protected", "drm"), ("ERROR: Unable to download: [Errno 11001] getaddrinfo failed", "offline"), ("ERROR: Video unavailable", "gone"), ("ERROR: HTTP Error 429: Too Many Requests", "many")] {
            assert!(why(s).starts_with(&format!("{k}|")), "{s}: {}", why(s));
        }
        let mut l = vec![];
        flat(&json!({"entries": [{"title": "a  b", "url": "https://x/1", "duration": 5}, null, {"entries": [{"title": "c", "url": "https://x/2"}]}]}), "https://x", &mut l);
        assert_eq!(l.iter().map(|f| (f.title.as_str(), f.url.as_str(), f.kind.as_str())).collect::<Vec<_>>(), [("a b", "https://x/1", "video"), ("c", "https://x/2", "video")]);
        assert_eq!(one(&json!({"title": "s", "formats": [{"vcodec": "none", "acodec": "mp3"}]}), "u").kind, "audio");
        let a = album(&json!([[2, {}], [3, "https://i/1.jpg", {"extension": "jpg", "desc": "Γάτα"}], [3, "https://i/a.mp3", {"extension": "mp3"}], [3, "https://i/2.webp", {"extension": "webp"}]]), "https://t").unwrap().0;
        assert_eq!((a.count, a.title.as_str(), a.kind.as_str()), (2, "Γάτα", "image"));
        assert_eq!(album(&json!([[3, "https://i/1.jpg", {"extension": "jpg", "title": "Photos", "caption": "Merry Christmas"}]]), "u").unwrap().0.title, "Merry Christmas");
        assert!(album(&json!([[-1, {"error": "AuthRequired", "message": "login required"}]]), "u").unwrap_err().starts_with("login"));
    }
}
