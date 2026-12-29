//! Signing in on the sites themselves. The user types into the site's own page; MorfZ never sees a password.
//! Only the cookies of that site are kept, locked by Windows to this user on this PC.
use crate::halves;
use std::{fs, path::{Path, PathBuf}, sync::atomic::{AtomicU32, Ordering::Relaxed}};
use tauri::webview::Cookie;
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData}};

pub struct Site {
    pub id: &'static str,
    /// Where its sign-in begins.
    pub start: &'static str,
    /// The cookies of this address are kept, and no others.
    pub domain: &'static str,
    /// Is there only for somebody who is signed in.
    pub proof: &'static str,
    hosts: &'static [&'static str],
}
pub const SITES: [Site; 4] = [
    Site { id: "youtube", start: "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fwww.youtube.com%2F", domain: "youtube.com", proof: "LOGIN_INFO", hosts: &["youtube.com", "youtu.be"] },
    Site { id: "facebook", start: "https://www.facebook.com/login", domain: "facebook.com", proof: "c_user", hosts: &["facebook.com", "fb.watch", "fb.com"] },
    Site { id: "tiktok", start: "https://www.tiktok.com/login", domain: "tiktok.com", proof: "sessionid", hosts: &["tiktok.com"] },
    Site { id: "instagram", start: "https://www.instagram.com/accounts/login/", domain: "instagram.com", proof: "sessionid", hosts: &["instagram.com"] },
];
fn under(host: &str, domain: &str) -> bool {
    host == domain || host.strip_suffix(domain).is_some_and(|h| h.ends_with('.'))
}
pub fn site(id: &str) -> Option<&'static Site> {
    SITES.iter().find(|s| s.id == id)
}
pub fn site_of(url: &str) -> Option<&'static Site> {
    let u = tauri::Url::parse(url).ok()?;
    let host = u.host_str()?.to_lowercase();
    SITES.iter().find(|s| s.hosts.iter().any(|h| under(&host, h)))
}
fn change(data: &[u8], lock: bool) -> Option<Vec<u8>> {
    unsafe {
        let i = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() };
        let mut o: CRYPT_INTEGER_BLOB = std::mem::zeroed();
        let ok = if lock { CryptProtectData(&i, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut o) } else { CryptUnprotectData(&i, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut o) };
        if ok == 0 || o.pbData.is_null() {
            return None;
        }
        let v = std::slice::from_raw_parts(o.pbData, o.cbData as usize).to_vec();
        LocalFree(o.pbData.cast());
        Some(v)
    }
}
fn place(home: &Path, id: &str) -> PathBuf {
    home.join("accounts").join(format!("{id}.bin"))
}
pub fn signed(home: &Path) -> Vec<&'static str> {
    SITES.iter().filter(|s| place(home, s.id).metadata().is_ok_and(|m| m.is_file() && m.len() > 0)).map(|s| s.id).collect()
}
pub fn forget(home: &Path, id: &str) -> Result<(), String> {
    let p = place(home, site(id).ok_or("site")?.id);
    if p.exists() { fs::remove_file(p).map_err(|e| e.to_string()) } else { Ok(()) }
}
/// Cookies in the old Netscape form that the download tools read.
pub fn text(s: &Site, l: &[Cookie]) -> String {
    l.iter().filter_map(|c| {
        let d = c.domain()?.trim_start_matches('.');
        let clean = |t: &str| !t.contains(['\t', '\n', '\r']);
        (under(d, s.domain) && clean(c.name()) && clean(c.value())).then(|| format!("{}.{d}\tTRUE\t{}\t{}\t{}\t{}\t{}\n", if c.http_only() == Some(true) { "#HttpOnly_" } else { "" }, c.path().unwrap_or("/"), if c.secure() == Some(true) { "TRUE" } else { "FALSE" }, c.expires_datetime().map_or(0, |t| t.unix_timestamp().max(0)), c.name(), c.value()))
    }).collect()
}
/// Is somebody signed in with these?
fn proves(s: &Site, t: &str) -> bool {
    t.lines().any(|l| { let v: Vec<_> = l.split('\t').collect(); v.len() == 7 && v[5] == s.proof && !v[6].trim().is_empty() })
}
/// "notsigned" when nobody is, "lock" when Windows could not lock them; then the ones from before stay as they are.
pub fn keep(home: &Path, s: &Site, t: &str) -> Result<(), String> {
    keep_with(home, s, t, |d| change(d, true))
}
fn keep_with(home: &Path, s: &Site, t: &str, lock: impl Fn(&[u8]) -> Option<Vec<u8>>) -> Result<(), String> {
    // Of a file from outside only this site's lines are taken.
    let own: String = t.lines().filter(|l| { let v: Vec<_> = l.split('\t').collect(); v.len() == 7 && under(v[0].trim_start_matches("#HttpOnly_").trim_start_matches('.'), s.domain) }).map(|l| l.trim_end_matches('\r').to_string() + "\n").collect();
    if !proves(s, &own) {
        return Err("notsigned".into());
    }
    let locked = lock(own.as_bytes()).filter(|b| !b.is_empty()).ok_or("lock")?;
    static N: AtomicU32 = AtomicU32::new(0);
    let (to, new) = (place(home, s.id), place(home, &format!("{}-{}-{}", s.id, *halves::MARK, N.fetch_add(1, Relaxed))));
    // Whole beside the old one first, so that a power cut cannot leave half of one.
    let r = fs::create_dir_all(to.parent().unwrap()).and_then(|_| fs::write(&new, locked)).and_then(|_| fs::rename(&new, to));
    r.map_err(|_| { let _ = fs::remove_file(new); "lock".into() })
}
/// The cookies as a file for one run of a tool; gone right after it.
pub struct Lent {
    pub path: PathBuf,
    home: PathBuf,
    site: &'static Site,
    /// Written down like a half file: they are not locked, and a crash must not leave them.
    _note: Option<halves::Note>,
}
pub fn lend(home: &Path, url: &str) -> Option<Lent> {
    static N: AtomicU32 = AtomicU32::new(0);
    let site = site_of(url)?;
    let t = change(&fs::read(place(home, site.id)).ok()?, false)?;
    let dir = std::env::temp_dir().join(format!("MorfZ-{}", std::process::id()));
    let path = dir.join(format!("{}-c{}.morfz", *halves::MARK, N.fetch_add(1, Relaxed)));
    fs::create_dir_all(&dir).ok()?;
    let lent = Lent { _note: halves::note(home, &path), path, home: home.into(), site };
    fs::write(&lent.path, [b"# Netscape HTTP Cookie File\n", &t[..]].concat()).ok()?;
    Some(lent)
}
impl Drop for Lent {
    fn drop(&mut self) {
        // Sites change them now and then; the newest ones are kept, unless the user has signed out meanwhile.
        if let Ok(t) = fs::read_to_string(&self.path) && place(&self.home, self.site.id).is_file() {
            let _ = keep(&self.home, self.site, &t);
        }
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_this_site_and_locked() {
        let d = tempfile::tempdir().unwrap();
        let (y, h) = (site("youtube").unwrap(), d.path());
        let c = |n: &str, dom: &str| Cookie::build((n.to_string(), "secret-1".to_string())).domain(dom.to_string()).path("/").secure(true).http_only(true).build();
        let t = text(y, &[c("LOGIN_INFO", ".youtube.com"), c("SID", ".google.com"), c("X", "notyoutube.com")]);
        assert_eq!(t, "#HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t0\tLOGIN_INFO\tsecret-1\n");
        assert!(keep(h, y, "").is_err() && signed(h).is_empty(), "nobody is signed in without the proof");
        keep(h, y, &(t.clone() + ".google.com\tTRUE\t/\tTRUE\t0\tSID\tsecret-2\n")).unwrap();
        assert_eq!(signed(h), ["youtube"]);
        assert!(!fs::read(place(h, "youtube")).unwrap().windows(6).any(|w| w == b"secret"));
        let path = { let l = lend(h, "https://youtu.be/x").unwrap(); let s = fs::read_to_string(&l.path).unwrap(); assert!(s.contains("secret-1") && !s.contains("secret-2")); l.path.clone() };
        assert!(!path.exists() && lend(h, "https://example.com/").is_none());
        let l = lend(h, "https://www.youtube.com/watch?v=1").unwrap();
        forget(h, "youtube").unwrap();
        drop(l);
        assert!(signed(h).is_empty(), "signing out counts, also in the middle of a download");
    }
    #[test]
    fn addresses_of_the_sites() {
        for (u, s) in [("https://m.youtube.com/watch?v=1", Some("youtube")), ("https://vm.tiktok.com/x/", Some("tiktok")), ("https://fb.watch/x", Some("facebook")), ("https://evilyoutube.com/", None), ("https://youtube.com.evil.org/", None), ("file:///c:/x", None)] {
            assert_eq!(site_of(u).map(|s| s.id), s, "{u}");
        }
    }
    #[test]
    fn a_lock_that_fails_changes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let (y, h) = (site("youtube").unwrap(), d.path());
        let t = |v: &str| format!(".youtube.com\tTRUE\t/\tTRUE\t0\tLOGIN_INFO\t{v}\n");
        assert_eq!(keep_with(h, y, &t("first"), |_| None), Err("lock".into()));
        assert!(signed(h).is_empty(), "no empty file that looks like somebody");
        keep(h, y, &t("first")).unwrap();
        let was = fs::read(place(h, "youtube")).unwrap();
        for bad in [None, Some(vec![])] {
            assert_eq!(keep_with(h, y, &t("second"), |_| bad.clone()), Err("lock".into()));
        }
        assert_eq!(fs::read(place(h, "youtube")).unwrap(), was);
        assert_eq!(fs::read_dir(h.join("accounts")).unwrap().count(), 1, "nothing half stays");
        fs::write(place(h, "tiktok"), "").unwrap();
        assert_eq!(signed(h), ["youtube"], "an empty one of an older version counts for nobody");
    }
    #[test]
    fn unlocked_cookies_do_not_outlive_a_crash() {
        let d = tempfile::tempdir().unwrap();
        let h = d.path();
        keep(h, site("youtube").unwrap(), ".youtube.com\tTRUE\t/\tTRUE\t0\tLOGIN_INFO\tsecret\n").unwrap();
        let l = lend(h, "https://youtu.be/x").unwrap();
        halves::tidy(h);
        assert!(l.path.exists(), "in use, also seen from another MorfZ");
        // As after a power cut: the file and its note are there, and nobody holds the note.
        let (path, note) = (l.path.clone(), fs::read_dir(h.join("halves")).unwrap().flatten().next().unwrap().path());
        drop(l);
        assert!(!path.exists() && !note.exists());
        fs::write(&path, "secret").unwrap();
        fs::write(&note, serde_json::to_vec(path.to_str().unwrap()).unwrap()).unwrap();
        halves::tidy(h);
        assert!(!path.exists() && !note.exists());
    }
}
