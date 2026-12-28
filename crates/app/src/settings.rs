//! What MorfZ remembers. The window decides what is in it; here it is only kept safe.
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}};

/// Beside the program when a file named "portable" lies there, otherwise in the user's own folder.
pub fn home() -> PathBuf {
    if let Some(d) = std::env::var_os("MORFZ_DATA") {
        return d.into();
    }
    let beside = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    match beside.filter(|d| d.join("portable").is_file()) {
        Some(d) => d.join("data"),
        None => std::env::var_os("APPDATA").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(std::env::temp_dir).join("MorfZ"),
    }
}
/// A missing or broken file is an empty one, never a refusal to start.
pub fn load(home: &Path, name: &str) -> Value {
    fs::read(home.join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).filter(Value::is_object).unwrap_or(json!({}))
}
/// Writes a new file first, so that a power cut cannot leave half of one.
pub fn save(home: &Path, name: &str, v: &Value) -> Result<(), String> {
    let (to, new) = (home.join(name), home.join(format!("{name}.new")));
    fs::create_dir_all(home).and_then(|_| fs::write(&new, serde_json::to_vec_pretty(v).unwrap_or_default())).and_then(|_| fs::rename(new, to)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn broken_settings_do_not_matter() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(load(d.path(), "s.json"), json!({}));
        for bad in [&b"{\"a\":"[..], b"", b"[1]", b"\xff\xfe"] {
            fs::write(d.path().join("s.json"), bad).unwrap();
            assert_eq!(load(d.path(), "s.json"), json!({}));
        }
        save(d.path(), "s.json", &json!({"θ": 1})).unwrap();
        assert_eq!(load(d.path(), "s.json")["θ"], 1);
    }
}
