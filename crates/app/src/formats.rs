//! How each format is made. What speaks for and against it is told in `ui/formats.js`, under the same names.
use crate::media::Media;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Device { Cpu, Nvidia, Intel, Amd }
/// 0 small, 1 good, 2 best.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Wish {
    pub quality: usize,
    /// Never higher than this; 0 leaves it.
    pub height: u32,
    /// The processor may take its time for a smaller file.
    #[serde(default)]
    pub slow: bool,
    /// Pictures: the longest side at most; 0 leaves it.
    #[serde(default)]
    pub side: u32,
    /// What already is in the wanted form is taken as it is. For what comes from a link; a file of the user's own is made anew.
    #[serde(default)]
    pub same: bool,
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
/// `m` tells how many channels there are: a few codecs know only one or two.
fn sound(codec: &str, q: usize, m: &Media) -> Vec<String> {
    let many = m.channels > 2;
    let k = |a: [u32; 3]| format!("{}k", a[q.min(2)] * if many { 2 } else { 1 });
    let deep = m.audio.contains("24") || m.audio.contains("32") || m.audio.contains("f32") || ["flac", "alac", "truehd", "dts"].contains(&m.audio.as_str());
    match codec {
        "aac" => s(&["-c:a", "aac", "-b:a", &k([128, 192, 256])]),
        // 5.1 comes in two arrangements, and Opus knows one of them.
        "opus" => s(&["-c:a", "libopus", "-b:a", &k([80, 128, 192]), "-af", "aformat=channel_layouts=7.1|6.1|5.1|5.0|quad|3.0|stereo|mono"]),
        "mp3" => s(&["-c:a", "libmp3lame", "-q:a", ["5", "2", "0"][q.min(2)], "-ac", if m.channels == 1 { "1" } else { "2" }]),
        "vorbis" => s(&["-c:a", "libvorbis", "-q:a", ["3", "6", "8"][q.min(2)]]),
        "flac" => s(&["-c:a", "flac", "-compression_level", "8"]),
        "alac" => s(&["-c:a", "alac"]),
        "wavpack" => s(&["-c:a", "wavpack"]),
        "pcm" => s(&["-c:a", if deep { "pcm_s24le" } else { "pcm_s16le" }]),
        "pcm_be" => s(&["-c:a", if deep { "pcm_s24be" } else { "pcm_s16be" }]),
        "ac3" => s(&["-c:a", "ac3", "-ar", "48000", "-b:a", if many { ["384k", "448k", "640k"][q.min(2)] } else { ["160k", "192k", "256k"][q.min(2)] }, "-af", "aformat=channel_layouts=5.1|5.0|quad|3.0|stereo|mono"]),
        "wma" => s(&["-c:a", "wmav2", "-ac", if m.channels == 1 { "1" } else { "2" }, "-b:a", ["128k", "192k", "256k"][q.min(2)]]),
        "amr" => s(&["-c:a", "libopencore_amrnb", "-ar", "8000", "-ac", "1", "-b:a", "12.2k"]),
        _ => s(&["-c:a", "copy"]),
    }
}
/// Containers that take these codecs as they are.
fn fits_mp4(m: &Media) -> bool {
    ["h264", "hevc", "av1", "mpeg4"].contains(&m.video.as_str()) && ["", "aac", "mp3", "ac3", "eac3", "alac", "opus"].contains(&m.audio.as_str())
}
/// The ending of the new file, and the engine's name for its container.
pub fn container(id: &str, m: &Media) -> Option<(&'static str, &'static str)> {
    let r = row(id)?;
    Some(if id == "copy" { if fits_mp4(m) && m.drawn.is_empty() { ("mp4", "mp4") } else { ("mkv", "matroska") } } else { (r.2, r.3) })
}
/// Everything between the input and the output.
pub fn recipe(id: &str, m: &Media, d: Device, w: Wish) -> Option<Vec<String>> {
    let &(_, kind, _, _, codec, tone) = row(id)?;
    let (_, mux) = container(id, m)?;
    let tone = if w.same && tone == m.audio { "copy" } else { tone };
    let small = w.height == 0 || m.wide.min(m.high) <= w.height;
    let codec = if w.same && kind == "video" && codec == m.video && small && !m.laced { "copy" } else { codec };
    let mut a = vec![];
    if kind == "audio" {
        a.extend(s(&["-map", &format!("0:{}", m.sounds.first()?)]));
        // The cover of an album goes along where the format has a place for it.
        match m.cover.filter(|_| ["mp3", "m4a", "alac", "flac"].contains(&id)) {
            Some(c) => a.extend(s(&["-map", &format!("0:{c}"), "-c:v", "copy", "-disposition:v:0", "attached_pic"])),
            None => a.push("-vn".into()),
        }
        a.extend(sound(tone, w.quality, m));
        a.extend(s(&["-sn", "-dn", "-map_metadata", "0"]));
        if id == "mp3" {
            a.extend(s(&["-id3v2_version", "3"]));
        }
        return Some(a);
    }
    let p = m.picture?;
    let copy = codec == "copy";
    let keeps_hdr = m.hdr && ["hevc", "av1", "vvc", "vp9", "prores", "dnxhr", "apv", "ffv1"].contains(&codec);
    let mut f: Vec<String> = vec![];
    if !copy {
        if m.laced && codec != "ffv1" {
            f.push("bwdif=mode=send_frame:deint=interlaced".into());
        }
        if m.hdr && !keeps_hdr {
            // Bright HDR light brought down to what an ordinary screen shows.
            f.push("zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv,format=yuv420p".into());
        }
        let high = if codec == "gif" { if w.height == 0 { 480 } else { w.height.min(720) } } else { w.height };
        if high > 0 {
            // The shorter side counts, so a film from a phone held upright is not made tiny.
            f.push(format!("scale=w='if(gt(iw,ih),-2,min(iw,{high}))':h='if(gt(iw,ih),min(ih,{high}),-2)':flags=lanczos"));
        }
        if codec == "gif" {
            f.push(format!("fps={},split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=sierra2_4a", ["10", "15", "20"][w.quality.min(2)]));
        } else if codec != "ffv1" {
            f.push("scale=trunc(iw/2)*2:trunc(ih/2)*2,setsar=sar".into());
        }
    }
    a.extend(s(&["-map", &format!("0:{p}")]));
    if !f.is_empty() {
        a.extend(s(&["-vf", &f.join(",")]));
    }
    a.extend(picture(codec, d, w.quality, m.deep && (!m.hdr || keeps_hdr), w.slow));
    if codec == "mpeg2" {
        const RATES: [(f64, &str); 8] = [(23.976, "24000/1001"), (24.0, "24"), (25.0, "25"), (29.97, "30000/1001"), (30.0, "30"), (50.0, "50"), (59.94, "60000/1001"), (60.0, "60")];
        a.extend(s(&["-r", RATES.iter().min_by(|x, y| (x.0 - m.fps).abs().total_cmp(&(y.0 - m.fps).abs()))?.1]));
    }
    if mux == "mp4" || mux == "mov" {
        a.extend(s(&["-movflags", "+faststart"]));
        if codec == "hevc" || copy && m.video == "hevc" {
            a.extend(s(&["-tag:v", "hvc1"]));
        }
    }
    if tone.is_empty() || m.sounds.is_empty() {
        a.push("-an".into());
    } else {
        // Old containers play only the first sound.
        for i in m.sounds.iter().take(if ["avi", "vob", "asf"].contains(&mux) { 1 } else { 32 }) {
            a.extend(s(&["-map", &format!("0:{i}")]));
        }
        a.extend(sound(tone, w.quality, m));
    }
    let texts: Vec<_> = if ["matroska", "mp4", "mov", "webm"].contains(&mux) { m.texts.iter().collect() } else { vec![] };
    let drawn = if mux == "matroska" { &m.drawn[..] } else { &[] };
    for i in texts.iter().map(|t| t.0).chain(drawn.iter().copied()) {
        a.extend(s(&["-map", &format!("0:{i}")]));
    }
    for (n, t) in texts.iter().enumerate() {
        let c = match mux { "matroska" if t.1 == "mov_text" => "srt", "matroska" => "copy", "webm" => "webvtt", _ => "mov_text" };
        a.extend(s(&[&format!("-c:s:{n}"), c]));
    }
    for n in 0..drawn.len() {
        a.extend(s(&[&format!("-c:s:{}", texts.len() + n), "copy"]));
    }
    a.extend(s(&["-dn", "-map_metadata", "0", "-map_chapters", "0", "-max_muxing_queue_size", "4096"]));
    Some(a)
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
}
