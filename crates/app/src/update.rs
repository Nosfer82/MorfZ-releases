//! Looks on the app's GitHub page for a newer version, fetches its installer and makes sure it is the real one.
//! Master copy: `E:\projects\apps\shared\update.rs`. The apps hold exact copies; change it there first.
//! It uses only what Windows brings (WinHTTP and BCrypt), so it needs no library but serde_json.
#![allow(dead_code)]
use serde_json::Value;
use std::{ffi::c_void, fs, io::Write, path::{Path, PathBuf}, ptr::{null, null_mut}, sync::atomic::{AtomicBool, Ordering::Relaxed}};

pub struct App {
    /// Such as "Nosfer82/VideoZ-releases".
    pub repo: &'static str,
    /// The installer among the files of a version.
    pub file: &'static str,
    pub version: &'static str,
    /// Tests ask a server on this PC instead of GitHub; nothing outside a test sets this.
    pub test: Option<String>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct New {
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub bytes: u64,
}
const MOST: u64 = 600 << 20;

#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpOpen(agent: *const u16, kind: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> *mut c_void;
    fn WinHttpConnect(s: *mut c_void, host: *const u16, port: u16, zero: u32) -> *mut c_void;
    fn WinHttpOpenRequest(c: *mut c_void, verb: *const u16, path: *const u16, version: *const u16, from: *const u16, types: *const *const u16, flags: u32) -> *mut c_void;
    fn WinHttpSendRequest(r: *mut c_void, heads: *const u16, n: u32, more: *const c_void, m: u32, all: u32, ctx: usize) -> i32;
    fn WinHttpReceiveResponse(r: *mut c_void, zero: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(r: *mut c_void, what: u32, name: *const u16, to: *mut c_void, n: *mut u32, index: *mut u32) -> i32;
    fn WinHttpReadData(r: *mut c_void, to: *mut c_void, n: u32, got: *mut u32) -> i32;
    fn WinHttpSetTimeouts(h: *mut c_void, a: i32, b: i32, c: i32, d: i32) -> i32;
    fn WinHttpCloseHandle(h: *mut c_void) -> i32;
}
#[link(name = "bcrypt")]
unsafe extern "system" {
    fn BCryptOpenAlgorithmProvider(h: *mut *mut c_void, id: *const u16, who: *const u16, flags: u32) -> i32;
    fn BCryptCreateHash(a: *mut c_void, h: *mut *mut c_void, o: *mut u8, n: u32, key: *const u8, k: u32, flags: u32) -> i32;
    fn BCryptHashData(h: *mut c_void, d: *const u8, n: u32, flags: u32) -> i32;
    fn BCryptFinishHash(h: *mut c_void, to: *mut u8, n: u32, flags: u32) -> i32;
    fn BCryptDestroyHash(h: *mut c_void) -> i32;
    fn BCryptCloseAlgorithmProvider(h: *mut c_void, flags: u32) -> i32;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
struct Net(*mut c_void);
impl Net {
    fn new(h: *mut c_void) -> Result<Self, String> {
        if h.is_null() { Err("offline".into()) } else { Ok(Self(h)) }
    }
}
impl Drop for Net {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}
/// Reads an address piece by piece. Windows follows GitHub's redirects itself, but never from https to http.
fn read(url: &str, mut each: impl FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
    let (safe, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(after) = url.strip_prefix("http://127.0.0.1") && (after.starts_with(':') || after.starts_with('/')) {
        (false, &url[7..])
    } else {
        return Err("address".into());
    };
    let (host, path) = rest.split_at(rest.find('/').ok_or("address")?);
    let (name, port) = match host.split_once(':') { Some((n, p)) => (n, p.parse().map_err(|_| "address")?), None => (host, if safe { 443 } else { 80 }) };
    unsafe {
        // 4: the proxy settings of Windows.
        let s = Net::new(WinHttpOpen(wide("app-updater").as_ptr(), 4, null(), null(), 0))?;
        WinHttpSetTimeouts(s.0, 15_000, 15_000, 20_000, 30_000);
        let c = Net::new(WinHttpConnect(s.0, wide(name).as_ptr(), port, 0))?;
        let r = Net::new(WinHttpOpenRequest(c.0, wide("GET").as_ptr(), wide(path).as_ptr(), null(), null(), null(), if safe { 0x0080_0000 } else { 0 }))?;
        let heads = wide("Accept: application/vnd.github+json, application/octet-stream\r\n");
        if WinHttpSendRequest(r.0, heads.as_ptr(), u32::MAX, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(r.0, null_mut()) == 0 {
            return Err("offline".into());
        }
        let (mut code, mut n) = (0u32, 4u32);
        // The status, as a number.
        WinHttpQueryHeaders(r.0, 19 | 0x2000_0000, null(), (&raw mut code).cast(), &mut n, null_mut());
        if code != 200 {
            return Err(format!("http {code}"));
        }
        let mut b = vec![0u8; 64 << 10];
        loop {
            let mut got = 0;
            if WinHttpReadData(r.0, b.as_mut_ptr().cast(), b.len() as u32, &mut got) == 0 {
                return Err("offline".into());
            }
            if got == 0 {
                return Ok(());
            }
            each(&b[..got as usize])?;
        }
    }
}
struct Sum(*mut c_void, *mut c_void, bool);
impl Sum {
    fn new() -> Self {
        let (mut a, mut h) = (null_mut(), null_mut());
        let ok = unsafe {
            BCryptOpenAlgorithmProvider(&mut a, wide("SHA256").as_ptr(), null(), 0) == 0
                && !a.is_null()
                && BCryptCreateHash(a, &mut h, null_mut(), 0, null(), 0, 0) == 0
                && !h.is_null()
        };
        Self(a, h, ok)
    }
    fn add(&mut self, d: &[u8]) {
        if self.2 && !self.1.is_null() && unsafe { BCryptHashData(self.1, d.as_ptr(), d.len() as u32, 0) } != 0 {
            self.2 = false;
        }
    }
    fn end(self) -> Option<String> {
        if !self.2 || self.1.is_null() {
            return None;
        }
        let mut o = [0u8; 32];
        (unsafe { BCryptFinishHash(self.1, o.as_mut_ptr(), 32, 0) } == 0).then(|| o.iter().map(|b| format!("{b:02x}")).collect())
    }
}
impl Drop for Sum {
    fn drop(&mut self) {
        unsafe {
            if !self.1.is_null() {
                BCryptDestroyHash(self.1);
            }
            if !self.0.is_null() {
                BCryptCloseAlgorithmProvider(self.0, 0);
            }
        }
    }
}
/// "1.10.0" is newer than "1.9.3". Anything that is not three plain numbers is never newer.
fn newer(a: &str, b: &str) -> bool {
    let n = |s: &str| { let v: Vec<u32> = s.trim_start_matches('v').split('.').map_while(|x| x.parse().ok()).collect(); (v.len() == 3 && s.split('.').count() == 3).then_some(v) };
    matches!((n(a), n(b)), (Some(a), Some(b)) if a > b)
}
fn from(a: &App, v: &Value) -> Result<Option<New>, String> {
    let tag = v["tag_name"].as_str().ok_or("answer")?;
    if v["draft"] == true || v["prerelease"] == true || !newer(tag, a.version) {
        return Ok(None);
    }
    let f = v["assets"].as_array().and_then(|l| l.iter().find(|x| x["name"] == a.file)).ok_or("nofile")?;
    let url = f["browser_download_url"].as_str().unwrap_or("");
    // Only this app's own page, and only with a sum to check against.
    let own = a.test.as_ref().map_or(format!("https://github.com/{}/releases/download/", a.repo), |t| format!("{t}/"));
    let sum = f["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit())).ok_or("nosum")?;
    let bytes = f["size"].as_u64().filter(|n| (1..=MOST).contains(n)).ok_or("answer")?;
    if !url.starts_with(&own) || url.contains("..") {
        return Err("address".into());
    }
    Ok(Some(New { version: tag.trim_start_matches('v').into(), url: url.into(), sha256: sum.to_lowercase(), bytes }))
}
/// Nothing when this is the newest version.
pub fn look(a: &App) -> Result<Option<New>, String> {
    let mut b = vec![];
    let url = a.test.as_ref().map_or(format!("https://api.github.com/repos/{}/releases/latest", a.repo), |t| format!("{t}/latest"));
    read(&url, |d| { b.extend_from_slice(d); if b.len() > 4 << 20 { Err("answer".into()) } else { Ok(()) } })?;
    from(a, &serde_json::from_slice(&b).map_err(|_| "answer")?)
}
/// Takes away installers of earlier updates. One that still runs is held by Windows and stays until the next time.
pub fn tidy(a: &App) {
    let start = format!("{}-update-", a.file.trim_end_matches(".exe"));
    for e in fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&start)) {
        let _ = fs::remove_dir_all(e.path());
    }
}
/// Fetches the installer into a new folder of its own and gives it only when every byte is right.
pub fn fetch(a: &App, n: &New, stop: &AtomicBool, tell: impl Fn(f64)) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("{}-update-{}", a.file.trim_end_matches(".exe"), std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|_| "disk")?;
    let r = get(n, &dir.join(a.file), stop, tell);
    if r.is_err() {
        let _ = fs::remove_dir_all(&dir);
    }
    r
}
fn get(n: &New, to: &Path, stop: &AtomicBool, tell: impl Fn(f64)) -> Result<PathBuf, String> {
    let (mut f, mut sum, mut at, mut told) = (fs::File::create_new(to).map_err(|_| "disk")?, Sum::new(), 0u64, 0u64);
    read(&n.url, |d| {
        at += d.len() as u64;
        if stop.load(Relaxed) {
            return Err("stopped".into());
        }
        if at > n.bytes {
            return Err("wrong".into());
        }
        sum.add(d);
        f.write_all(d).map_err(|_| "disk".to_string())?;
        if at - told > n.bytes / 200 {
            told = at;
            tell(at as f64 / n.bytes as f64);
        }
        Ok(())
    })?;
    f.sync_all().map_err(|_| "disk")?;
    if at != n.bytes || sum.end().as_deref() != Some(&n.sha256) { Err("wrong".into()) } else { Ok(to.into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{io::{BufRead, BufReader}, net::TcpListener};
    fn app(test: Option<String>) -> App {
        App { repo: "Nosfer82/X-releases", file: "X-Setup.exe", version: "0.9.3", test }
    }
    #[test]
    fn only_higher_numbers_are_newer() {
        assert!(newer("v0.10.0", "0.9.3") && newer("1.0.0", "0.9.3") && newer("0.9.4", "0.9.3"));
        assert!(["0.9.3", "0.9.2", "v0.9", "1.0.0-beta", "", "x.y.z", "1.0.0.0"].iter().all(|v| !newer(v, "0.9.3")));
    }
    #[test]
    fn only_the_own_page_and_only_with_a_sum() {
        let d = format!("sha256:{}", "a".repeat(64));
        let v = |url: &str, digest: &str| from(&app(None), &json!({"tag_name": "v1.0.0", "assets": [{"name": "X-Setup.exe", "browser_download_url": url, "digest": digest, "size": 5}]}));
        assert_eq!(v("https://github.com/Nosfer82/X-releases/releases/download/v1.0.0/X-Setup.exe", &d).unwrap().unwrap().version, "1.0.0");
        for (u, s) in [("https://github.com/Evil/X-releases/releases/download/v1.0.0/X-Setup.exe", d.as_str()), ("https://github.com/Nosfer82/X-releases/releases/download/../../../../Evil/x", &d), ("http://github.com/Nosfer82/X-releases/releases/download/v1/X-Setup.exe", &d), ("https://github.com/Nosfer82/X-releases/releases/download/v1.0.0/X-Setup.exe", ""), ("https://github.com/Nosfer82/X-releases/releases/download/v1.0.0/X-Setup.exe", "sha256:zz")] {
            assert!(v(u, s).is_err(), "{u} {s}");
        }
        assert!(from(&app(None), &json!({"tag_name": "v1.0.0", "assets": []})).is_err() && from(&app(None), &json!({"tag_name": "v1.0.0", "prerelease": true})).unwrap().is_none() && from(&app(None), &json!({"message": "Not Found"})).is_err());
    }
    #[test]
    fn a_wrong_byte_is_noticed() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let h = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        let body: Vec<u8> = (0..300_000u32).map(|i| i as u8).collect();
        let mut s = Sum::new();
        s.add(b"abc");
        assert_eq!(s.end().unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let mut s = Sum::new();
        s.add(&body);
        let sum = s.end().unwrap();
        let latest = json!({"tag_name": "v1.0.0", "assets": [{"name": "X-Setup.exe", "browser_download_url": format!("{h}/good"), "digest": format!("sha256:{sum}"), "size": body.len()}]}).to_string();
        std::thread::spawn(move || for c in l.incoming().flatten() {
            let mut r = BufReader::new(c);
            let (mut first, mut line) = (String::new(), String::new());
            r.read_line(&mut first).unwrap();
            while r.read_line(&mut line).unwrap() > 2 { line.clear(); }
            let b = match first.split(' ').nth(1).unwrap() { "/latest" => latest.clone().into_bytes(), "/good" => body.clone(), "/bad" => { let mut b = body.clone(); b[200_000] ^= 1; b } "/long" => [&body[..], b"x"].concat(), _ => body[..1000].to_vec() };
            let _ = r.get_mut().write_all(&[format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len()).as_bytes(), &b].concat());
        });
        let a = app(Some(h.clone()));
        let n = look(&a).unwrap().unwrap();
        let go = AtomicBool::new(false);
        let p = fetch(&a, &n, &go, |_| ()).unwrap();
        assert_eq!((fs::metadata(&p).unwrap().len(), p.file_name().unwrap().to_str().unwrap()), (300_000, "X-Setup.exe"));
        for bad in ["bad", "long", "short"] {
            assert_eq!(fetch(&a, &New { url: format!("{h}/{bad}"), ..n.clone() }, &go, |_| ()), Err("wrong".into()), "{bad}");
        }
        assert!(!p.exists(), "nothing wrong is left lying about");
        assert_eq!(fetch(&a, &n, &AtomicBool::new(true), |_| ()), Err("stopped".into()));
        assert_eq!(look(&App { version: "1.0.0", ..app(Some(h)) }), Ok(None));
    }
    #[test]
    fn refuses_loopback_prefix_spoof() {
        assert_eq!(read("http://127.0.0.1.evil.com/latest", |_| Ok(())), Err("address".into()));
        assert_eq!(read("http://127.0.0.1evil/latest", |_| Ok(())), Err("address".into()));
    }
    /// By hand: asks the real GitHub.
    #[test]
    #[ignore]
    fn the_real_page() {
        let a = App { repo: "Nosfer82/VideoZ-releases", file: "VideoZ-Setup.exe", version: "0.0.1", test: None };
        let n = look(&a).unwrap().unwrap();
        println!("{n:?}");
        let p = fetch(&a, &n, &AtomicBool::new(false), |_| ()).unwrap();
        assert_eq!(fs::metadata(&p).unwrap().len(), n.bytes);
        fs::remove_dir_all(p.parent().unwrap()).unwrap();
    }
}
