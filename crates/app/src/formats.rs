//! How each format is made. What speaks for and against it is told in `ui/formats.js`, under the same names.
use crate::{engines, media::{AudioTrack, Media}};
use serde::{Deserialize, Serialize};
use std::{fs, io::Read, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}}, time::Duration};

const WIN1253: [char; 128] = [
    '\u{20AC}', '\u{FFFD}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{FFFD}', '\u{2030}', '\u{FFFD}', '\u{2039}', '\u{FFFD}', '\u{FFFD}', '\u{FFFD}', '\u{FFFD}',
    '\u{FFFD}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{FFFD}', '\u{2122}', '\u{FFFD}', '\u{203A}', '\u{FFFD}', '\u{FFFD}', '\u{FFFD}', '\u{FFFD}',
    '\u{00A0}', '\u{0385}', '\u{0386}', '\u{00A3}', '\u{00A4}', '\u{00A5}', '\u{00A6}', '\u{00A7}', '\u{00A8}', '\u{00A9}', '\u{FFFD}', '\u{00AB}', '\u{00AC}', '\u{00AD}', '\u{00AE}', '\u{2015}',
    '\u{00B0}', '\u{00B1}', '\u{00B2}', '\u{00B3}', '\u{0384}', '\u{00B5}', '\u{00B6}', '\u{00B7}', '\u{0388}', '\u{0389}', '\u{038A}', '\u{00BB}', '\u{038C}', '\u{00BD}', '\u{038E}', '\u{038F}',
    '\u{0390}', '\u{0391}', '\u{0392}', '\u{0393}', '\u{0394}', '\u{0395}', '\u{0396}', '\u{0397}', '\u{0398}', '\u{0399}', '\u{039A}', '\u{039B}', '\u{039C}', '\u{039D}', '\u{039E}', '\u{039F}',
    '\u{03A0}', '\u{03A1}', '\u{FFFD}', '\u{03A3}', '\u{03A4}', '\u{03A5}', '\u{03A6}', '\u{03A7}', '\u{03A8}', '\u{03A9}', '\u{03AA}', '\u{03AB}', '\u{03AC}', '\u{03AD}', '\u{03AE}', '\u{03AF}',
    '\u{03B0}', '\u{03B1}', '\u{03B2}', '\u{03B3}', '\u{03B4}', '\u{03B5}', '\u{03B6}', '\u{03B7}', '\u{03B8}', '\u{03B9}', '\u{03BA}', '\u{03BB}', '\u{03BC}', '\u{03BD}', '\u{03BE}', '\u{03BF}',
    '\u{03C0}', '\u{03C1}', '\u{03C2}', '\u{03C3}', '\u{03C4}', '\u{03C5}', '\u{03C6}', '\u{03C7}', '\u{03C8}', '\u{03C9}', '\u{03CA}', '\u{03CB}', '\u{03CC}', '\u{03CD}', '\u{03CE}', '\u{FFFD}',
];

fn de_u32_lossy<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Num { U(u64), I(i64), F(f64) }
    Ok(match Num::deserialize(d)? {
        Num::U(x) => x.min(u32::MAX as u64) as u32,
        Num::I(x) => x.max(0).min(u32::MAX as i64) as u32,
        Num::F(x) if x.is_finite() => x.round().clamp(0.0, u32::MAX as f64) as u32,
        Num::F(_) => 0,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Device { Cpu, Nvidia, Intel, Amd }
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioTrackOpt {
    pub index: u32,
    pub passthrough: bool,
    pub mixdown: String,
    pub gain_db: f64,
    pub drc: bool,
    pub loudnorm: bool,
}
impl AudioTrackOpt {
    /// Something is done to it, so it cannot be copied.
    fn changes(&self) -> bool {
        !self.mixdown.is_empty() || self.gain_db.abs() > 0.05 || self.drc || self.loudnorm
    }
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub start: Option<f64>,
    pub end: Option<f64>,
    pub crop_mode: String,
    #[serde(deserialize_with = "de_u32_lossy")]
    pub crop_top: u32,
    #[serde(deserialize_with = "de_u32_lossy")]
    pub crop_bottom: u32,
    #[serde(deserialize_with = "de_u32_lossy")]
    pub crop_left: u32,
    #[serde(deserialize_with = "de_u32_lossy")]
    pub crop_right: u32,
    pub rotate: u16,
    pub flip_h: bool,
    pub flip_v: bool,
    #[serde(deserialize_with = "de_u32_lossy")]
    pub pad_top: u32,
    #[serde(deserialize_with = "de_u32_lossy")]
    pub pad_bottom: u32,
    #[serde(deserialize_with = "de_u32_lossy")]
    pub pad_left: u32,
    #[serde(deserialize_with = "de_u32_lossy")]
    pub pad_right: u32,
    pub pad_color: String,
    pub deinterlace: String,
    pub detelecine: bool,
    pub denoise: String,
    pub sharpen: String,
    pub deblock: String,
    pub grayscale: bool,
    pub fps: f64,
    pub hdr_to_sdr: bool,
    pub strip_metadata: bool,
    pub mute: bool,
    pub audio_tracks: Option<Vec<AudioTrackOpt>>,
    pub audio_passthrough: bool,
    pub audio_mixdown: String,
    pub audio_gain_db: f64,
    pub audio_drc: bool,
    pub audio_loudnorm: bool,
    /// Without a list of its own: only one sound stays, "lang:en" or "pos:2"; a film that has none like it keeps all.
    pub sound_keep: String,
    pub no_subs: bool,
    pub sub_tracks: Option<Vec<u32>>,
    pub sub_default: Option<u32>,
    pub sub_ext: Option<String>,
    pub sub_burn: bool,
    pub sub_burn_track: Option<u32>,
    /// With a subtitle from outside, those in the film are left out.
    pub sub_only: bool,
}
impl Options {
    /// Which sounds are taken, at most so many, and what is done to each. Without a list of its own a file takes all of them alike.
    fn sounds(&self, m: &Media, cap: usize) -> Vec<AudioTrackOpt> {
        let one = keep_one(&m.audio_tracks, &self.sound_keep);
        match &self.audio_tracks {
            Some(l) => l.iter().filter(|t| m.sounds.contains(&t.index)).take(cap).cloned().collect(),
            None => m.sounds.iter().filter(|i| one.is_none_or(|o| o == **i)).take(cap).map(|&index| AudioTrackOpt { index, passthrough: self.audio_passthrough, mixdown: self.audio_mixdown.clone(), gain_db: self.audio_gain_db, drc: self.audio_drc, loudnorm: self.audio_loudnorm }).collect(),
        }
    }
    fn outside(&self) -> Option<&str> {
        self.sub_ext.as_deref().filter(|x| !x.is_empty())
    }
    /// Does this subtitle of the film itself go along?
    fn keeps(&self, index: u32) -> bool {
        !self.no_subs && !(self.sub_only && self.outside().is_some()) && self.sub_tracks.as_ref().is_none_or(|l| l.contains(&index))
    }
    pub fn has_video_fx(&self) -> bool {
        self.crop_mode == "auto"
            || (self.crop_mode == "manual" && self.crop_top + self.crop_bottom + self.crop_left + self.crop_right > 0)
            || matches!(self.rotate, 90 | 180 | 270)
            || self.flip_h
            || self.flip_v
            || self.pad_top + self.pad_bottom + self.pad_left + self.pad_right > 0
            || self.detelecine
            || !self.denoise.is_empty()
            || !self.sharpen.is_empty()
            || !self.deblock.is_empty()
            || self.grayscale
            || (self.fps.is_finite() && (1.0..=240.0).contains(&self.fps))
            || self.hdr_to_sdr
            || self.deinterlace == "on"
            || (!self.no_subs && self.sub_burn)
    }
}
/// 0 small, 1 good, 2 best.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Wish {
    pub quality: usize,
    /// Never higher than this; 0 leaves it.
    pub height: u32,
    /// The processor may take its time for a smaller file.
    pub slow: bool,
    /// Pictures: the longest side at most; 0 leaves it.
    pub side: u32,
    /// What already is in the wanted form is taken as it is. For what comes from a link; a file of the user's own is made anew.
    pub same: bool,
    pub opts: Options,
}
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub input_args: Vec<String>,
    pub extra_inputs: Vec<(Vec<String>, PathBuf)>,
    pub output_args: Vec<String>,
    pub expected_duration: f64,
}
/// Name, "video", "audio" or "image", ending, the engine's name for the container, picture, sound.
type Row = (&'static str, &'static str, &'static str, &'static str, &'static str, &'static str);
pub const ALL: [Row; 46] = [
    ("mp4_h264", "video", "mp4", "mp4", "h264", "aac"), ("mp4_hevc", "video", "mp4", "mp4", "hevc", "aac"), ("mp4_av1", "video", "mp4", "mp4", "av1", "aac"),
    ("mkv_h264", "video", "mkv", "matroska", "h264", "aac"), ("mkv_hevc", "video", "mkv", "matroska", "hevc", "opus"), ("mkv_av1", "video", "mkv", "matroska", "av1", "opus"), ("mkv_vvc", "video", "mkv", "matroska", "vvc", "opus"),
    ("webm_vp9", "video", "webm", "webm", "vp9", "opus"), ("webm_av1", "video", "webm", "webm", "av1", "opus"),
    ("mov_prores", "video", "mov", "mov", "prores", "pcm"), ("mov_dnxhr", "video", "mov", "mov", "dnxhr", "pcm"), ("mov_apv", "video", "mov", "mov", "apv", "pcm"),
    ("avi_xvid", "video", "avi", "avi", "xvid", "mp3"), ("mpg", "video", "mpg", "vob", "mpeg2", "ac3"), ("wmv", "video", "wmv", "asf", "wmv", "wma"), ("mkv_ffv1", "video", "mkv", "matroska", "ffv1", "flac"), ("gif", "video", "gif", "gif", "gif", ""), ("copy", "video", "", "", "copy", "copy"),
    ("mp3", "audio", "mp3", "mp3", "", "mp3"), ("m4a", "audio", "m4a", "ipod", "", "aac"), ("opus", "audio", "opus", "opus", "", "opus"), ("ogg", "audio", "ogg", "ogg", "", "vorbis"), ("flac", "audio", "flac", "flac", "", "flac"), ("alac", "audio", "m4a", "ipod", "", "alac"),
    ("wav", "audio", "wav", "wav", "", "pcm"), ("aiff", "audio", "aiff", "aiff", "", "pcm_be"), ("ac3", "audio", "ac3", "ac3", "", "ac3"), ("wma", "audio", "wma", "asf", "", "wma"), ("amr", "audio", "amr", "amr", "", "amr"), ("wv", "audio", "wv", "wv", "", "wavpack"),
    ("jpg", "image", "jpg", "jpeg", "jpeg", ""), ("png", "image", "png", "png", "png", ""), ("webp", "image", "webp", "webp", "webp", ""), ("avif", "image", "avif", "avif", "avif", ""), ("jxl", "image", "jxl", "jxl", "jxl", ""), ("tiff", "image", "tif", "tiff", "tiff", ""), ("bmp", "image", "bmp", "bmp", "bmp", ""), ("still_gif", "image", "gif", "gif", "gif", ""),
    ("ico", "image", "ico", "ico", "ico", ""), ("pdf", "image", "pdf", "pdf", "pdf", ""), ("psd", "image", "psd", "psd", "psd", ""), ("tga", "image", "tga", "tga", "tga", ""), ("exr", "image", "exr", "exr", "exr", ""), ("jp2", "image", "jp2", "jp2", "jp2", ""), ("qoi", "image", "qoi", "qoi", "qoi", ""), ("dds", "image", "dds", "dds", "dds", ""),
];
pub fn row(id: &str) -> Option<&'static Row> {
    ALL.iter().find(|r| r.0 == id)
}
/// The codecs that a card may take over.
pub const HARD: [&str; 3] = ["h264", "hevc", "av1"];

fn s(l: &[&str]) -> Vec<String> {
    l.iter().map(|x| x.to_string()).collect()
}
/// The engine's words for one codec on one device. The levels were measured on 28 December 2026 with VMAF on a real 1080p film,
/// so that each step looks alike on every device: about 90, 94 and 97. AMD is set by its makers' advice only; there was no card to try.
pub fn picture(codec: &str, d: Device, q: usize, deep: bool, slow: bool) -> Vec<String> {
    let n = |a: [u32; 3]| a[q.min(2)].to_string();
    let ten = |hard: bool| if !deep { if hard { "nv12" } else { "yuv420p" } } else if hard { "p010le" } else { "yuv420p10le" };
    let name = match d { Device::Nvidia => "nvenc", Device::Intel => "qsv", Device::Amd => "amf", Device::Cpu => "" };
    if d != Device::Cpu && HARD.contains(&codec) {
        let level = match (codec, d) { ("h264", Device::Nvidia) => n([35, 29, 23]), ("h264", _) => n([32, 25, 19]), ("hevc", Device::Nvidia) => n([33, 27, 21]), ("hevc", _) => n([33, 28, 22]), _ => n([40, 32, 25]) };
        let mut v = s(&["-c:v", &format!("{codec}_{name}")]);
        v.extend(match d {
            Device::Nvidia => s(&["-preset", "p5", "-rc", "vbr", "-cq", &level, "-b:v", "0"]),
            Device::Intel => s(&["-preset", "medium", "-global_quality", &level]),
            _ => s(&["-quality", "balanced", "-rc", "cqp", "-qp_i", &level, "-qp_p", &level]),
        });
        v.extend(s(&["-pix_fmt", if codec == "h264" { "nv12" } else { ten(true) }]));
        return v;
    }
    match codec {
        "h264" => s(&["-c:v", "libx264", "-preset", if slow { "slower" } else { "medium" }, "-crf", &n(if slow { [28, 23, 18] } else { [27, 22, 17] }), "-pix_fmt", "yuv420p"]),
        "hevc" => s(&["-c:v", "libx265", "-preset", if slow { "slow" } else { "medium" }, "-crf", &n(if slow { [32, 27, 21] } else { [29, 24, 19] }), "-x265-params", "log-level=error", "-pix_fmt", ten(false)]),
        // Ten bits also for ordinary films: every AV1 player knows them, and smooth skies stay smooth.
        "av1" => s(&["-c:v", "libsvtav1", "-preset", if slow { "4" } else { ["8", "7", "6"][q.min(2)] }, "-crf", &n(if slow { [48, 39, 28] } else { [44, 35, 25] }), "-pix_fmt", "yuv420p10le"]),
        "vvc" => s(&["-c:v", "libvvenc", "-preset", "faster", "-qp", &n([29, 25, 20]), "-pix_fmt", "yuv420p10le"]),
        "vp9" => s(&["-c:v", "libvpx-vp9", "-b:v", "0", "-crf", &n([42, 35, 27]), "-row-mt", "1", "-cpu-used", "4", "-tile-columns", "2", "-pix_fmt", ten(false)]),
        "prores" => s(&["-c:v", "prores_ks", "-profile:v", &n([1, 2, 3]), "-vendor", "apl0", "-pix_fmt", "yuv422p10le"]),
        "dnxhr" => s(&["-c:v", "dnxhd", "-profile:v", if deep { "dnxhr_hqx" } else { ["dnxhr_lb", "dnxhr_sq", "dnxhr_hq"][q.min(2)] }, "-pix_fmt", if deep { "yuv422p10le" } else { "yuv422p" }]),
        "apv" => s(&["-c:v", "liboapv", "-qp", &n([38, 32, 26]), "-pix_fmt", "yuv422p10le"]),
        "xvid" => s(&["-c:v", "libxvid", "-q:v", &n([7, 4, 2]), "-pix_fmt", "yuv420p"]),
        "mpeg2" => s(&["-c:v", "mpeg2video", "-q:v", &n([7, 4, 2]), "-maxrate", "40M", "-bufsize", "8M", "-pix_fmt", "yuv420p"]),
        "wmv" => s(&["-c:v", "wmv2", "-q:v", &n([8, 5, 3]), "-pix_fmt", "yuv420p"]),
        "ffv1" => s(&["-c:v", "ffv1", "-level", "3", "-g", "1", "-slices", "16", "-slicecrc", "1"]),
        "gif" => s(&["-c:v", "gif"]),
        _ => s(&["-c:v", "copy"]),
    }
}
/// One of the word lists of `ui/sounds.js`, so that the window and this say the same.
fn words_of(name: &str) -> &'static str {
    include_str!("../ui/sounds.js").split_once(&format!("export const {name} = `")).and_then(|x| x.1.split_once('`')).map_or("", |x| x.0)
}
/// "en" out of eng, en-US or English; nothing when it is not told.
pub fn lang_of(s: &str) -> String {
    let x = s.trim().to_lowercase();
    let x = x.split(['-', '_']).next().unwrap_or("");
    if ["", "und", "mis", "mul", "zxx", "qaa"].contains(&x) {
        return String::new();
    }
    words_of("LANGS").lines().find(|l| l.split_whitespace().any(|w| w == x)).and_then(|l| l.split_whitespace().next()).unwrap_or(x).into()
}
/// The sound that stays, by the rules of `keepOne` in `ui/sounds.js`: of several in one language the film itself and not a commentary, first the one that is marked as usual.
pub fn keep_one(l: &[AudioTrack], keep: &str) -> Option<u32> {
    if let Some(n) = keep.strip_prefix("pos:") {
        return l.get(n.parse::<usize>().ok()?.checked_sub(1)?).map(|t| t.index);
    }
    let want = keep.strip_prefix("lang:")?;
    let same: Vec<_> = l.iter().filter(|t| lang_of(&t.lang) == want).collect();
    let film: Vec<_> = same.iter().copied().filter(|t| { let x = t.title.to_lowercase(); !words_of("ASIDE").split(' ').any(|w| x.contains(w)) }).collect();
    let from = if film.is_empty() { same } else { film };
    from.iter().find(|t| t.default).or(from.first()).map(|t| t.index)
}
/// Containers that take these codecs as they are: the picture, and every sound that goes along and is not made anew anyway.
fn fits_mp4(m: &Media, o: &Options) -> bool {
    let sounds = || o.sounds(m, 32).into_iter().filter(|t| !t.changes()).all(|t| can_copy_audio("mp4", sound_of(m, t.index).0, "copy"));
    ["h264", "hevc", "av1", "mpeg4"].contains(&m.video.as_str()) && (o.mute || sounds())
}
/// Codec, channels and rate of one sound.
fn sound_of(m: &Media, index: u32) -> (&str, u32, u32) {
    m.audio_tracks.iter().find(|t| t.index == index).map_or((m.audio.as_str(), m.channels, m.rate), |t| (t.codec.as_str(), t.channels, t.rate))
}
/// The ending of the new file, and the engine's name for its container.
pub fn container(id: &str, m: &Media, o: &Options) -> Option<(&'static str, &'static str)> {
    let r = row(id)?;
    Some(if id == "copy" { if fits_mp4(m, o) && !m.drawn.iter().any(|i| o.keeps(*i)) { ("mp4", "mp4") } else { ("mkv", "matroska") } } else { (r.2, r.3) })
}
/// Escape a file path for FFmpeg's `subtitles` filter on Windows.
pub fn escape_sub_path(p: &str) -> String {
    let mut out = String::with_capacity(p.len() + 12);
    for c in p.chars() {
        match c {
            '\\' => out.push('/'),
            ':' => out.push_str(r"\:"),
            '\'' => out.push_str(r"'\\\''"),
            '[' => out.push_str(r"\["),
            ']' => out.push_str(r"\]"),
            _ => out.push(c),
        }
    }
    out
}
/// Reads an external subtitle file and writes a clean UTF-8 copy to `dst` (handling UTF-8 BOM, UTF-16 LE/BE, and Windows-1253 Greek).
pub fn ensure_utf8_sub(src: &Path, dst: &Path) -> Result<PathBuf, String> {
    let bytes = fs::read(src).map_err(|_| "nosub".to_string())?;
    let text = if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(rest).into_owned()
    } else if let Ok(s) = std::str::from_utf8(&bytes) {
        s.to_string()
    } else if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let u16s = rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]));
        char::decode_utf16(u16s).map(|r| r.unwrap_or('\u{FFFD}')).collect()
    } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let u16s = rest.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]]));
        char::decode_utf16(u16s).map(|r| r.unwrap_or('\u{FFFD}')).collect()
    } else {
        bytes.iter().map(|&b| if b < 0x80 { b as char } else { WIN1253[(b - 0x80) as usize] }).collect()
    };
    fs::write(dst, text.as_bytes()).map_err(|_| "write".to_string())?;
    Ok(dst.to_path_buf())
}
fn parse_crop_line(line: &str) -> Option<(u32, u32, u32, u32)> {
    let rest = line.split("crop=").nth(1)?;
    let token = rest.split_whitespace().next()?;
    let mut it = token.split(':').map(|x| x.parse::<u32>().ok());
    Some((it.next()??, it.next()??, it.next()??, it.next()??))
}
/// Runs `cropdetect` across up to 3 samples (no console window, cancellable via `stop` / `on_group`)
/// and returns `(top, bottom, left, right)` rounded down to even pixels.
pub fn detect_crop(from: &Path, duration: f64, wide: u32, high: u32, stop: &AtomicBool, on_group: impl Fn(Option<Arc<engines::Group>>)) -> Option<(u32, u32, u32, u32)> {
    if wide < 16 || high < 16 || stop.load(Relaxed) {
        return None;
    }
    let points: Vec<f64> = if duration >= 6.0 {
        vec![duration * 0.2, duration * 0.5, duration * 0.8]
    } else {
        vec![0.0]
    };
    let mut found = false;
    let (mut min_x, mut min_y, mut max_r, mut max_b) = (wide, high, 0u32, 0u32);
    for t in points {
        if stop.load(Relaxed) {
            return None;
        }
        let mut c = engines::command("ffmpeg");
        c.args(["-hide_banner", "-v", "info", "-protocol_whitelist", "file,pipe", "-ss", &format!("{t:.3}"), "-i"]).arg(from).args(["-t", "2", "-vf", "cropdetect=24:2:0", "-an", "-sn", "-dn", "-f", "null", "-"]);
        let Ok((mut child, group)) = engines::start(&mut c) else { continue };
        on_group(Some(group));
        let Some(mut err) = child.stderr.take() else {
            let _ = child.kill();
            let _ = child.wait();
            on_group(None);
            continue;
        };
        let reader = std::thread::spawn(move || {
            let mut buf = String::new();
            let _ = err.read_to_string(&mut buf);
            buf
        });
        loop {
            if stop.load(Relaxed) {
                let _ = child.kill();
                break;
            }
            match child.try_wait() {
                Ok(Some(_)) | Err(_) => break,
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
        let _ = child.wait();
        on_group(None);
        let buf = reader.join().unwrap_or_default();
        if stop.load(Relaxed) {
            return None;
        }
        for line in buf.lines() {
            if let Some((w, h, x, y)) = parse_crop_line(line) {
                let (Some(r), Some(b)) = (x.checked_add(w), y.checked_add(h)) else { continue };
                if w == 0 || h == 0 || r > wide || b > high {
                    continue;
                }
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_r = max_r.max(r);
                max_b = max_b.max(b);
            }
        }
    }
    if !found || max_r <= min_x || max_b <= min_y {
        return None;
    }
    let left = (min_x / 2) * 2;
    let top = (min_y / 2) * 2;
    let right = (wide.saturating_sub(max_r) / 2) * 2;
    let bottom = (high.saturating_sub(max_b) / 2) * 2;
    if wide.saturating_sub(left + right) < 16 || high.saturating_sub(top + bottom) < 16 {
        return None;
    }
    Some((top, bottom, left, right))
}
fn can_copy_audio(mux: &str, track_codec: &str, target_tone: &str) -> bool {
    match mux {
        "matroska" => !track_codec.is_empty(),
        "mp4" => ["aac", "mp3", "ac3", "eac3", "alac", "opus"].contains(&track_codec),
        "mov" => ["aac", "mp3", "ac3", "eac3", "alac"].contains(&track_codec) || track_codec.starts_with("pcm_"),
        "ipod" => ["aac", "alac"].contains(&track_codec),
        "webm" => ["opus", "vorbis"].contains(&track_codec),
        "avi" => ["mp3", "ac3"].contains(&track_codec) || track_codec.starts_with("pcm_"),
        _ => !track_codec.is_empty() && track_codec == target_tone,
    }
}
fn format_fps(v: f64) -> String {
    if (v - v.round()).abs() < 1e-4 { format!("{}", v.round() as u32) } else { format!("{v:.3}") }
}
fn clean_color(raw: &str) -> String {
    let c: String = raw.chars().filter(|ch| ch.is_ascii_alphanumeric() || *ch == '#').collect();
    if c.is_empty() { "black".into() } else { c }
}
fn audio_fx_filters(codec: &str, orig_rate: u32, opt: &AudioTrackOpt) -> Vec<String> {
    let mut flt = vec![];
    match codec {
        "opus" => flt.push("aformat=channel_layouts=7.1|6.1|5.1|5.0|quad|3.0|stereo|mono".into()),
        "ac3" => flt.push("aformat=channel_layouts=5.1|5.0|quad|3.0|stereo|mono".into()),
        _ => {}
    }
    let gain = opt.gain_db.clamp(-40.0, 40.0);
    if gain.abs() > 0.05 {
        flt.push(format!("volume={gain:.1}dB"));
    }
    if opt.drc {
        flt.push("acompressor=threshold=-18dB:ratio=3:attack=20:release=250".into());
    }
    if opt.loudnorm {
        let rate = if matches!(codec, "opus" | "ac3") {
            48000
        } else if orig_rate > 0 {
            orig_rate
        } else {
            48000
        };
        flt.push(format!("loudnorm=I=-16:TP=-1.5:LRA=11,aresample={rate}"));
    }
    flt
}
fn sound_one(codec: &str, out_idx: usize, q: usize, orig_channels: u32, orig_rate: u32, orig_codec: &str, opt: &AudioTrackOpt) -> Vec<String> {
    let (mix_ch, mix_arg) = match opt.mixdown.as_str() {
        "mono" => (1, Some("1")),
        "stereo" => (2, Some("2")),
        "5.1" => (6, Some("6")),
        _ => (orig_channels, None),
    };
    let many = mix_ch > 2;
    let k = |a: [u32; 3]| format!("{}k", a[q.min(2)] * if many { 2 } else { 1 });
    let deep = orig_codec.contains("24") || orig_codec.contains("32") || orig_codec.contains("f32") || ["flac", "alac", "truehd", "dts"].contains(&orig_codec);
    let mut out = match codec {
        "aac" => s(&[&format!("-c:a:{out_idx}"), "aac", &format!("-b:a:{out_idx}"), &k([128, 192, 256])]),
        "opus" => s(&[&format!("-c:a:{out_idx}"), "libopus", &format!("-b:a:{out_idx}"), &k([80, 128, 192])]),
        "mp3" => s(&[&format!("-c:a:{out_idx}"), "libmp3lame", &format!("-q:a:{out_idx}"), ["5", "2", "0"][q.min(2)], &format!("-ac:a:{out_idx}"), if mix_ch == 1 { "1" } else { "2" }]),
        "vorbis" => s(&[&format!("-c:a:{out_idx}"), "libvorbis", &format!("-q:a:{out_idx}"), ["3", "6", "8"][q.min(2)]]),
        "flac" => s(&[&format!("-c:a:{out_idx}"), "flac", &format!("-compression_level:a:{out_idx}"), "8"]),
        "alac" => s(&[&format!("-c:a:{out_idx}"), "alac"]),
        "wavpack" => s(&[&format!("-c:a:{out_idx}"), "wavpack"]),
        "pcm" => s(&[&format!("-c:a:{out_idx}"), if deep { "pcm_s24le" } else { "pcm_s16le" }]),
        "pcm_be" => s(&[&format!("-c:a:{out_idx}"), if deep { "pcm_s24be" } else { "pcm_s16be" }]),
        "ac3" => s(&[&format!("-c:a:{out_idx}"), "ac3", &format!("-ar:a:{out_idx}"), "48000", &format!("-b:a:{out_idx}"), if many { ["384k", "448k", "640k"][q.min(2)] } else { ["160k", "192k", "256k"][q.min(2)] }]),
        "wma" => s(&[&format!("-c:a:{out_idx}"), "wmav2", &format!("-ac:a:{out_idx}"), if mix_ch == 1 { "1" } else { "2" }, &format!("-b:a:{out_idx}"), ["128k", "192k", "256k"][q.min(2)]]),
        "amr" => s(&[&format!("-c:a:{out_idx}"), "libopencore_amrnb", &format!("-ar:a:{out_idx}"), "8000", &format!("-ac:a:{out_idx}"), "1", &format!("-b:a:{out_idx}"), "12.2k"]),
        _ => s(&[&format!("-c:a:{out_idx}"), "copy"]),
    };
    if let Some(ac) = mix_arg.filter(|_| !["mp3", "wma", "amr", "copy"].contains(&codec)) {
        out.extend(s(&[&format!("-ac:a:{out_idx}"), ac]));
    }
    let flt = audio_fx_filters(codec, orig_rate, opt);
    if !flt.is_empty() && codec != "copy" {
        out.extend(s(&[&format!("-filter:a:{out_idx}"), &flt.join(",")]));
    }
    out
}
/// Everything before and between the input and the output.
pub fn recipe_plan(id: &str, from: Option<&Path>, m: &Media, d: Device, w: Wish) -> Option<Plan> {
    let &(_, kind, _, _, base_codec, base_tone) = row(id)?;
    let (_, mux) = container(id, m, &w.opts)?;
    let opts = &w.opts;
    let start = opts.start.filter(|&x| x.is_finite() && x > 0.0);
    let end = opts.end.filter(|&x| x.is_finite() && x > start.unwrap_or(0.0));
    let trimmed = start.is_some() || end.is_some();
    let expected_duration = {
        let s_t = start.unwrap_or(0.0);
        let e_t = if m.duration > 0.0 { end.map_or(m.duration, |e| e.min(m.duration)) } else { end.unwrap_or(0.0) };
        if m.duration > 0.0 || end.is_some() { (e_t - s_t).max(0.0) } else { 0.0 }
    };
    let mut input_args = vec![];
    let mut extra_inputs: Vec<(Vec<String>, PathBuf)> = vec![];
    let mut a = vec![];
    let small = w.height == 0 || m.wide.min(m.high) <= w.height;
    let codec = if w.same && kind == "video" && base_codec == m.video && small && !m.laced && !opts.has_video_fx() { "copy" } else { base_codec };
    let copy = kind == "video" && codec == "copy";
    let doing_burn = kind == "video" && !copy && !opts.no_subs && opts.sub_burn;
    if let Some(st) = start {
        let ss = format!("{st:.3}");
        if doing_burn {
            a.extend(s(&["-ss", &ss]));
        } else {
            input_args.extend(s(&["-ss", &ss]));
        }
    }
    if let Some(en) = end {
        let dur = en - start.unwrap_or(0.0);
        a.extend(s(&["-t", &format!("{dur:.3}")]));
    }
    let resolve_audio = |cap: usize| opts.sounds(m, cap);
    let map_audio_list = |a: &mut Vec<String>, list: Vec<AudioTrackOpt>, target_tone: &str| {
        for (n, opt) in list.iter().enumerate() {
            a.extend(s(&["-map", &format!("0:{}", opt.index)]));
            let (orig_codec, orig_ch, orig_rate) = sound_of(m, opt.index);
            // "Same quality" never makes a sound anew by itself; `container` has chosen a box that takes it.
            let as_is = target_tone == "copy" || (opt.passthrough || w.same && target_tone == orig_codec) && can_copy_audio(mux, orig_codec, target_tone);
            if as_is && !opt.changes() {
                a.extend(s(&[&format!("-c:a:{n}"), "copy"]));
            } else {
                let encode_tone = if target_tone == "copy" {
                    if mux == "webm" || mux == "matroska" { "opus" } else { "aac" }
                } else {
                    target_tone
                };
                a.extend(sound_one(encode_tone, n, w.quality, orig_ch, orig_rate, orig_codec, opt));
            }
        }
    };
    if kind == "audio" {
        let list = resolve_audio(1);
        if list.is_empty() {
            return None;
        }
        // The cover of an album goes along where the format has a place for it.
        match m.cover.filter(|_| ["mp3", "m4a", "alac", "flac"].contains(&id) && !opts.strip_metadata) {
            Some(c) => {
                map_audio_list(&mut a, list, base_tone);
                a.extend(s(&["-map", &format!("0:{c}"), "-c:v", "copy", "-disposition:v:0", "attached_pic"]));
            }
            None => {
                map_audio_list(&mut a, list, base_tone);
                a.push("-vn".into());
            }
        }
        a.extend(s(&["-sn", "-dn", "-map_metadata", if opts.strip_metadata { "-1" } else { "0" }]));
        if id == "mp3" {
            a.extend(s(&["-id3v2_version", "3"]));
        }
        return Some(Plan { input_args, extra_inputs, output_args: a, expected_duration });
    }
    let p = m.picture?;
    let keeps_hdr = m.hdr && ["hevc", "av1", "vvc", "vp9", "prores", "dnxhr", "apv", "ffv1"].contains(&codec);
    let mut before_scale: Vec<String> = vec![];
    let mut after_overlay: Vec<String> = vec![];
    let mut burn_drawn: Option<u32> = None;
    let mut burn_text: Option<String> = None;
    if !copy {
        // 1. Detelecine or Deinterlace
        if opts.detelecine {
            before_scale.push("fieldmatch,decimate".into());
        } else if opts.deinterlace == "on" {
            before_scale.push("bwdif=mode=send_frame:deint=all".into());
        } else if opts.deinterlace != "off" && m.laced && codec != "ffv1" {
            before_scale.push("bwdif=mode=send_frame:deint=interlaced".into());
        }
        // 2. Crop
        let (ct, cb, cl, cr) = (opts.crop_top, opts.crop_bottom, opts.crop_left, opts.crop_right);
        if (opts.crop_mode == "manual" || opts.crop_mode == "auto") && ct + cb + cl + cr > 0 {
            let (lr, tb) = (cl + cr, ct + cb);
            if (m.wide == 0 || lr + 16 <= m.wide) && (m.high == 0 || tb + 16 <= m.high) {
                before_scale.push(format!("crop=max(2\\,iw-{lr}):max(2\\,ih-{tb}):{cl}:{ct}"));
            }
        }
        // 3. Rotate & Flip
        match opts.rotate {
            90 => before_scale.push("transpose=1".into()),
            180 => { before_scale.push("hflip".into()); before_scale.push("vflip".into()); }
            270 => before_scale.push("transpose=2".into()),
            _ => {}
        }
        if opts.flip_h { before_scale.push("hflip".into()); }
        if opts.flip_v { before_scale.push("vflip".into()); }
        // 4. Deblock, Denoise, Sharpen, Grayscale
        match opts.deblock.as_str() {
            "weak" => before_scale.push("deblock=filter=weak:block=4".into()),
            "strong" => before_scale.push("deblock=filter=strong:block=4".into()),
            _ => {}
        }
        match opts.denoise.as_str() {
            "light" => before_scale.push("hqdn3d=2:1.5:3:2.25".into()),
            "medium" => before_scale.push("hqdn3d=4:3:6:4.5".into()),
            "strong" => before_scale.push("hqdn3d=7:5:10:7.5".into()),
            _ => {}
        }
        match opts.sharpen.as_str() {
            "light" => before_scale.push("unsharp=5:5:0.4:5:5:0.0".into()),
            "medium" => before_scale.push("unsharp=5:5:0.8:5:5:0.0".into()),
            "strong" => before_scale.push("unsharp=5:5:1.3:5:5:0.0".into()),
            _ => {}
        }
        if opts.grayscale {
            before_scale.push("hue=s=0".into());
        }
        // 5. HDR -> SDR tonemapping
        if m.hdr && (!keeps_hdr || opts.hdr_to_sdr) {
            before_scale.push("zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv,format=yuv420p".into());
        }
        // 6. Identify burn-in subtitle (bitmap overlay runs BEFORE scale; text renders after scale/before pad)
        if doing_burn {
            if let Some(ext) = opts.sub_ext.as_deref().filter(|x| !x.is_empty()) {
                burn_text = Some(format!("subtitles='{}'", escape_sub_path(ext)));
            } else if let Some(idx) = opts.sub_burn_track {
                if let Some(st) = m.sub_tracks.iter().find(|t| t.index == idx) {
                    if st.drawn {
                        burn_drawn = Some(idx);
                    } else if let Some(fp) = from {
                        burn_text = Some(format!("subtitles='{}':si={}", escape_sub_path(&fp.to_string_lossy()), st.sub_ord));
                    }
                } else if m.drawn.contains(&idx) {
                    burn_drawn = Some(idx);
                } else if let Some(fp) = from {
                    if let Some(ord) = m.texts.iter().position(|t| t.0 == idx) {
                        burn_text = Some(format!("subtitles='{}':si={ord}", escape_sub_path(&fp.to_string_lossy())));
                    }
                }
            }
        }
        // 7. Scale
        let high = if codec == "gif" { if w.height == 0 { 480 } else { w.height.min(720) } } else { w.height };
        if high > 0 {
            after_overlay.push(format!("scale=w='if(gt(iw,ih),-2,min(iw,{high}))':h='if(gt(iw,ih),min(ih,{high}),-2)':flags=lanczos"));
        }
        // 8. Text subtitle burn-in (before pad so subtitles stay inside the video frame)
        if let Some(bt) = burn_text {
            after_overlay.push(bt);
        }
        // 9. Borders / Padding
        let (pt, pb, pl, pr) = (opts.pad_top, opts.pad_bottom, opts.pad_left, opts.pad_right);
        if pt + pb + pl + pr > 0 {
            let color = clean_color(&opts.pad_color);
            after_overlay.push(format!("pad=iw+{}:ih+{}:{pl}:{pt}:{color}", pl + pr, pt + pb));
        }
        // 10. FPS
        if opts.fps.is_finite() && (1.0..=240.0).contains(&opts.fps) && codec != "gif" && codec != "mpeg2" {
            after_overlay.push(format!("fps={}", format_fps(opts.fps)));
        }
        // 11. GIF palette or even dimensions
        if codec == "gif" {
            after_overlay.push(format!("fps={},split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=sierra2_4a", ["10", "15", "20"][w.quality.min(2)]));
        } else if codec != "ffv1" {
            after_overlay.push("scale=trunc(iw/2)*2:trunc(ih/2)*2,setsar=sar".into());
        }
    }
    if let Some(sub_idx) = burn_drawn {
        let mut fc = if before_scale.is_empty() {
            format!("[0:{sub_idx}][0:{p}]scale2ref=flags=bicubic[s0][v1];[v1][s0]overlay=eof_action=pass:format=auto")
        } else {
            format!("[0:{p}]{}[v0];[0:{sub_idx}][v0]scale2ref=flags=bicubic[s0][v1];[v1][s0]overlay=eof_action=pass:format=auto", before_scale.join(","))
        };
        if !after_overlay.is_empty() {
            fc.push(',');
            fc.push_str(&after_overlay.join(","));
        }
        fc.push_str("[vout]");
        a.extend(s(&["-filter_complex", &fc, "-map", "[vout]"]));
    } else {
        a.extend(s(&["-map", &format!("0:{p}")]));
        let mut all_f = before_scale;
        all_f.extend(after_overlay);
        if !all_f.is_empty() {
            a.extend(s(&["-vf", &all_f.join(",")]));
        }
    }
    a.extend(picture(codec, d, w.quality, m.deep && (!m.hdr || keeps_hdr) && !opts.hdr_to_sdr, w.slow));
    if codec == "mpeg2" {
        const RATES: [(f64, &str); 8] = [(23.976, "24000/1001"), (24.0, "24"), (25.0, "25"), (29.97, "30000/1001"), (30.0, "30"), (50.0, "50"), (59.94, "60000/1001"), (60.0, "60")];
        let target_fps = if opts.fps.is_finite() && (1.0..=240.0).contains(&opts.fps) { opts.fps } else { m.fps };
        a.extend(s(&["-r", RATES.iter().min_by(|x, y| (x.0 - target_fps).abs().total_cmp(&(y.0 - target_fps).abs()))?.1]));
    }
    if mux == "mp4" || mux == "mov" {
        a.extend(s(&["-movflags", "+faststart"]));
        if codec == "hevc" || copy && m.video == "hevc" {
            a.extend(s(&["-tag:v", "hvc1"]));
        }
    }
    if opts.mute || base_tone.is_empty() || m.sounds.is_empty() {
        a.push("-an".into());
    } else {
        let cap = if ["avi", "vob", "asf"].contains(&mux) { 1 } else { 32 };
        let list = resolve_audio(cap);
        if list.is_empty() {
            a.push("-an".into());
        } else {
            // When the usual one was left out, the first that stays is the usual one.
            let usual = list.len() == m.sounds.len() || m.audio_tracks.iter().any(|t| t.default && list.iter().any(|x| x.index == t.index));
            map_audio_list(&mut a, list, base_tone);
            if !usual {
                a.extend(s(&["-disposition:a:0", "+default"]));
            }
        }
    }
    if !opts.no_subs && ["matroska", "mp4", "mov", "webm"].contains(&mux) {
        let burned_idx = if doing_burn && opts.sub_ext.is_none() { opts.sub_burn_track } else { None };
        let keep = |idx: u32| opts.keeps(idx) && burned_idx != Some(idx);
        let texts: Vec<_> = m.texts.iter().filter(|t| keep(t.0)).collect();
        let drawn: Vec<u32> = if mux == "matroska" { m.drawn.iter().copied().filter(|&i| keep(i)).collect() } else { vec![] };
        let mut out_subs: Vec<Option<u32>> = vec![];
        for t in &texts {
            a.extend(s(&["-map", &format!("0:{}", t.0)]));
            out_subs.push(Some(t.0));
        }
        for i in &drawn {
            a.extend(s(&["-map", &format!("0:{i}")]));
            out_subs.push(Some(*i));
        }
        for (n, t) in texts.iter().enumerate() {
            let c = match mux { "matroska" if t.1 == "mov_text" => "srt", "matroska" => "copy", "webm" => "webvtt", _ => "mov_text" };
            a.extend(s(&[&format!("-c:s:{n}"), c]));
        }
        for n in 0..drawn.len() {
            a.extend(s(&[&format!("-c:s:{}", texts.len() + n), "copy"]));
        }
        if !doing_burn {
            if let Some(ext_path) = opts.sub_ext.as_deref().filter(|x| !x.is_empty()) {
                let ext_in_args = match start {
                    Some(st) => s(&["-ss", &format!("{st:.3}")]),
                    None => vec![],
                };
                extra_inputs.push((ext_in_args, PathBuf::from(ext_path)));
                let inp = extra_inputs.len();
                let n = out_subs.len();
                a.extend(s(&["-map", &format!("{inp}:0")]));
                let ext_lower = Path::new(ext_path).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
                let c = match mux {
                    "matroska" if matches!(ext_lower.as_str(), "ass" | "ssa" | "vtt" | "srt") => "copy",
                    "matroska" => "srt",
                    "webm" => "webvtt",
                    _ => "mov_text",
                };
                a.extend(s(&[&format!("-c:s:{n}"), c]));
                out_subs.push(None);
            }
        }
        if let Some(def_idx) = opts.sub_default {
            for (n, orig) in out_subs.iter().enumerate() {
                a.extend(s(&[&format!("-disposition:s:{n}"), if *orig == Some(def_idx) { "+default" } else { "-default" }]));
            }
        } else if opts.outside().is_some() {
            // The one that the user brought is shown first; those of the film stay to be chosen. "Forced" stays as it was.
            for (n, orig) in out_subs.iter().enumerate() {
                a.extend(s(&[&format!("-disposition:s:{n}"), if orig.is_none() { "default" } else { "-default" }]));
            }
        }
    }
    a.extend(s(&["-dn", "-map_metadata", if opts.strip_metadata { "-1" } else { "0" }]));
    if !trimmed {
        a.extend(s(&["-map_chapters", "0"]));
    }
    a.extend(s(&["-max_muxing_queue_size", "4096"]));
    Some(Plan { input_args, extra_inputs, output_args: a, expected_duration })
}
/// Everything between the input and the output, as the tests look at it.
#[cfg(test)]
pub fn recipe(id: &str, m: &Media, d: Device, w: Wish) -> Option<Vec<String>> {
    recipe_plan(id, None, m, d, w).map(|mut p| { p.input_args.extend(p.output_args); p.input_args })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_page_tells_about_every_format() {
        let js = include_str!("../ui/formats.js");
        for r in ALL {
            assert_eq!(js.matches(&format!("\n  {}: {{", r.0)).count(), 1, "{}", r.0);
        }
        assert_eq!(js.matches(": { kind: ").count(), ALL.len());
    }
    #[test]
    fn options_build_expected_ffmpeg_args() {
        use crate::media::SubTrack;
        let m = Media {
            kind: "video".into(),
            duration: 60.0,
            wide: 1920,
            high: 1080,
            fps: 29.97,
            video: "h264".into(),
            audio: "aac".into(),
            channels: 6,
            picture: Some(0),
            sounds: vec![1, 2],
            texts: vec![(3, "subrip".into()), (4, "ass".into())],
            drawn: vec![],
            audio_tracks: vec![
                AudioTrack { index: 1, codec: "ac3".into(), channels: 6, rate: 48000, lang: "eng".into(), title: "Main".into(), default: true },
                AudioTrack { index: 2, codec: "aac".into(), channels: 2, rate: 48000, lang: "ell".into(), title: "Greek".into(), default: false },
            ],
            sub_tracks: vec![
                SubTrack { index: 3, sub_ord: 0, codec: "subrip".into(), drawn: false, lang: "eng".into(), title: "".into(), default: true, forced: false },
                SubTrack { index: 4, sub_ord: 1, codec: "ass".into(), drawn: false, lang: "ell".into(), title: "".into(), default: false, forced: false },
            ],
            ..Default::default()
        };
        assert_eq!(escape_sub_path(r"C:\a [1]\b'c.srt"), r"C\:/a \[1\]/b'\\\''c.srt");
        let w = Wish {
            quality: 1,
            opts: Options {
                start: Some(10.0),
                end: Some(25.0),
                crop_mode: "manual".into(),
                crop_top: 140,
                crop_bottom: 140,
                rotate: 90,
                flip_h: true,
                pad_top: 20,
                pad_bottom: 20,
                pad_color: "white".into(),
                detelecine: true,
                denoise: "medium".into(),
                sharpen: "light".into(),
                deblock: "weak".into(),
                grayscale: true,
                fps: 24.0,
                strip_metadata: true,
                audio_tracks: Some(vec![
                    AudioTrackOpt { index: 1, passthrough: false, mixdown: "stereo".into(), gain_db: 3.0, drc: true, loudnorm: true },
                    AudioTrackOpt { index: 2, passthrough: true, ..Default::default() },
                ]),
                sub_tracks: Some(vec![4]),
                sub_default: Some(4),
                sub_ext: Some(r"E:\subs\test.srt".into()),
                sub_burn: false,
                ..Default::default()
            },
            ..Default::default()
        };
        let p = recipe_plan("mkv_h264", Some(Path::new(r"E:\v\film.mkv")), &m, Device::Cpu, w).unwrap();
        assert_eq!(p.expected_duration, 15.0);
        assert_eq!(p.input_args, s(&["-ss", "10.000"]));
        assert_eq!(p.extra_inputs, vec![(s(&["-ss", "10.000"]), PathBuf::from(r"E:\subs\test.srt"))]);
        let out = p.output_args.join(" ");
        for needle in [
            "-t 15.000",
            "fieldmatch,decimate",
            "crop=max(2\\,iw-0):max(2\\,ih-280):0:140",
            "transpose=1",
            "hflip",
            "deblock=filter=weak:block=4",
            "hqdn3d=4:3:6:4.5",
            "unsharp=5:5:0.4:5:5:0.0",
            "hue=s=0",
            "pad=iw+0:ih+40:0:20:white",
            "fps=24",
            "-ac:a:0 2",
            "volume=3.0dB",
            "acompressor=",
            "loudnorm=",
            "-c:a:1 copy",
            "-map 0:4",
            "-map 1:0",
            "-disposition:s:0 +default",
            "-map_metadata -1",
        ] {
            assert!(out.contains(needle), "missing `{needle}` in: {out}");
        }
        assert!(!out.contains("-map 0:3"));
        assert!(!out.contains("-map_chapters"));

        // External burn-in puts -ss after -i so subtitle timestamps stay synced.
        let burn = Wish {
            quality: 1,
            opts: Options {
                start: Some(5.0),
                sub_ext: Some(r"C:\test [1].srt".into()),
                sub_burn: true,
                mute: true,
                no_subs: false,
                ..Default::default()
            },
            ..Default::default()
        };
        let bp = recipe_plan("mp4_h264", None, &m, Device::Cpu, burn).unwrap();
        assert!(bp.input_args.is_empty());
        let bout = bp.output_args.join(" ");
        assert!(bout.contains("-ss 5.000") && bout.contains(r"subtitles='C\:/test \[1\].srt'") && bout.contains("-an"));
    }
    #[test]
    fn regressions_in_formats() {
        use crate::media::SubTrack;
        // Bug #2: decimal crop/pad values deserialize cleanly.
        let o: Options = serde_json::from_str(r#"{"crop_top":10.5,"crop_bottom":-3.2,"pad_left":4.4}"#).unwrap();
        assert_eq!((o.crop_top, o.crop_bottom, o.pad_left), (11, 0, 4));

        // Bug #8: Windows-1253 Greek & UTF-16 LE & UTF-8 BOM conversion.
        let d = tempfile::tempdir().unwrap();
        let cp1253_bytes = [0xCAu8, 0xE1, 0xEB, 0xE7, 0xEC, 0xDD, 0xF1, 0xE1]; // Καλημέρα
        let src_cp = d.path().join("cp.srt");
        let dst_cp = d.path().join("out_cp.srt");
        fs::write(&src_cp, cp1253_bytes).unwrap();
        ensure_utf8_sub(&src_cp, &dst_cp).unwrap();
        assert_eq!(fs::read_to_string(&dst_cp).unwrap(), "Καλημέρα");
        let bom_bytes = [0xEFu8, 0xBB, 0xBF, b'O', b'K'];
        let src_bom = d.path().join("bom.srt");
        let dst_bom = d.path().join("out_bom.srt");
        fs::write(&src_bom, bom_bytes).unwrap();
        ensure_utf8_sub(&src_bom, &dst_bom).unwrap();
        assert_eq!(fs::read_to_string(&dst_bom).unwrap(), "OK");

        // Bug #16: can_copy_audio container rules.
        assert!(!can_copy_audio("ipod", "mp3", "aac"));
        assert!(!can_copy_audio("ipod", "opus", "aac"));
        assert!(can_copy_audio("ipod", "aac", "aac"));
        assert!(!can_copy_audio("mov", "opus", "aac"));
        assert!(can_copy_audio("mov", "pcm_s16le", "aac"));

        let m = Media {
            kind: "video".into(),
            duration: 20.0,
            wide: 1920,
            high: 1080,
            fps: 25.0,
            video: "h264".into(),
            audio: "aac".into(),
            channels: 2,
            rate: 44100,
            picture: Some(0),
            sounds: vec![1],
            texts: vec![(2, "subrip".into())],
            drawn: vec![3],
            audio_tracks: vec![AudioTrack { index: 1, codec: "aac".into(), channels: 2, rate: 44100, ..Default::default() }],
            sub_tracks: vec![
                SubTrack { index: 2, sub_ord: 0, codec: "subrip".into(), drawn: false, ..Default::default() },
                SubTrack { index: 3, sub_ord: 1, codec: "hdmv_pgs_subtitle".into(), drawn: true, ..Default::default() },
            ],
            ..Default::default()
        };

        // Bug #3: empty Some(vec![]) audio_tracks produces -an.
        let p_no_aud = recipe_plan("mp4_h264", None, &m, Device::Cpu, Wish {
            opts: Options { audio_tracks: Some(vec![]), ..Default::default() },
            ..Default::default()
        }).unwrap();
        assert!(p_no_aud.output_args.contains(&"-an".to_string()));

        // Bug #4: trimmed embedded subtitle burn-in puts -ss in output_args.
        let p_emb = recipe_plan("mp4_h264", Some(Path::new(r"E:\v\a.mkv")), &m, Device::Cpu, Wish {
            opts: Options { start: Some(5.0), sub_burn: true, sub_burn_track: Some(2), ..Default::default() },
            ..Default::default()
        }).unwrap();
        assert!(p_emb.input_args.is_empty());
        assert!(p_emb.output_args.contains(&"-ss".to_string()));

        // Bug #5: bitmap burn-in uses scale2ref + overlay=eof_action=pass:format=auto BEFORE scale.
        let p_pgs = recipe_plan("mp4_h264", Some(Path::new(r"E:\v\a.mkv")), &m, Device::Cpu, Wish {
            height: 480,
            opts: Options { sub_burn: true, sub_burn_track: Some(3), ..Default::default() },
            ..Default::default()
        }).unwrap();
        let pgs_out = p_pgs.output_args.join(" ");
        let ov_pos = pgs_out.find("overlay=eof_action=pass:format=auto").unwrap();
        let sc_pos = pgs_out.find("scale=w=").unwrap();
        assert!(ov_pos < sc_pos, "overlay must precede scale: {pgs_out}");
        assert!(pgs_out.contains("scale2ref=flags=bicubic"));

        // Bug #6: copy mode keeps subtitle track even if sub_burn is set, and re-encodes audio when fx active.
        let p_copy = recipe_plan("copy", None, &m, Device::Cpu, Wish {
            opts: Options { sub_burn: true, sub_burn_track: Some(2), audio_gain_db: 3.0, ..Default::default() },
            ..Default::default()
        }).unwrap();
        let c_out = p_copy.output_args.join(" ");
        assert!(c_out.contains("-map 0:2") && !c_out.contains("subtitles="));
        assert!(c_out.contains("-c:a:0 aac") || c_out.contains("-c:a:0 libopus"));

        // Bug #9: end > duration clamps expected_duration to m.duration.
        let p_end = recipe_plan("mp4_h264", None, &m, Device::Cpu, Wish {
            opts: Options { start: Some(2.0), end: Some(99.0), ..Default::default() },
            ..Default::default()
        }).unwrap();
        assert_eq!(p_end.expected_duration, 18.0);

        // Bug #15: deinterlace "on" uses deint=all.
        let p_deint = recipe_plan("mp4_h264", None, &m, Device::Cpu, Wish {
            opts: Options { deinterlace: "on".into(), ..Default::default() },
            ..Default::default()
        }).unwrap();
        assert!(p_deint.output_args.join(" ").contains("deint=all"));

        // Bug #17: loudnorm keeps source rate via aresample.
        let p_loud = recipe_plan("mp4_h264", None, &m, Device::Cpu, Wish {
            opts: Options { audio_loudnorm: true, ..Default::default() },
            ..Default::default()
        }).unwrap();
        assert!(p_loud.output_args.join(" ").contains("aresample=44100"));

        // Bug #19: no_subs overrides sub_burn and allows video copy when same=true.
        let p_nosub = recipe_plan("mp4_h264", Some(Path::new(r"E:\v\a.mkv")), &m, Device::Cpu, Wish {
            same: true,
            opts: Options { no_subs: true, sub_burn: true, sub_burn_track: Some(2), ..Default::default() },
            ..Default::default()
        }).unwrap();
        let ns_out = p_nosub.output_args.join(" ");
        assert!(ns_out.contains("-c:v copy") && !ns_out.contains("subtitles=") && !ns_out.contains("-filter_complex"));
    }
}
