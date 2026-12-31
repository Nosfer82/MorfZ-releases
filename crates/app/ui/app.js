import { h, sheet, choose } from './dom.js';
import { t, speak, pick } from './words.js';
import { line, win as winIcon } from './icons.js';
import { FORMATS } from './formats.js';
import { look as newer } from './update.js';
import { countOpts, langName, normalizeOpts, openOptions } from './options.js';
import { langOf, soundPlan } from './sounds.js';
import { subPlan, withSub } from './subs.js';
import { openHelp } from './help.js';

const invoke = (n, a) => window.__TAURI__.core.invoke(n, a), on = (n, f) => window.__TAURI__.event.listen(n, e => f(e.payload)), win = window.__TAURI__.window.getCurrentWindow(), $ = s => document.querySelector(s);
/** What the user chose. `devices` holds only what differs from the suggestion. */
const set = { language: '', theme: '', glass: 'tinted', video: 'mp4_h264', audio: 'mp3', image: 'jpg', quality: 1, height: 0, side: 0, told: false, folder: '', rank: 'balanced', devices: {}, together: 0, asked: false, updates: true, looked: 0, skipped: '', opts: {} };
const keep = { set, save: () => save(), busy: () => S.running, close: async () => { await saveNow(); await new Promise(r => setTimeout(r, 900)); invoke('exit'); } };
const S = { list: [], next: 1, shown: 'all', tab: 'video', on: null, every: false, running: false, held: false, check: null, advice: null, version: '', codecs: {}, accounts: [], downloads: '' };
const base = p => p.split(/[\\/]/).filter(Boolean).pop() ?? p, nameOf = id => pick(FORMATS[id].name);
const persistableOpts = o => {
  if (!o || typeof o !== 'object') return {};
  const copy = { ...o };
  for (const k of ['start', 'end', 'sub_ext', 'sub_burn', 'sub_only', 'sound_keep', 'audio_tracks', 'sub_tracks', 'sub_default', 'sub_burn_track']) delete copy[k];
  return copy;
};
let saving; const save = () => { clearTimeout(saving); saving = setTimeout(saveNow, 250); }, saveNow = () => { clearTimeout(saving); return invoke('save', { value: { ...set, opts: persistableOpts(set.opts) } }).catch(e => console.warn(e)); };
/** What must not be missed stays for a while, also when other words come after it. */
let quiet, kept = []; const say = (text, ms = 4500, must = false) => { const s = $('#say'); if (must && !kept.includes(text)) kept.push(text); s.textContent = (must ? kept : [...kept, text]).join(' · '); s.hidden = false; clearTimeout(quiet); quiet = setTimeout(() => { s.hidden = true; kept = []; }, kept.length ? Math.max(ms, 15000) : ms); };
const clock = s => { s = Math.round(s); const p = n => String(n).padStart(2, '0'); return s >= 3600 ? `${Math.floor(s / 3600)}:${p(Math.floor(s / 60) % 60)}:${p(s % 60)}` : `${Math.floor(s / 60)}:${p(s % 60)}`; };
export const size = b => { const u = ['B', 'KB', 'MB', 'GB', 'TB']; let n = 0; while (b >= 1000 && n < 4) { b /= 1024; n++; } return new Intl.NumberFormat(document.documentElement.lang, { maximumFractionDigits: b < 10 && n ? 1 : 0 }).format(b) + ' ' + u[n]; };
const CODEC = { h264: 'H.264', hevc: 'HEVC', av1: 'AV1', vp9: 'VP9', vvc: 'H.266', mpeg2video: 'MPEG-2', mpeg4: 'MPEG-4', prores: 'ProRes', aac: 'AAC', mp3: 'MP3', opus: 'Opus', flac: 'FLAC', vorbis: 'Vorbis', ac3: 'AC3' };
function about(m, l) {
  if (l) return [/^(generic|directlink|)$/i.test(l.site) ? new URL(l.url).hostname : l.site.replace(/Tab$/, '').replace(/^\w/, c => c.toUpperCase()).replace('Youtube', 'YouTube').replace('Wikimediacommons', 'Wikimedia'), l.count > 1 ? t('n_photos', l.count) : '', m.wide && m.high ? `${m.wide} × ${m.high}` : '', m.duration ? clock(m.duration) : ''].filter(Boolean).join(', ');
  const codec = c => CODEC[c] ?? (c.startsWith('pcm') ? 'PCM' : c.toUpperCase()), many = m.channels === 1 ? t('mono') : m.channels === 2 ? t('stereo') : m.channels === 6 ? '5.1' : m.channels === 8 ? '7.1' : '';
  return (m.kind === 'audio' ? [codec(m.audio), m.rate && `${m.rate / 1000} kHz`, many] : [`${m.wide} × ${m.high}`, m.kind === 'video' && codec(m.video), m.hdr && 'HDR']).concat(m.duration && m.kind !== 'image' ? clock(m.duration) : null, size(m.bytes)).filter(Boolean).join(', ');
}
/** The format of a file: its own, or the one of its kind. */
const target = f => f.format ?? set[f.media.kind], can = f => f.media && f.state !== 'done', busy = f => f.state === 'waiting' || f.state === 'running';
const deviceOf = id => { const c = S.codecs[id]; return set.devices[c] ?? S.advice?.[set.rank]?.[c] ?? 'cpu'; };
const seg = (items, now, go, name) => h('div', { class: 'seg', role: 'group', 'aria-label': name }, items.map(([v, text]) => h('button', { type: 'button', 'aria-pressed': String(v === now), onclick: () => go(v) }, text)));

const shows = (f, k) => k === 'all' || (k === 'links' ? !!f.url : f.media?.kind === k);
function side() {
  const n = k => S.list.filter(f => shows(f, k)).length, nav = (id, icon) => h('button', { class: 'nav' + (S.shown === id ? ' on' : ''), title: t(id), onclick: () => { S.shown = id; draw(); } }, line(icon), h('span', {}, t(id)), n(id) ? h('em', {}, n(id)) : null);
  const ready = (id, go) => h('button', { class: 'nav', title: t(id), disabled: S.running, onclick: () => { Object.assign(set, go); S.list.forEach(f => { if (!busy(f)) f.format = go.each?.[f.media?.kind] ?? null; }); delete set.each; S.on = null; S.tab = go.each ? 'audio' : 'video'; save(); draw(); say(t(id) + ': ' + (go.each ? nameOf(set.audio) : `${nameOf(set.video)}, ${set.height ? set.height + 'p' : t('h0')}`)); } }, line(id), h('span', {}, t(id)));
  $('#side').replaceChildren(h('div', { class: 'scroll' }, h('h2', {}, t('files')), nav('all', 'all'), nav('video', 'video'), nav('audio', 'audio'), nav('image', 'image'), nav('links', 'links'), h('h2', {}, t('ready')), ready('phone', { video: 'mp4_h264', audio: 'm4a', image: 'jpg', quality: 1, height: 1080, side: 0 }), ready('tv', { video: 'mp4_h264', audio: 'mp3', image: 'jpg', quality: 2, height: 0, side: 3840 }), ready('message', { video: 'mp4_h264', audio: 'm4a', image: 'jpg', quality: 0, height: 480, side: 1600 }), ready('sound', { each: { video: set.audio, audio: null } })), h('button', { class: 'nav', title: t('settings'), onclick: settings }, line('gear'), h('span', {}, t('settings'))), h('button', { class: 'nav', id: 'help', title: t('help') + ' (F1)', onclick: help }, line('help'), h('span', {}, t('help'))));
}
function bar() {
  const n = S.list.length, done = S.list.filter(f => f.state === 'done').length, open = S.list.some(f => can(f) && !busy(f)), b = (icon, word, go, off) => h('button', { onclick: go, disabled: off, title: t(word) }, line(icon), h('span', { class: 'word' }, t(word)));
  $('#bar').replaceChildren(h('div', { class: 'title', 'data-tauri-drag-region': true }, h('h1', {}, t('title')), h('p', {}, [n === 1 ? t('one_file') : n ? t('n_files', n) : '', done ? t('n_done', done) : ''].filter(Boolean).join(', '))),
    h('div', { class: 'pill' }, b('add', 'add', () => pickFiles(false)), b('folder', 'folder', () => pickFiles(true)), b('clear', 'clear', clear, !S.list.some(f => !busy(f)))),
    ...(S.running ? [h('div', { class: 'pill' }, b(S.held ? 'go' : 'hold', S.held ? 'go_on' : 'hold', hold)), h('button', { class: 'go', onclick: () => stop() }, line('stop'), t('stop'))] : [h('button', { class: 'go', id: 'go', disabled: !open, onclick: () => go() }, line('go'), t('go'))]),
    h('div', { class: 'wins' }, h('button', { 'aria-label': t('min'), onclick: () => win.minimize() }, winIcon('min')), h('button', { 'aria-label': t('max'), onclick: () => win.toggleMaximize() }, winIcon('max')), h('button', { 'aria-label': t('close'), onclick: () => win.close() }, winIcon('close'))));
}
const failed = e => { const [k, ...more] = e.split('|'); return [t('e_' + k), more.join(' ').trim()]; };
function status(f) {
  const word = (text, go) => h('button', { onclick: e => { e.stopPropagation(); go(); } }, text), site = f.url && siteOf(f.url), login = f.error?.startsWith('login') && site && !f.account;
  if (login) return [word(t('with_mine'), () => mine(f))]; if (!f.media) return [f.error ? word(t('again'), () => lookAgain(f)) : t('looking')];
  if (f.state === 'running') return [S.held ? t('held') : f.coming ? t('coming', Math.floor(f.share * 100)) : `${Math.floor(f.share * 100)}%`, f.coming ? f.speed > 0 && !S.held ? ` · ${size(f.speed)}/s` : '' : !S.held && f.speed > 0 && f.share > .01 && f.media.duration ? ` · ${t('left', clock(f.media.duration * (1 - f.share) / f.speed))}` : '', h('div', { class: 'meter' }, h('i', { style: `width:${f.share * 100}%` }))];
  if (f.state === 'waiting') return [t('waiting')]; if (f.state === 'stopped') return [t('stopped')];
  if (f.state === 'done') return [h('button', { class: 'good', title: t('show') + ': ' + f.out, onclick: e => { e.stopPropagation(); invoke('show_item', { path: f.out }); } }, `✓ ${size(f.bytes)}`)];
  if (f.error) return [h('button', { onclick: e => { e.stopPropagation(); go([f]); } }, t('again'))]; return [''];
}
/** What Start will do about subtitles, seen before it is pressed. */
function subMark(f) {
  if (!f.media) return null; const m = subPlan(f.media, target(f), FORMATS[target(f)].kind, optsOf(f)); if (!m) return null; const word = t('mark_' + m.how) + (m.own ? ` ${t('mark_and_own')}` : ''), names = m.names.map(n => n || t('mark_track')).join(', ');
  return h('button', { class: 'mark ' + m.how, title: `${word}: ${names}`, 'aria-label': `${word}: ${names}`, disabled: busy(f), onclick: e => { e.stopPropagation(); S.on = f.id; S.tab = FORMATS[target(f)].kind; draw(); optionsFor(f, 'sub'); } }, word);
}
/** Quieter: sounds of the film that will not be there. */
function soundMark(f) {
  const p = f.media && soundPlan(f.media, target(f), FORMATS[target(f)].kind, optsOf(f)); if (!p) return null;
  const all = f.media.audio_tracks, say = x => langOf(x.lang) ? langName(langOf(x.lang)) : t('snd_no', all.indexOf(x) + 1), word = !p.kept.length ? t('mark_mute') : p.kept.length === 1 ? t('mark_sound', say(p.kept[0])) : t('mark_sounds', p.kept.length, p.all), more = p.kept.map(x => [say(x), x.title].filter(Boolean).join(' ')).join(', ');
  return h('button', { class: 'mark own sound', title: more ? `${word} (${more})` : word, disabled: busy(f), onclick: e => { e.stopPropagation(); S.on = f.id; S.tab = FORMATS[target(f)].kind; draw(); optionsFor(f, 'aud'); } }, word);
}
function row(f) {
  const m = f.media, bad = f.error && failed(f.error), e = h('div', { class: 'it' + (S.on === f.id ? ' on' : ''), tabindex: 0, role: 'button', 'aria-pressed': String(S.on === f.id), 'data-id': f.id, title: f.url ?? f.path },
    h('div', { class: 'th ' + (m?.kind ?? 'none') + (f.url ? ' link' : '') }, line(m?.kind ?? (f.url ? 'links' : 'all'))), h('div', {}, h('p', {}, f.link?.title ?? (f.url || base(f.path))), h('div', { class: 'under' }, subMark(f), soundMark(f), h('small', bad ? { class: 'bad', title: bad[1] } : {}, bad ? bad[0] : !m ? '' : about(m, f.link) + (f.account ? ` · ${t('mine')}` : '')))),
    m ? h('span', { class: 'to' + (f.format ? ' own' : '') }, nameOf(target(f))) : h('span'), h('div', { class: 'st' }, status(f)), h('button', { class: 'kill', title: t(busy(f) ? 'stop' : 'remove'), 'aria-label': t(busy(f) ? 'stop' : 'remove'), onclick: x => { x.stopPropagation(); if (busy(f)) stop(f.id); else { S.list = S.list.filter(y => y !== f); if (S.on === f.id) S.on = null; draw(); } } }, line('x')));
  const chosen = () => { if (!m) return; S.on = S.on === f.id ? null : f.id; draw(); }; e.onclick = chosen; e.onkeydown = x => { if (x.target === e && ['Enter', ' '].includes(x.key)) { x.preventDefault(); chosen(); $(`.it[data-id="${f.id}"]`)?.focus(); } if (x.target === e && x.key === 'Delete' && !busy(f)) e.querySelector('.kill').click(); }; return e;
}
function list() {
  const l = S.list.filter(f => shows(f, S.shown)), top = $('.its')?.scrollTop ?? 0, box = h('div', { class: 'its scroll' }, l.map(row));
  const field = $('#link') ?? linkBar(); if (!field.isConnected) $('#files').append(field); field.querySelector('input').placeholder = t('link_here'); field.querySelector('button').textContent = t('paste');
  const rest = [S.list.length ? box : h('div', { class: 'its' }, h('div', { class: 'empty' }, line('video'), h('h2', {}, t('drop')), h('p', {}, t('drop_how')), h('div', { class: 'row2' }, h('button', { class: 'btn main', onclick: () => pickFiles(false) }, t('add') + '…'), h('button', { class: 'btn', onclick: () => pickFiles(true) }, t('folder') + '…')))),
    h('div', { class: 'foot' }, h('span', {}, t('to') + ':'), h('b', { title: set.folder || S.downloads }, set.folder || t(S.list.some(f => f.url) ? 'beside_links' : 'beside')), h('button', { class: 'cp', onclick: place }, t('change')), set.folder ? h('button', { class: 'cp', onclick: () => { set.folder = ''; save(); draw(); } }, t('beside')) : null)]; [...$('#files').children].forEach(e => { if (e !== field) e.remove(); }); $('#files').append(...rest); box.scrollTop = top;
}
/** Only what moves, many times a second. */
function tick(f) { const e = $(`.it[data-id="${f.id}"] .st`); if (e) e.replaceChildren(...status(f)); const l = S.list.filter(busy), all = S.batch ?? []; win.setProgressBar(l.length ? { status: S.held ? 'paused' : 'normal', progress: Math.floor(all.reduce((a, x) => a + (busy(x) ? x.share ?? 0 : 1), 0) / Math.max(1, all.length) * 100) } : { status: 'none' }).catch(() => {}); }
/** What counts for a file: its own options or the general ones, with the subtitle that it was given. */
const optsOf = f => withSub(f.opts ?? set.opts ?? {}, f.sub);
const bare = o => ({ ...normalizeOpts(o), sub_ext: null, sub_burn: false, sub_burn_track: null, sub_only: false });
/** Only another subtitle does not cut a file off from the general options. */
function ownOpts(f, next) { if (!f.opts && !next.sub_burn_track && !set.opts?.sub_ext && JSON.stringify(bare(next)) === JSON.stringify(bare(f.sub ? optsOf(f) : set.opts))) { f.sub = next.sub_ext ? { path: next.sub_ext, burn: next.sub_burn, only: next.sub_only } : null; return; } f.sub = null; f.opts = (countOpts(next) || countOpts(set.opts)) ? next : null; }
/** To each film its own subtitle; what else was set for it stays. */
function giveSubs(l) { for (const { id, sub } of l) { const x = S.list.find(y => y.id === id); if (!x || busy(x)) continue; x.sub = sub; if (x.opts?.sub_ext) x.opts = { ...x.opts, sub_ext: null, sub_burn: false, sub_only: false }; x.state = null; x.error = null; } }
/** The options window, for one file or for all; `at` is the tab that it opens with. */
const optionsFor = (f, at) => openOptions({ file: f ?? null, format: f ? target(f) : set[S.tab], opts: f ? optsOf(f) : (set.opts ?? {}), at, invoke, heard: f ? [] : S.list.filter(x => x.media?.audio_tracks?.length && !busy(x)).map(x => ({ name: x.link?.title ?? base(x.path), tracks: x.media.audio_tracks, own: !!x.opts })), videos: f ? [] : S.list.filter(x => x.media?.kind === 'video' && !busy(x) && FORMATS[target(x)].kind === 'video').map(x => ({ id: x.id, path: x.path || null, name: x.link?.title ?? '', own: x.media.sub_tracks?.length > 0, copy: target(x) === 'copy', sub: x.sub ?? (x.opts?.sub_ext ? { path: x.opts.sub_ext, burn: x.opts.sub_burn, only: x.opts.sub_only } : null) })), onSave: (next, subs) => { if (f) { ownOpts(f, next); if (!busy(f)) { f.state = null; f.error = null; } } else { giveSubs(subs); set.opts = next; S.list.forEach(x => { if (!x.opts && !busy(x)) { x.state = null; x.error = null; } }); save(); } draw(); } });
const LOST = /mp3|aac|opus|vorbis|wma|ac3|amr/, WHOLE = ['flac', 'alac', 'wav', 'aiff', 'wv'];
function panel() {
  const f = S.list.find(x => x.id === S.on), kind = S.tab, now = f ? target(f) : set[kind], scroll = $('.fms')?.scrollTop ?? 0, sameTab = $('#det').dataset.tab === kind + S.every;
  const take = id => { if (f) { f.format = id === set[f.media.kind] ? null : id; if (!busy(f)) { f.state = null; f.error = null; } } else { set[kind] = id; S.list.forEach(x => { if (x.media?.kind === kind && !x.format && !busy(x)) { x.state = null; x.error = null; } }); save(); } draw(); };
  const ids = Object.keys(FORMATS).filter(id => FORMATS[id].kind === kind), some = S.every ? ids : ids.filter(id => FORMATS[id].top || id === now), first = ids[0];
  const card = id => { const x = FORMATS[id]; return h('button', { class: 'fm', 'data-format': id, 'aria-pressed': String(id === now), disabled: f && busy(f), onclick: () => take(id) }, h('b', {}, nameOf(id), x.fresh ? h('em', { class: 'fresh' }, t('fresh')) : id === first ? h('em', {}, t('best')) : null), h('span', {}, pick(x.pro)), h('span', {}, pick(x.con))); };
  const warn = f && WHOLE.includes(now) && LOST.test(f.media.audio), film = FORMATS[now].kind === 'video', photo = FORMATS[now].kind === 'image', free = now === 'copy' || now === 'mkv_ffv1' || WHOLE.includes(now) || photo && !['jpg', 'webp', 'avif', 'jxl', 'jp2', 'pdf'].includes(now);
  const effOpts = f ? optsOf(f) : (set.opts ?? {}), optCount = countOpts(effOpts);
  const optBtn = (film || kind === 'audio') ? h('button', { class: 'opt-btn' + (optCount ? ' own' : ''), disabled: f && busy(f), onclick: () => optionsFor(f) }, line('sliders'), h('span', {}, t('options')), optCount ? h('em', {}, String(optCount)) : null) : null;
  $('#det').dataset.tab = kind + S.every; $('#det').replaceChildren(...[h('h2', {}, f ? t('f_one') : t('f_' + kind)), !f || f.media.kind === 'video' ? seg([['video', t('video')], ['audio', t(f ? 'sound' : 'audio')], ...(f ? [] : [['image', t('image')]])], kind, v => { S.tab = v; if (f) take(v === f.media.kind ? set[v] : set.audio); else draw(); }, t('files')) : null,
    f?.format ? h('button', { class: 'btn small', onclick: () => { f.format = null; S.tab = f.media.kind; draw(); } }, t('f_as')) : null, warn ? h('div', { class: 'warnbox', style: 'margin:0' }, t('lossless_no')) : null,
    h('div', { class: 'fms scroll' }, some.map(card), h('button', { class: 'fm more', onclick: () => { S.every = !S.every; draw(); } }, S.every ? t('fewer') : t('every', ids.length))),
    optBtn,
    free ? null : h('div', { class: 'opt' }, h('span', {}, t('quality')), seg([0, 1, 2].map(q => [q, t('q' + q)]), set.quality, q => { set.quality = q; save(); draw(); }, t('quality'))),
    film && now !== 'copy' && now !== 'mkv_ffv1' ? h('label', { class: 'opt' }, h('span', {}, t('height')), select([[0, t('h0')], ...[2160, 1440, 1080, 720, 480, 360].map(x => [x, x + 'p'])], set.height, v => { set.height = +v; save(); draw(); })) : null,
    photo && now !== 'ico' ? h('label', { class: 'opt' }, h('span', {}, t('longest')), select([[0, t('h0')], ...[3840, 2560, 1920, 1600, 1280, 800].map(x => [x, x + ' px'])], set.side, v => { set.side = +v; save(); draw(); })) : null].filter(Boolean)); if (sameTab) $('.fms').scrollTop = scroll;
}
const select = (o, now, go) => { const s = h('select', { class: 'in' }, o.map(([v, text]) => h('option', { value: v }, text))); s.value = String(now); s.onchange = () => go(s.value); return s; };
let due; function draw() { due ??= requestAnimationFrame(() => { due = null; const f = S.list.find(x => x.id === S.on); if (f) S.tab = FORMATS[target(f)].kind; side(); bar(); list(); panel(); }); }

async function pickFiles(folder) { const l = await invoke('choose', { folder }); if (l.length) add(l); }
async function place() { const [d] = await invoke('choose', { folder: true }); if (d) { set.folder = d; save(); draw(); } }
const SITES = { youtube: 'YouTube', facebook: 'Facebook', tiktok: 'TikTok', instagram: 'Instagram' }, siteOf = u => { try { const n = new URL(u).hostname.toLowerCase(), is = d => n === d || n.endsWith('.' + d); return is('youtube.com') || is('youtu.be') ? 'youtube' : is('facebook.com') || is('fb.watch') || is('fb.com') ? 'facebook' : is('tiktok.com') ? 'tiktok' : is('instagram.com') ? 'instagram' : null; } catch { return null; } };
/** The place for links; it stays the same while everything round it is drawn anew. */
function linkBar() {
  const i = h('input', { type: 'text', spellcheck: 'false', 'aria-label': 'link' }), take = text => { if (links(text)) i.value = ''; else if (text.trim()) say(t('no_link')); };
  i.onkeydown = e => { if (e.key === 'Enter') take(i.value); }; i.onpaste = e => { const text = e.clipboardData.getData('text'); if (/https?:|www\./.test(text)) { e.preventDefault(); take(text); } };
  return h('div', { id: 'link', onclick: e => { if (!e.target.closest('button')) i.focus(); } }, line('links'), i, h('button', { class: 'btn', onclick: async () => { if (i.value.trim()) return take(i.value); const text = await navigator.clipboard.readText().catch(() => ''); if (text.trim()) take(text); else { i.focus(); say(t('no_link')); } } }));
}
/** Every address in a text; each is looked up by itself. */
export function links(text) {
  const l = [...new Set((text.match(/(?:https?:\/\/|www\.)[^\s"'<>]+/gi) ?? []).map(u => u.replace(/[),.;]+$/, '')))].slice(0, 100); if (!l.length) return 0;
  for (const url of l) { if (S.list.some(f => f.url === url)) { say(t('twice')); continue; } const f = { id: S.next++, path: '', url, media: null, format: null, account: false }; S.list.push(f); lookAgain(f); }
  if (!set.told) { set.told = true; save(); say(t('rights'), 9000); } draw(); return l.length;
}
function lookAgain(f) { f.error = null; f.state = null; f.media = null; draw(); invoke('look', { id: f.id, url: f.url, account: f.account }); }
/** Only after this click is the user's account used for a file. */
async function mine(f) { const site = siteOf(f.url); if (!S.accounts.includes(site)) { S.wants = f; accounts(site); return; } f.account = true; lookAgain(f); }
on('found', x => {
  const f = S.list.find(y => y.id === x.id); if (!f) return; if (x.error) { f.error = x.error; return draw(); }
  const all = x.list.filter((y, n) => !S.list.some(z => z !== f && z.url === y.url) || !n).map((y, n) => ({ id: n ? S.next++ : f.id, path: '', url: x.list.length > 1 || !y.url ? y.url : f.url, link: y, media: { kind: y.kind, duration: y.duration, wide: y.wide, high: y.high, bytes: 0, video: '', audio: '' }, format: null, account: f.account }));
  S.list.splice(S.list.indexOf(f), 1, ...all); if (S.list.length === all.length) S.tab = all[0].media.kind; if (x.more) say(x.list[0].kind === 'image' ? t('more_photos', 200) : t('more_films', 300), 0, true); else if (x.list.length > 1) say(t('n_found', x.list.length)); draw();
});
/** Signing in and out. The password is typed on the site's own page. */
function accounts(only) {
  return sheet(close => { const box = h('div', { class: 'accs' }), bad = h('p', { class: 'bad' }), fill = () => box.replaceChildren(...Object.keys(SITES).filter(s => !only || s === only).map(s => { const is = S.accounts.includes(s); return h('div', { class: 'acc', 'data-site': s }, h('b', {}, SITES[s]), h('span', { class: is ? 'good' : '' }, t(is ? 'signed' : 'not_signed')), is ? h('button', { class: 'btn small', onclick: async () => { S.accounts = await invoke('sign_out', { site: s }); fill(); } }, t('sign_out')) : [h('button', { class: 'btn small', onclick: () => { bad.textContent = ''; invoke('sign_in', { site: s }).catch(e => { bad.textContent = e; }); } }, t('sign_in')), h('button', { class: 'btn small', title: t('cookie_how'), onclick: async () => { bad.textContent = ''; try { S.accounts = await invoke('cookie_file', { site: s }); heard(); } catch (e) { bad.textContent = t(e === 'lock' ? 'acc_lock' : 'cookie_bad'); } } }, t('cookie_file'))]); }));
    const heard = () => { fill(); const f = S.wants; if (f && S.accounts.includes(siteOf(f.url))) { S.wants = null; f.account = true; lookAgain(f); close(); } }; S.hearAccount = x => { S.accounts = x.signed; heard(); if (x.error) bad.textContent = t('acc_lock'); else if (!x.signed.includes(x.site)) bad.textContent = t('not_yet'); }; fill();
    return [h('h2', {}, t('accounts')), h('p', {}, t('acc_how')), box, bad, h('p', { class: 'note' }, t('acc_risk')), h('div', { class: 'end' }, h('button', { class: 'btn main', autofocus: true, onclick: () => close() }, t('close')))]; }, true).then(() => { S.hearAccount = null; S.wants = null; });
}
on('account', x => { if (S.hearAccount) return S.hearAccount(x); S.accounts = x.signed; if (x.error) say(t('acc_lock'), 9000); });
/** Files are shown as soon as they have been read. */
async function add(paths) { const first = S.next; S.next += 5001; S.pending = { n: 0, good: 0 }; const [n, more] = await invoke('add', { paths, first }); if (more) say(t('more_files', n), 0, true); if (!n) say(t('none_in')); else S.pending.of = n; }
function clear() { S.list = S.list.filter(busy); S.on = null; draw(); }
async function go(some) {
  const l = (some ?? S.list).filter(f => can(f) && !busy(f)); if (!l.length) return; S.held = false; S.running = true; S.batch = [...(S.batch ?? []).filter(busy), ...l];
  for (const f of l) Object.assign(f, { state: 'waiting', share: 0, speed: 0, error: null, sent: f.opts ? null : { ...set.opts } });
  draw();
  try {
    await invoke('go', { jobs: l.map(f => ({ id: f.id, path: f.path, format: target(f), device: deviceOf(target(f)), wish: { quality: set.quality, height: set.height, side: set.side, slow: set.rank === 'small', opts: optsOf(f) }, folder: set.folder || null, link: f.url ? { url: f.url, title: f.link.title, image: f.media.kind === 'image', count: Math.max(1, f.link.count), account: f.account } : null })), most: set.together || S.advice?.together || 2 });
  } catch (e) {
    for (const f of l) { f.state = null; f.error = 'failed|' + String(e); }
    S.running = S.list.some(busy);
    draw();
    say(t('e_failed'));
  }
}
/** The general time cut ends with the queue. A file that was not made keeps it as its own, so that "Again" makes the same piece. */
const keepCut = f => { if (!f.opts && (f.sent?.start != null || f.sent?.end != null)) f.opts = f.sent; };
async function stop(id = null) { const gone = await invoke('stop', { id }); for (const f of S.list) if (gone.includes(f.id)) { f.state = 'stopped'; keepCut(f); } if (id == null) S.held = false; if (!S.list.some(busy)) S.running = false; draw(); }
async function hold() { S.held = !S.held; await invoke('hold', { on: S.held }); S.list.filter(f => f.state === 'running').forEach(tick); draw(); }

const DEVICE = { nvidia: 'NVIDIA', intel: 'Intel', amd: 'AMD' }, deviceName = d => DEVICE[d] ?? t('cpu'), hasCheck = () => !!S.check?.speeds && Object.keys(S.check.speeds).length > 0;
/** Tries the PC, and then shows who does what. The first time the user is asked before. */
export async function checkPc(ask) {
  const r = hasCheck() && !ask ? 'done' : await sheet(close => {
    const meter = h('div', { class: 'meter', hidden: true }, h('i')), what = h('p', {}, t('c_why')), start = h('button', { class: 'btn main', onclick: () => { start.disabled = true; meter.hidden = false; invoke('check_pc'); } }, t('c_go')), end = h('button', { class: 'btn', onclick: () => { invoke('stop_check'); close(); } }, t('c_later'));
    S.hearCheck = c => { if (c.share != null) { meter.firstChild.style.width = c.share * 100 + '%'; what.textContent = c.codec ? t('c_now', CODEC[c.codec], c.device === 'cpu' ? t('cpu') : S.cardNames?.[c.device] ?? deviceName(c.device)) : t('c_film'); } else if (c.done) { S.check = c.done; close('done'); } else { start.disabled = false; meter.hidden = true; what.textContent = t('c_bad'); } };
    if (ask === 'now') queueMicrotask(() => start.click()); return [h('h2', {}, t('c_title')), what, meter, h('div', { class: 'end' }, end, start)];
  });
  S.hearCheck = null; set.asked = true; save(); if (r !== 'done') return; S.advice = await invoke('advice', { check: S.check }); draw();
  const again = await sheet((close, d) => { d.classList.add('pc'); const box = h('div', { style: 'display:grid;gap:14px' }), fill = () => box.replaceChildren(...table(fill)); fill(); return [h('h2', {}, t('c_done')), h('p', {}, t('c_how')), box, h('p', {}, t('c_note')), h('div', { class: 'end' }, h('button', { class: 'btn', onclick: () => close('again') }, t('c_again')), h('button', { class: 'btn main', autofocus: true, onclick: () => close() }, t('c_ok')))]; }); if (again) checkPc('now');
}
function table(fill) {
  const c = S.check, who = [...Object.keys(DEVICE).filter(d => c.cards[d]), 'cpu'], short = n => n.replace(/^NVIDIA GeForce /, '').replace(/\(R\)|\(TM\)|Graphics/g, '').replace(/^AMD |^Intel /, '').replace(/\s+/g, ' ').trim();
  const line = k => { const l = c.speeds[k] ?? {}, top = Math.max(0, ...Object.values(l)), best = S.advice[set.rank][k]; return h('tr', {}, h('td', {}, CODEC[k], h('small', {}, t(k))), who.map(d => h('td', { class: !l[d] ? 'no' : l[d] === top ? 'top' : '' }, l[d] ? t('fps', l[d]) : t('c_none'))), h('td', {}, select(who.filter(d => l[d] || d === 'cpu').map(d => [d, d === best ? t('suggested', deviceName(d)) : deviceName(d)]), set.devices[k] ?? best, v => { if (v === best) delete set.devices[k]; else set.devices[k] = v; save(); }))); };
  return [h('table', {}, h('tr', {}, h('th', {}, t('c_job')), who.map(d => h('th', { title: d === 'cpu' ? c.cpu : c.cards[d] }, d === 'cpu' ? t('cpu') : `${DEVICE[d]} ${short(c.cards[d])}`)), h('th', {}, t('c_who'))), ['h264', 'hevc', 'av1'].map(line)),
    h('div', { class: 'f' }, h('span', { class: 'lab' }, t('rank')), seg(['fast', 'balanced', 'small'].map(k => [k, t(k)]), set.rank, v => { set.rank = v; set.devices = {}; save(); fill(); }, t('rank'))), h('div', { class: 'f' }, h('span', { class: 'lab' }, t('together')), seg([1, 2, 3, 4].map(n => [n, n === S.advice.together ? t('suggested', n) : n]), set.together || S.advice.together, v => { set.together = v === S.advice.together ? 0 : v; save(); fill(); }, t('together')))];
}
function settings() {
  return sheet(close => { const again = () => { save(); dress(); close(); settings(); }, f = (word, x) => h('div', { class: 'f' }, h('span', { class: 'lab' }, t(word)), x), s = (k, items) => seg(items, set[k], v => { set[k] = v; again(); }, k);
    return [h('h2', {}, t('settings')), f('language', s('language', [['', t('as_windows')], ['el', 'Ελληνικά'], ['en', 'English']])), f('look', s('theme', [['', t('as_windows')], ['light', t('light')], ['dark', t('dark')]])), f('glass', s('glass', [['tinted', t('tinted')], ['clear', t('clear_glass')], ['solid', t('solid')]])), f('pc', h('button', { class: 'btn', onclick: () => { close(); checkPc(); } }, t('look_pc'))), f('accounts', h('button', { class: 'btn', onclick: () => { close(); accounts(); } }, t('acc_open'))),
      f('tools', h('button', { class: 'btn', id: 'renew', onclick: async e => { const b = e.currentTarget; b.disabled = true; b.textContent = t('renewing'); const r = await invoke('renew').then(v => t('renewed', v), x => failed(x)[0]); if (b.isConnected) { b.disabled = false; b.textContent = t('renew'); } say(r, 7000); } }, t('renew'))), h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'updates', checked: set.updates, onchange: e => { set.updates = e.target.checked; save(); } }), t('u_ask')), h('p', {}, t('about', S.version)), h('div', { class: 'end' }, h('button', { class: 'btn', onclick: () => { close(); newer(keep, true); } }, t('u_look')), h('button', { class: 'btn main', autofocus: true, onclick: () => close() }, t('ok')))]; });
}
const help = () => { if (!$('dialog')) openHelp(S.exe); };
let greek = false;
function dress() { speak(set.language ? set.language === 'el' : greek); const c = document.documentElement.classList; c.toggle('dark', set.theme ? set.theme === 'dark' : matchMedia('(prefers-color-scheme: dark)').matches); c.toggle('solid', set.glass === 'solid'); c.toggle('clear', set.glass === 'clear'); invoke('set_look', { theme: set.theme, glass: set.glass }).catch(e => console.warn(e)); draw(); }
matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => { if (!set.theme) dress(); });

on('seen', x => {
  const p = S.pending ?? {}; p.n++; if (x.media) { if (S.list.some(f => f.path === x.path && !f.url)) { if (x.single) say(t('twice')); } else { p.good++; const f = { id: x.id, path: x.path, media: x.media, format: null }; const i = S.list.findIndex(y => y.id > f.id); S.list.splice(i < 0 ? S.list.length : i, 0, f); if (S.list.length === 1) S.tab = f.media.kind; } p.good++; } else if (!x.media && x.single) { p.good++; say(t('not_media', base(x.path))); }
  if (p.of && p.n >= p.of && !p.good) say(t('none_in')); draw();
});
on('job', x => { const f = S.list.find(y => y.id === x.id); if (!f) return; if (x.instead) return x.instead === 'mkv' ? say(t('as_mkv', f.link?.title ?? base(f.path)), 9000) : say(t('by_cpu')); if (x.share != null) { const was = f.state; Object.assign(f, { state: 'running', share: x.share, speed: x.speed, coming: x.coming }); return was === 'running' ? tick(f) : draw(); }
  if (x.done) Object.assign(f, { state: 'done', out: x.done, bytes: x.bytes, share: 1 }); else { if (x.error.startsWith('stopped')) f.state = 'stopped'; else Object.assign(f, { state: null, error: x.error }); keepCut(f); } tick(f); draw(); });
on('idle', () => { S.running = S.held = false; if (set.opts && (set.opts.start != null || set.opts.end != null)) { set.opts.start = null; set.opts.end = null; } win.setProgressBar({ status: 'none' }).catch(() => {}); draw(); });
on('check', c => S.hearCheck?.(c));
on('closing', async b => { if (b && !await choose(t('quit_q'), t('quit_how'), [['yes', t('quit')]], true)) return; await saveNow(); invoke('exit'); });
on('tauri://drag-enter', () => { if (!$('.drop')) ($('dialog') ?? document.body).append(h('div', { class: 'drop' }, t('drop_now'))); }); on('tauri://drag-leave', () => $('.drop')?.remove());
on('tauri://drag-drop', e => { $('.drop')?.remove(); if (e.paths?.length) add(e.paths); });
document.addEventListener('paste', e => { if (!e.target.closest?.('input') && !$('dialog')) { const text = e.clipboardData.getData('text'); if (text && !links(text)) say(t('no_link')); } });
document.addEventListener('contextmenu', e => { if (!e.target.closest('input')) e.preventDefault(); });
document.addEventListener('keydown', e => { if (e.key === 'F1') { e.preventDefault(); help(); } else if (e.ctrlKey && e.code === 'KeyO') { e.preventDefault(); if (!$('dialog')) pickFiles(e.shiftKey); } else if (e.ctrlKey && ['KeyR', 'KeyP', 'KeyF', 'KeyJ', 'KeyU'].includes(e.code) || ['F3', 'F5', 'F7'].includes(e.key)) e.preventDefault(); else if (e.key === 'Escape' && S.on && !$('dialog')) { S.on = null; draw(); } });

const s = await invoke('start'); greek = s.greek; S.version = s.version; S.exe = s.exe; for (const k in set) if (typeof s.settings[k] === typeof set[k] && s.settings[k] !== null) set[k] = s.settings[k]; set.opts = persistableOpts(set.opts); for (const [k, d] of [['video', 'mp4_h264'], ['audio', 'mp3'], ['image', 'jpg']]) if (FORMATS[set[k]]?.kind !== k) set[k] = d; S.accounts = s.accounts; S.downloads = s.downloads ?? '';
S.codecs = Object.fromEntries(s.formats.map(f => [f.id, f.codec])); if (s.check.speeds) { S.check = s.check; S.advice = await invoke('advice', { check: s.check }); }
Object.assign(window, { __M: { S, set, add, go, links, checkPc, FORMATS } }); dress(); requestAnimationFrame(() => setTimeout(async () => { await win.show(); await win.setFocus(); if (!s.engine) say(t('no_engine'), 1e8); else if (!set.asked) checkPc('ask'); if (s.files.length) add(s.files); setTimeout(() => newer(keep), 6000); }, 30));
