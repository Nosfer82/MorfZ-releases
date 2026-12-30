# MorfZ

Turns films, sounds and pictures into other formats, and fetches them from links. Drop many different files together or paste links, choose a format for each kind or for a single file, and press Start. For Windows 10 and 11, 64-bit, in Greek and English.

*Μετατρέπει βίντεο, ήχο και εικόνες σε άλλες μορφές και τα κατεβάζει από λινκ, πολλά και διαφορετικά αρχεία μαζί.*

![MorfZ with several files](docs/pictures/window.png)

## Install

You need Windows 10 or 11 (64-bit).

1. Download **MorfZ-Setup.exe** from [Releases](../../releases/latest) and open it.
2. If Windows warns, press **More info**, then **Run anyway**: the program is not signed. No administrator password is needed.
3. Press **Install**. A shortcut appears on the desktop.
4. At the first start let it check the PC, about half a minute.

![The installer](docs/pictures/installer.png)

**Without installing:** download `MorfZ-portable.zip`, unpack all of `MorfZ-portable.zip` into a folder of its own and open `MorfZ.exe`. Its settings stay in the same folder.

**Update:** MorfZ tells you when a new version is out and installs it when you press Update; your settings stay. It asks GitHub once a day, and Settings can turn that off. A portable copy opens the page instead. **Remove:** Windows Settings > Apps > MorfZ.

*Εγκατάσταση: κατέβασε το MorfZ-Setup.exe από τα [Releases](../../releases/latest), άνοιξέ το και πάτησε «Εγκατάσταση». Αν τα Windows δείξουν προειδοποίηση, πάτησε «Περισσότερες πληροφορίες» και «Εκτέλεση ούτως ή άλλως». Την πρώτη φορά άφησέ το να ελέγξει τον υπολογιστή.*

## What it can do
- **18 formats for video, 12 for sound, 16 for pictures,** each with what speaks for and against it. New ones such as H.266 and APV are marked.
- **Reads** whatever FFmpeg and ImageMagick read: more than 350 kinds of films and sounds, HEIC, SVG, Photoshop files and the RAW files of cameras. Not films with copy protection (DRM).
- **Options** for all files or for a single one: cut out a piece by time or chapter, crop (also black bars by itself), rotate, flip, borders, filters against noise and interlacing, frame rate, HDR to SDR. Choose the sound tracks and set their loudness; choose, add or burn in subtitles, also old Greek ones that are not UTF-8.
- **Subtitles for a whole series:** mark all the subtitle files together and each goes to the video with the same name. The list shows on every video whether it will have one, before you start. Subtitles that a video has itself can stay beside yours or be left out with one tick.
- **One language for a whole series:** films with several sounds can keep only one, by its language, for all of them at once. A film without that language keeps all its sounds, and you see which before you start.
- **Links:** paste one or many from YouTube, Facebook, TikTok and the other sites that yt-dlp and gallery-dl know, also playlists. What already comes in the wanted format is not made again.
- **Your own account** for what only you can see: you sign in on the site's own page in a window of its own. MorfZ never sees the password, keeps only that site's cookies, locked to your Windows account, and uses them only where you press "With my account".
- **Checks your PC:** tries NVIDIA, Intel, AMD and the processor for real, suggests who does what, and you can change it.
- **Help inside:** press F1 for a guide in Greek and English. The same guide is `Manual.html` beside the program.
- **For AI agents:** `MorfZ.exe --mcp` is an MCP server: agents such as Claude can look at files and links, convert, download and stop, with nothing else to install and no open port. They cannot change or delete your files, and cannot use your sign-ins. In an agent's settings: `{"mcpServers": {"morfz": {"command": "C:\\path\\MorfZ.exe", "args": ["--mcp"]}}}`; the text with your own path is in Help.
- **Several files at once,** pause, stop, and a card that fails hands over to the processor.
- **Your files are only read.** Nothing is ever written over, and an unfinished file never gets a name.
- **HDR** stays where the format knows it, and is brought down properly where not. Subtitles, chapters and covers go along.

![What this PC can do](docs/pictures/check.png)

## Good to know
- Sites may limit or close accounts that download a lot.
- HEIC can be opened but not written; AVIF does the same job.
- Sites change often. When one stops working: Settings, Download tools, **Renew**. An update of MorfZ keeps the newer ones.
- One go takes at most 5000 files, 300 films of a list and 200 photos of an album, and says so when there were more.
- Google may refuse to let you sign in inside another program. Then "From a file…" takes a `cookies.txt` saved from your browser.
- AMD cards have not been tried on a real one yet.
- Quality levels were set with VMAF on one real film; other films may come out a little different.

## Licence and legal

Copyright (c) 2026 Nosfer82. MorfZ is free software under the [GNU General Public License](LICENSE), version 3 or later; the whole source code is on this page. The programs it starts and the parts inside it, with their licences and where their source code is, are in [docs/Licences.txt](docs/Licences.txt).

- **No warranty.** As far as the law allows, MorfZ is provided "as is", and its author is not liable for damage or lost data that comes from using it. Rights that the law gives you as a consumer stay as they are.
- **What you download is your responsibility.** Download only what is yours, what is free, or what the owner or the law allows. YouTube, Facebook, TikTok and others do not allow downloads in their terms, except where they offer them. MorfZ does not open films with copy protection (DRM).
- **Privacy.** Your files never leave the PC. A link goes to its own site, as in a browser. MorfZ has no account and counts no users. Once a day it asks GitHub whether there is a new version, which Settings can turn off. If you sign in on a site, only that site's cookies are kept, locked to your Windows account.
- **Names and trademarks.** Windows, YouTube, Facebook, TikTok, NVIDIA, Intel, AMD, FFmpeg and other names belong to their owners. They are named only to say what MorfZ works with. MorfZ is not made by, connected with or approved by any of them.

*Το MorfZ είναι δωρεάν και παρέχεται «ως έχει», χωρίς εγγύηση, στο μέτρο που το επιτρέπει ο νόμος. Κατέβαζε μόνο ό,τι είναι δικό σου ή επιτρέπεται. Τα ονόματα και τα σήματα ανήκουν στους κατόχους τους· δεν υπάρχει σχέση ή έγκριση από αυτούς.*

## For development
Rust, Tauri 2 and FFmpeg. GPL 3.

| Do | How |
|---|---|
| Engines | into `engines`: the `bin` of `ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip` from [BtbN](https://github.com/BtbN/FFmpeg-Builds) without `ffplay.exe`, `magick.exe`, `*.xml` and `sRGB.icc` (with `tools/policy.xml` in the place of its `policy.xml`; `pack.sh` puts it there) of the portable [ImageMagick](https://github.com/ImageMagick/ImageMagick/releases) Q16-HDRI, `deno.exe`, `gallery-dl.exe`, and `yt-dlp_win.zip` unpacked in `engines/yt-dlp` |
| Licences | `python tools/licences.py` after a change of the crates; `docs/PARTS.txt` is its first part |
| Unit tests | `cargo test` with `MORFZ_ENGINES` set to that folder (samples in `E:\study\samples`) |
| Window tests | `cargo build --profile quick`, then `node tools/window_test.mjs [folder for pictures]`; `REAL=1` also uses the mouse and the real sites |
| Agent tests | `node tools/mcp_test.mjs [MorfZ.exe]`; `REAL=1` also asks YouTube |
| Installer, portable, zip | `sh tools/pack.sh`, then `node tools/setup_test.mjs` |

`formats.rs` how each format is made, `ui/formats.js` what is said about it, `check.rs` the PC check, `jobs.rs` the queue, `halves.rs` clearing away after a crash, `media.rs` what is in a file, `pictures.rs` ImageMagick, `links.rs` yt-dlp and gallery-dl, `accounts.rs` signing in, `engines.rs` starting them all, `agent.rs` the tools for agents, `mcp.rs` the protocol (the same in every app), `ui/help-text.js` the guide.
