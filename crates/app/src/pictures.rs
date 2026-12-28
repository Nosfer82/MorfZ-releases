//! Pictures, with ImageMagick: photos, camera RAW, drawings.
use crate::{engines, formats::Wish, media::Media};
use std::{ffi::OsString, path::Path, sync::atomic::AtomicBool, time::Duration};

/// What cameras write. It can only be read: nobody can make a real RAW out of a finished picture.
pub const RAW: &str = "3fr arw cr2 cr3 crw dcr dng erf fff iiq k25 kdc mdc mef mos mrw nef nrw orf pef raf raw rmf rw2 rwl sr2 srf srw sti x3f";
const OTHER: &str = "jpg jpeg jpe jfif png webp avif heic heif jxl jp2 j2k jpx tif tiff bmp dib gif ico cur psd psb tga exr hdr dds qoi svg svgz pcx ppm pgm pbm pam pnm sgi rgb xcf xpm xbm wbmp emf wmf pict cin dpx fits mng jng";
pub fn known(p: &Path) -> bool {
    p.extension().is_some_and(|e| { let e = e.to_string_lossy().to_lowercase(); RAW.split(' ').chain(OTHER.split(' ')).any(|k| k == e) })
}
/// The first picture in a file; a name of its own may hold brackets, which would be read as a choice.
fn first(p: &Path) -> OsString {
    let mut s = p.as_os_str().to_owned();
    s.push("[0]");
    s
}
pub fn read(p: &Path) -> Result<Media, String> {
    let out = engines::ask("magick", &["identify".as_ref(), "-ping".as_ref(), "-format".as_ref(), "%m|%w|%h|%[orientation]|%[colorspace]\n".as_ref(), first(p).as_os_str()], Duration::from_secs(40)).ok_or("unknown")?;
    let said = String::from_utf8_lossy(&out);
    let v: Vec<_> = said.lines().next().unwrap_or("").split('|').collect();
    let (Some(m), Some(Ok(w)), Some(Ok(h))) = (v.first(), v.get(1).map(|n| n.parse::<u32>()), v.get(2).map(|n| n.parse::<u32>())) else { return Err("unknown".into()) };
    let lying = matches!(v.get(3), Some(&("LeftTop" | "RightTop" | "RightBottom" | "LeftBottom")));
    let (wide, high) = if lying { (h, w) } else { (w, h) };
    Ok(Media { kind: "image".into(), video: m.to_lowercase(), container: v.get(4).unwrap_or(&"").to_string(), wide, high, bytes: p.metadata().map_or(0, |m| m.len()), ..Default::default() })
}
/// What ImageMagick is told. `side` is the longest side; 0 leaves the size.
pub fn recipe(id: &str, mux: &str, m: &Media, w: Wish, from: &Path, to: &Path) -> Vec<OsString> {
    let q = w.quality.min(2);
    let pages = ["tiff", "pdf"].contains(&id) && m.video.starts_with("tiff");
    let mut a: Vec<OsString> = vec![if pages { from.into() } else { first(from) }, "-auto-orient".into()];
    let mut put = |l: &[&str]| a.extend(l.iter().map(OsString::from));
    if w.side > 0 {
        put(&["-resize", &format!("{0}x{0}>", w.side)]);
    }
    if m.container.eq_ignore_ascii_case("cmyk") && !["tiff", "psd", "pdf"].contains(&id) {
        put(&["-colorspace", "sRGB"]);
    }
    if ["jpg", "bmp", "pdf"].contains(&id) {
        // They know nothing see-through; without this it would turn black.
        put(&["-background", "white", "-alpha", "remove", "-alpha", "off"]);
    }
    let n = |l: [&'static str; 3]| l[q];
    match id {
        "jpg" => put(&["-quality", n(["72", "86", "95"])]),
        "webp" => put(&["-quality", n(["70", "82", "92"]), "-define", "webp:method=6"]),
        "avif" => put(&["-quality", n(["45", "60", "78"])]),
        "jxl" => put(&["-quality", n(["75", "88", "96"])]),
        "jp2" => put(&["-quality", n(["35", "45", "60"])]),
        "png" => put(&["-quality", "95"]),
        "tiff" => put(&["-compress", "Zip"]),
        "pdf" => put(&["-compress", "JPEG", "-quality", n(["72", "86", "95"]), "-density", "150", "-units", "PixelsPerInch"]),
        "exr" => put(&["-colorspace", "RGB", "-compress", "Zip"]),
        "dds" => put(&["-define", "dds:compression=dxt5"]),
        "ico" => put(&["-background", "none", "-resize", "256x256", "-gravity", "center", "-extent", "256x256", "-define", "icon:auto-resize=256,128,64,48,32,16"]),
        _ => {}
    }
    let mut out = OsString::from(format!("{mux}:"));
    out.push(to);
    a.push(out);
    a
}
pub fn make(args: Vec<OsString>, stop: &AtomicBool) -> Result<(), String> {
    match engines::talk(engines::command("magick").args(args), Duration::from_secs(900), stop) {
        Some((true, ..)) => Ok(()),
        Some((_, _, e)) => Err(e),
        None => Err(String::new()),
    }
}
