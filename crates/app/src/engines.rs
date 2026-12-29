//! The programs that do the work. They run on their own, so a broken file can end one of them but never MorfZ.
use std::{ffi::OsStr, io::Read, os::windows::{io::AsRawHandle, process::CommandExt}, path::{Path, PathBuf}, process::{Child, Command, Stdio}, sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}}, time::{Duration, Instant}};
use windows_sys::Win32::{Foundation::{CloseHandle, HANDLE}, System::{JobObjects::*, Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenProcess, PROCESS_SUSPEND_RESUME}}};

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtSuspendProcess(h: HANDLE) -> i32;
    fn NtResumeProcess(h: HANDLE) -> i32;
}
/// Beside the program, or where a test says.
pub fn dir() -> PathBuf {
    std::env::var_os("MORFZ_ENGINES").map(PathBuf::from).unwrap_or_else(|| std::env::current_exe().unwrap_or_default().with_file_name("engines"))
}
pub fn file(name: &str) -> PathBuf {
    lies(&dir(), name)
}
fn lies(dir: &Path, name: &str) -> PathBuf {
    if name == "yt-dlp" { dir.join("yt-dlp").join("yt-dlp.exe") } else { dir.join(format!("{name}.exe")) }
}
/// Below the user's own work, and without a black window.
pub fn command(name: &str) -> Command {
    program(&file(name))
}
fn program(at: &Path) -> Command {
    let mut c = Command::new(at);
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8").env("MAGICK_CONFIGURE_PATH", dir());
    c
}
/// A program and all that it starts itself. When this goes, or MorfZ ends in any way, they end too.
pub struct Group(isize);
impl Group {
    pub fn kill(&self) {
        unsafe { TerminateJobObject(self.0 as HANDLE, 1) };
    }
    /// Stops them where they are, or lets them go on.
    pub fn hold(&self, on: bool) {
        unsafe {
            // A count, a second count, and room for the numbers.
            let mut b = [0usize; 257];
            if QueryInformationJobObject(self.0 as HANDLE, JobObjectBasicProcessIdList, b.as_mut_ptr().cast(), size_of_val(&b) as u32, std::ptr::null_mut()) == 0 {
                return;
            }
            let n = (b[0] >> 32).min(256);
            for id in &b[1..=n] {
                let h = OpenProcess(PROCESS_SUSPEND_RESUME, 0, *id as u32);
                if !h.is_null() {
                    if on { NtSuspendProcess(h) } else { NtResumeProcess(h) };
                    CloseHandle(h);
                }
            }
        }
    }
}
impl Drop for Group {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0 as HANDLE) };
    }
}
pub fn start(c: &mut Command) -> std::io::Result<(Child, Arc<Group>)> {
    // It waits until it is in the group, so nothing it starts can be outside.
    let child = c.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS | CREATE_SUSPENDED).spawn()?;
    unsafe {
        let j = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        let mut i: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(j, JobObjectExtendedLimitInformation, (&raw const i).cast(), size_of_val(&i) as u32);
        let h = child.as_raw_handle() as HANDLE;
        AssignProcessToJobObject(j, h);
        NtResumeProcess(h);
        Ok((child, Arc::new(Group(j as isize))))
    }
}
/// Runs to the end: whether it went well, what it said, and what it complained about. Nothing when it did not start, was stopped or took too long.
pub fn talk(c: &mut Command, most: Duration, stop: &AtomicBool) -> Option<(bool, Vec<u8>, String)> {
    talk_held(c, most, stop, &|| false, |_| ())
}
/// The same for work that can be paused: `give` hears the engine when it begins, and nothing when it has ended. The time of a pause does not count.
pub fn talk_held(c: &mut Command, most: Duration, stop: &AtomicBool, held: &dyn Fn() -> bool, give: impl Fn(Option<Arc<Group>>)) -> Option<(bool, Vec<u8>, String)> {
    let (mut child, group) = start(c).ok()?;
    give(Some(group.clone()));
    let r = hear(&mut child, &group, most, stop, held);
    give(None);
    r
}
fn hear(child: &mut Child, group: &Group, most: Duration, stop: &AtomicBool, held: &dyn Fn() -> bool) -> Option<(bool, Vec<u8>, String)> {
    let all = |mut r: Box<dyn Read + Send>| std::thread::spawn(move || {
        let mut b = vec![];
        let _ = r.read_to_end(&mut b);
        b
    });
    let (out, err) = (all(Box::new(child.stdout.take()?)), all(Box::new(child.stderr.take()?)));
    let mut left = most;
    loop {
        let since = Instant::now();
        match child.try_wait().ok()? {
            Some(s) => return Some((s.success(), out.join().ok()?, String::from_utf8_lossy(&err.join().ok()?).into_owned())),
            None if left.is_zero() || stop.load(Relaxed) => {
                group.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(10)),
        }
        if !held() {
            left = left.saturating_sub(since.elapsed());
        }
    }
}
/// How a download tool is told not to mind settings that lie elsewhere on the PC.
pub fn alone(name: &str) -> &'static str {
    if name == "yt-dlp" { "--ignore-config" } else { "--config-ignore" }
}
/// Which version of a download tool lies in a folder of engines. Nothing when it cannot say so in plain numbers.
pub fn version(dir: &Path, name: &str) -> Option<Vec<u64>> {
    let (_, out, _) = talk(program(&lies(dir, name)).args([alone(name), "--version"]), Duration::from_secs(30), &AtomicBool::new(false)).filter(|r| r.0)?;
    numbers(&String::from_utf8_lossy(&out))
}
fn numbers(s: &str) -> Option<Vec<u64>> {
    s.trim().split('.').map(|n| n.parse().ok()).collect::<Option<Vec<_>>>().filter(|l| l.len() > 1)
}
pub fn ask<S: AsRef<OsStr>>(name: &str, args: &[S], most: Duration) -> Option<Vec<u8>> {
    talk(command(name).args(args), most, &AtomicBool::new(false)).filter(|r| r.0).map(|r| r.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_in_numbers() {
        assert_eq!([numbers("2026.12.12\r\n"), numbers("1.32.23"), numbers("2026.12.12.232805")], [Some(vec![2026, 12, 12]), Some(vec![1, 32, 23]), Some(vec![2026, 12, 12, 232805])]);
        assert!(["", "1.33.0-dev", "usage: x", "7", "1..2"].iter().all(|s| numbers(s).is_none()));
        let d = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../engines"));
        assert!(["yt-dlp", "gallery-dl"].iter().all(|n| version(d, n).is_some()) && version(d, "nobody").is_none());
    }
    #[test]
    fn children_of_children_end_too() {
        let mut c = Command::new("cmd");
        c.args(["/c", "ping -n 30 127.0.0.1 >nul & rem"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let (mut child, g) = start(&mut c).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        g.hold(true);
        g.hold(false);
        let t = Instant::now();
        g.kill();
        child.wait().unwrap();
        // The pipe closes only when the inner program is gone as well.
        child.stdout.take().unwrap().read_to_end(&mut vec![]).unwrap();
        assert!(t.elapsed() < Duration::from_secs(5));
    }
    #[test]
    fn a_pause_does_not_use_up_the_time() {
        let ping = || { let mut c = Command::new("ping"); c.args(["-n", "3", "127.0.0.1"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()); c };
        let (no, most) = (AtomicBool::new(false), Duration::from_millis(500));
        assert!(talk_held(&mut ping(), most, &no, &|| true, |_| ()).is_some_and(|r| r.0));
        assert!(talk(&mut ping(), most, &no).is_none());
    }
}
