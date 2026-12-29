//! What is only half made, written down before it is begun. After a crash or a power cut the next start clears it away: only what is
//! written here, never by looking for names in the user's folders.
use std::{fs, io::{self, Read, Write}, os::windows::fs::OpenOptionsExt, path::{Path, PathBuf}, sync::{LazyLock, atomic::{AtomicU32, Ordering::Relaxed}}};

const NOTES: &str = "halves";
/// This run of MorfZ. Windows gives the numbers of programs again, so the time goes with it.
pub static MARK: LazyLock<String> = LazyLock::new(|| format!("{}-{:x}", std::process::id(), std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_millis())));

/// Held open while the work goes on, so another MorfZ sees that somebody is at it. It goes when the half file has gone.
pub struct Note {
    held: Option<fs::File>,
    at: PathBuf,
    of: PathBuf,
}
impl Drop for Note {
    fn drop(&mut self) {
        self.held = None;
        if gone(&self.of) {
            let _ = fs::remove_file(&self.at);
        }
    }
}
/// Without a note the work goes on all the same; then nothing is cleared away after a crash.
pub fn note(home: &Path, of: &Path) -> Option<Note> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = home.join(NOTES);
    fs::create_dir_all(&dir).ok()?;
    let at = dir.join(format!("{}-{}.json", *MARK, NEXT.fetch_add(1, Relaxed)));
    let text = serde_json::to_vec(of.to_str()?).ok()?;
    let mut f = fs::OpenOptions::new().write(true).create_new(true).share_mode(0).open(&at).ok()?;
    // On the disk before the half file is, or a power cut could leave the one without the other.
    let ok = f.write_all(&text).and_then(|_| f.sync_all()).is_ok();
    let n = Note { held: Some(f), at, of: of.into() };
    ok.then_some(n)
}
/// Not there, on a disk that is.
fn gone(p: &Path) -> bool {
    p.symlink_metadata().is_err_and(|e| e.kind() == io::ErrorKind::NotFound) && p.ancestors().last().is_some_and(Path::exists)
}
/// Clears away what earlier runs left half made. What cannot go now is tried again at the next start.
pub fn tidy(home: &Path) {
    for at in fs::read_dir(home.join(NOTES)).into_iter().flatten().flatten().map(|e| e.path()) {
        // One that is held belongs to a MorfZ that runs.
        let Ok(mut f) = fs::OpenOptions::new().read(true).write(true).share_mode(0).open(&at) else { continue };
        let mut text = vec![];
        if f.read_to_end(&mut text).is_err() {
            continue;
        }
        let half = serde_json::from_slice::<String>(&text).ok().map(PathBuf::from).filter(|p| ours(&at, p));
        let left = half.is_some_and(|p| {
            let _ = if p.symlink_metadata().is_ok_and(|m| m.is_dir()) { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };
            !gone(&p)
        });
        drop(f);
        if !left {
            let _ = fs::remove_file(&at);
        }
    }
}
/// Only a name that the same run of MorfZ gave.
fn ours(at: &Path, half: &Path) -> bool {
    let run = at.file_stem().and_then(|n| n.to_str()).and_then(|n| n.rsplit_once('-')).map(|n| format!("{}-", n.0));
    half.is_absolute() && half.extension().is_some_and(|e| e == "morfz") && run.zip(half.file_name().and_then(|n| n.to_str())).is_some_and(|(r, n)| n.starts_with(&r))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn notes(home: &Path) -> Vec<PathBuf> { fs::read_dir(home.join(NOTES)).into_iter().flatten().flatten().map(|e| e.path()).collect() }
    /// As after a power cut: the note is there and nobody holds it.
    fn left(home: &Path, mark: &str, of: &str) { fs::create_dir_all(home.join(NOTES)).unwrap(); fs::write(home.join(NOTES).join(format!("{mark}-0.json")), serde_json::to_vec(of).unwrap()).unwrap(); }

    #[test]
    fn a_note_lives_as_long_as_the_work() {
        let (h, d) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let half = d.path().join(format!("{}-1-ταινία.morfz", *MARK));
        let n = note(h.path(), &half);
        fs::write(&half, "half").unwrap();
        assert_eq!(notes(h.path()).len(), 1, "written down");
        tidy(h.path());
        assert!(half.exists() && notes(h.path()).len() == 1, "another MorfZ still works on it");
        fs::remove_file(&half).unwrap();
        drop(n);
        assert!(notes(h.path()).is_empty());
    }
    #[test]
    fn what_could_not_go_stays_written_down() {
        let (h, d) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let half = d.path().join(format!("{}-2.morfz", *MARK));
        let n = note(h.path(), &half);
        fs::create_dir(&half).unwrap();
        drop(n);
        assert_eq!(notes(h.path()).len(), 1);
        tidy(h.path());
        assert!(!half.exists() && notes(h.path()).is_empty());
    }
    #[test]
    fn after_a_crash_only_what_was_written_down_goes() {
        let (h, d) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let at = |n: &str| d.path().join(n);
        for f in ["7-a-1-film.morfz", "7-a-9-film.morfz", "mine.morfz", "film.mp4"] { fs::write(at(f), "x").unwrap(); }
        fs::create_dir(at("7-b-2.morfz")).unwrap();
        fs::write(at("7-b-2.morfz").join("film.mkv"), "x").unwrap();
        let p = |n: &str| at(n).to_string_lossy().into_owned();
        left(h.path(), "7-a", &p("7-a-1-film.morfz"));
        left(h.path(), "7-b", &p("7-b-2.morfz"));
        // Notes that say something else than MorfZ would are not believed.
        for (m, of) in [("8-a", p("mine.morfz")), ("8-b", p("film.mp4")), ("8-c", "8-c-1.morfz".into()), ("8-d", String::new())] { left(h.path(), m, &of); }
        fs::write(h.path().join(NOTES).join("9-a-0.json"), "{ha").unwrap();
        tidy(h.path());
        let mut l: Vec<_> = fs::read_dir(d.path()).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        l.sort();
        assert_eq!(l, ["7-a-9-film.morfz", "film.mp4", "mine.morfz"]);
        assert!(notes(h.path()).is_empty(), "{:?}", notes(h.path()));
    }
    #[test]
    fn a_disk_that_is_away_is_waited_for() {
        let h = tempfile::tempdir().unwrap();
        let away = (b'D'..=b'Z').map(|c| format!("{}:\\", c as char)).find(|r| !Path::new(r).exists()).unwrap();
        left(h.path(), "7-a", &format!("{away}x\\7-a-1-film.morfz"));
        tidy(h.path());
        assert_eq!(notes(h.path()).len(), 1);
    }
}
