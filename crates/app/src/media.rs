//! What is in a file, as far as converting needs to know.
use crate::{engines, pictures};
use serde::Serialize;
use serde_json::Value;
use std::{path::Path, time::Duration};

#[derive(Debug, Clone, Default, Serialize)]
pub struct AudioTrack {
    pub index: u32,
    pub codec: String,
    pub channels: u32,
    pub rate: u32,
    pub lang: String,
    pub title: String,
    pub default: bool,
}
#[derive(Debug, Clone, Default, Serialize)]
pub struct SubTrack {
    pub index: u32,
    pub sub_ord: u32,
    pub codec: String,
    pub drawn: bool,
    pub lang: String,
    pub title: String,
    pub default: bool,
    pub forced: bool,
}
#[derive(Debug, Clone, Default, Serialize)]
pub struct Chapter {
    pub start: f64,
    pub end: f64,
    pub title: String,
}
#[derive(Debug, Clone, Default, Serialize)]
pub struct Media {
    /// "video", "audio" or "image"
    pub kind: String,
    pub duration: f64,
    pub bytes: u64,
    pub container: String,
    pub wide: u32,
    pub high: u32,
    pub fps: f64,
    pub video: String,
    pub audio: String,
    pub channels: u32,
    pub rate: u32,
    /// More than 8 bits for each colour.
    pub deep: bool,
    pub hdr: bool,
    pub laced: bool,
    pub cover: Option<u32>,
    pub picture: Option<u32>,
    pub sounds: Vec<u32>,
    /// Subtitles made of text, and those made of pictures.
    pub texts: Vec<(u32, String)>,
    pub drawn: Vec<u32>,
    pub audio_tracks: Vec<AudioTrack>,
    pub sub_tracks: Vec<SubTrack>,
    pub chapters: Vec<Chapter>,
}
const STILLS: [&str; 24] = ["png", "apng", "bmp", "tiff", "webp", "gif", "psd", "targa", "jpegxl", "jpeg2000", "exr", "dds", "sgi", "pcx", "ppm", "pgm", "pam", "xbm", "xpm", "qoi", "hdr", "svg", "jpegls", "dpx"];

fn ratio(s: &str) -> f64 {
    let (a, b) = s.split_once('/').unwrap_or((s, "1"));
    a.parse::<f64>().ok().zip(b.parse::<f64>().ok()).filter(|x| x.1 > 0.0).map_or(0.0, |(a, b)| a / b)
}
pub fn read(p: &Path) -> Result<Media, String> {
    // The film engine takes a camera's RAW for the small preview in it.
    let picture = pictures::known(p);
    if picture && p.extension().is_some_and(|e| !["gif", "webp", "png", "avif"].iter().any(|k| e.eq_ignore_ascii_case(k))) {
        return pictures::read(p);
    }
    // Those four can also move, and then they are films.
    match film(p) {
        Ok(m) if m.kind == "image" => pictures::read(p),
        Err(_) if picture => pictures::read(p),
        r => r,
    }
}
fn film(p: &Path) -> Result<Media, String> {
    let out = engines::ask("ffprobe", &["-v".as_ref(), "error".as_ref(), "-protocol_whitelist".as_ref(), "file,pipe".as_ref(), "-show_streams".as_ref(), "-show_format".as_ref(), "-show_chapters".as_ref(), "-of".as_ref(), "json".as_ref(), "-i".as_ref(), p.as_os_str()], Duration::from_secs(40)).ok_or("unknown")?;
    from(&serde_json::from_slice(&out).map_err(|_| "unknown")?, p.metadata().map_or(0, |m| m.len())).ok_or("unknown".into())
}
fn from(v: &Value, bytes: u64) -> Option<Media> {
    let f = &v["format"];
    let mut m = Media { bytes, container: f["format_name"].as_str().unwrap_or("").into(), duration: f["duration"].as_str().and_then(|d| d.parse().ok()).unwrap_or(0.0), ..Default::default() };
    let mut sub_ord = 0u32;
    for s in v["streams"].as_array()? {
        let (i, codec) = (s["index"].as_u64()? as u32, s["codec_name"].as_str().unwrap_or("").to_string());
        let own = s["duration"].as_str().and_then(|d| d.parse::<f64>().ok()).unwrap_or(0.0);
        match s["codec_type"].as_str() {
            Some("video") if s["disposition"]["attached_pic"] == 1 => m.cover = m.cover.or(Some(i)),
            Some("video") if m.picture.is_none() && !codec.is_empty() => {
                (m.picture, m.video) = (Some(i), codec);
                (m.wide, m.high) = (s["width"].as_u64().unwrap_or(0) as u32, s["height"].as_u64().unwrap_or(0) as u32);
                let rot = s["side_data_list"].as_array().into_iter().flatten()
                    .find_map(|sd| {
                        let r = &sd["rotation"];
                        r.as_f64().or_else(|| r.as_i64().map(|x| x as f64)).or_else(|| r.as_str().and_then(|x| x.parse::<f64>().ok()))
                    })
                    .or_else(|| s["tags"]["rotate"].as_str().and_then(|x| x.parse::<f64>().ok()))
                    .map(|x| x.round() as i32)
                    .unwrap_or(0);
                if (rot.abs() % 180) == 90 {
                    std::mem::swap(&mut m.wide, &mut m.high);
                }
                m.fps = Some(ratio(s["avg_frame_rate"].as_str().unwrap_or(""))).filter(|f| *f > 0.0).unwrap_or_else(|| ratio(s["r_frame_rate"].as_str().unwrap_or("")));
                let pix = s["pix_fmt"].as_str().unwrap_or("");
                m.deep = ["10le", "10be", "12le", "12be", "14le", "16le", "16be", "p010", "p016"].iter().any(|x| pix.contains(x));
                m.hdr = matches!(s["color_transfer"].as_str(), Some("smpte2084" | "arib-std-b67"));
                m.laced = matches!(s["field_order"].as_str(), Some("tt" | "bb" | "tb" | "bt"));
                m.duration = m.duration.max(own);
            }
            Some("audio") if !codec.is_empty() => {
                let channels = s["channels"].as_u64().unwrap_or(0) as u32;
                let rate = s["sample_rate"].as_str().and_then(|r| r.parse().ok()).unwrap_or(0);
                let lang = s["tags"]["language"].as_str().unwrap_or("").to_string();
                let title = s["tags"]["title"].as_str().unwrap_or("").to_string();
                let default = s["disposition"]["default"] == 1;
                if m.sounds.is_empty() {
                    m.audio = codec.clone();
                    m.channels = channels;
                    m.rate = rate;
                }
                m.sounds.push(i);
                m.audio_tracks.push(AudioTrack { index: i, codec, channels, rate, lang, title, default });
                m.duration = m.duration.max(own);
            }
            Some("subtitle") => {
                let ord = sub_ord;
                sub_ord += 1;
                let lang = s["tags"]["language"].as_str().unwrap_or("").to_string();
                let title = s["tags"]["title"].as_str().unwrap_or("").to_string();
                let default = s["disposition"]["default"] == 1;
                let forced = s["disposition"]["forced"] == 1;
                match codec.as_str() {
                    "hdmv_pgs_subtitle" | "dvd_subtitle" | "dvb_subtitle" | "xsub" => {
                        m.drawn.push(i);
                        m.sub_tracks.push(SubTrack { index: i, sub_ord: ord, codec, drawn: true, lang, title, default, forced });
                    }
                    "subrip" | "ass" | "ssa" | "mov_text" | "webvtt" | "text" | "microdvd" | "sami" | "ttml" => {
                        m.texts.push((i, codec.clone()));
                        m.sub_tracks.push(SubTrack { index: i, sub_ord: ord, codec, drawn: false, lang, title, default, forced });
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if let Some(chs) = v["chapters"].as_array() {
        for c in chs {
            let start = c["start_time"].as_str().and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0);
            let end = c["end_time"].as_str().and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0);
            let title = c["tags"]["title"].as_str().unwrap_or("").to_string();
            m.chapters.push(Chapter { start, end, title });
        }
    }
    // A photo is a film of one picture to the engine. What moves is a film, also as GIF or WebP.
    let brand = f["tags"]["major_brand"].as_str() == Some("avif");
    let still = brand || m.sounds.is_empty() && (m.container.ends_with("_pipe") || m.container == "image2" || m.container == "ico" || m.container == "jpegxl_anim" || STILLS.contains(&m.video.as_str()) || m.video == "mjpeg") && m.duration < 0.2;
    m.kind = if m.picture.is_some() { if still { "image" } else { "video" } } else if !m.sounds.is_empty() { "audio" } else { return None }.into();
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn kinds_of_files() {
        let v = |c: &str, d: &str, s: Value| from(&json!({"format": {"format_name": c, "duration": d}, "streams": s}), 1).map(|m| m.kind);
        assert_eq!(v("mov,mp4", "9.5", json!([{"index": 0, "codec_type": "video", "codec_name": "h264"}])).as_deref(), Some("video"));
        assert_eq!(v("mp3", "9.5", json!([{"index": 0, "codec_type": "audio", "codec_name": "mp3"}, {"index": 1, "codec_type": "video", "codec_name": "mjpeg", "disposition": {"attached_pic": 1}}])).as_deref(), Some("audio"));
        assert_eq!(v("png_pipe", "", json!([{"index": 0, "codec_type": "video", "codec_name": "png"}])).as_deref(), Some("image"));
        assert_eq!(v("gif", "3.0", json!([{"index": 0, "codec_type": "video", "codec_name": "gif"}])).as_deref(), Some("video"));
        assert_eq!(v("srt", "3.0", json!([{"index": 0, "codec_type": "subtitle", "codec_name": "subrip"}])), None);
        assert_eq!((ratio("30000/1001").round(), ratio("0/0")), (30.0, 0.0));
    }
    #[test]
    fn rotation_swaps_display_dims_and_sub_ord_counts_all() {
        let m = from(&json!({
            "format": {"format_name": "mov,mp4", "duration": "10.0"},
            "streams": [
                {"index": 0, "codec_type": "video", "codec_name": "h264", "width": 640, "height": 360, "side_data_list": [{"rotation": -90}]},
                {"index": 1, "codec_type": "subtitle", "codec_name": "unknown_sub"},
                {"index": 2, "codec_type": "subtitle", "codec_name": "subrip", "tags": {"language": "ell"}}
            ]
        }), 100).unwrap();
        assert_eq!((m.wide, m.high), (360, 640));
        assert_eq!(m.sub_tracks.len(), 1);
        assert_eq!((m.sub_tracks[0].index, m.sub_tracks[0].sub_ord), (2, 1));
    }
}
