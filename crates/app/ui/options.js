import { h, sheet } from './dom.js';
import { t } from './words.js';
import { choices, keepOne, langOf } from './sounds.js';
import { folderOf, match, nameOf, startIn } from './subs.js';

export function defaultOpts() {
  return {
    start: null, end: null,
    crop_mode: '', crop_top: 0, crop_bottom: 0, crop_left: 0, crop_right: 0,
    rotate: 0, flip_h: false, flip_v: false,
    pad_top: 0, pad_bottom: 0, pad_left: 0, pad_right: 0, pad_color: 'black',
    deinterlace: '', detelecine: false, denoise: '', sharpen: '', deblock: '',
    grayscale: false, fps: 0, hdr_to_sdr: false, strip_metadata: false,
    mute: false, audio_tracks: null, audio_passthrough: false, audio_mixdown: '', audio_gain_db: 0, audio_drc: false, audio_loudnorm: false, sound_keep: '',
    no_subs: false, sub_tracks: null, sub_default: null, sub_ext: null, sub_burn: false, sub_burn_track: null, sub_only: false,
  };
}

export function normalizeOpts(raw) {
  const base = defaultOpts();
  if (!raw || typeof raw !== 'object') return base;
  const out = { ...base };
  for (const k of Object.keys(base)) {
    if (raw[k] !== undefined) out[k] = Array.isArray(raw[k]) ? raw[k].map(x => (typeof x === 'object' && x ? { ...x } : x)) : raw[k];
  }
  return out;
}

export function countOpts(raw) {
  const o = normalizeOpts(raw);
  let n = 0;
  if (o.start != null && o.start > 0) n++;
  if (o.end != null && o.end > 0) n++;
  if (o.crop_mode === 'auto' || (o.crop_mode === 'manual' && o.crop_top + o.crop_bottom + o.crop_left + o.crop_right > 0)) n++;
  if (o.rotate) n++;
  if (o.flip_h || o.flip_v) n++;
  if (o.pad_top + o.pad_bottom + o.pad_left + o.pad_right > 0) n++;
  if (o.deinterlace) n++;
  if (o.detelecine) n++;
  if (o.denoise) n++;
  if (o.sharpen) n++;
  if (o.deblock) n++;
  if (o.grayscale) n++;
  if (o.fps > 0) n++;
  if (o.hdr_to_sdr) n++;
  if (o.strip_metadata) n++;
  if (o.mute) n++;
  else if (Array.isArray(o.audio_tracks)) n++;
  else {
    if (o.sound_keep) n++;
    if (o.audio_passthrough) n++;
    if (o.audio_mixdown) n++;
    if (Math.abs(o.audio_gain_db || 0) > 0.05) n++;
    if (o.audio_drc) n++;
    if (o.audio_loudnorm) n++;
  }
  if (o.no_subs) n++;
  else {
    if (Array.isArray(o.sub_tracks)) n++;
    if (o.sub_default != null) n++;
    if (o.sub_ext) n++;
    if (o.sub_burn) n++;
  }
  return n;
}

export function fmtTime(sec) {
  if (sec == null || !Number.isFinite(sec)) return '';
  const cs = Math.round(Math.max(0, sec) * 100);
  const whole = Math.floor(cs / 100);
  const rem = cs % 100;
  const hh = Math.floor(whole / 3600);
  const mm = Math.floor((whole % 3600) / 60);
  const ss = whole % 60;
  const p = x => String(x).padStart(2, '0');
  const base = hh > 0 ? `${hh}:${p(mm)}:${p(ss)}` : `${p(mm)}:${p(ss)}`;
  return rem > 0 ? `${base}.${String(rem).padStart(2, '0').replace(/0+$/, '')}` : base;
}

function parseTime(str) {
  const s = String(str ?? '').trim();
  if (!s) return null;
  if (/^\d+(\.\d+)?$/.test(s)) {
    const v = parseFloat(s);
    return Number.isFinite(v) && v >= 0 ? v : NaN;
  }
  const parts = s.split(':').map(x => Number(x.trim()));
  if (parts.length < 2 || parts.length > 3 || parts.some(x => !Number.isFinite(x) || x < 0)) return NaN;
  return parts.length === 2 ? parts[0] * 60 + parts[1] : parts[0] * 3600 + parts[1] * 60 + parts[2];
}

const seg = (items, now, go, name, disabled = false) => h('div', { class: 'seg', role: 'group', 'aria-label': name }, items.map(([v, text]) => h('button', { type: 'button', disabled, 'aria-pressed': String(v === now), onclick: () => { if (!disabled) go(v); } }, text)));
const sel = (items, now, go, disabled = false) => {
  const s = h('select', { class: 'in', disabled }, items.map(([v, text]) => h('option', { value: v }, text)));
  s.value = String(now);
  s.onchange = () => go(s.value);
  return s;
};
const chk = (label, checked, go, disabled = false) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked, disabled, onchange: e => go(e.target.checked) }), h('span', {}, label));
const numIn = (val, go, min = 0, max = 9999, step = 2, disabled = false, int = true) => h('input', {
  class: 'in', type: 'number', min, max, step, value: val ?? 0, disabled,
  oninput: e => {
    const raw = Number(e.target.value);
    const n = Number.isFinite(raw) ? (int ? Math.round(raw) : raw) : 0;
    go(Math.max(min, Math.min(max, n)));
  },
});
const chName = n => n === 1 ? t('mono') : n === 2 ? t('stereo') : n === 6 ? '5.1' : n === 8 ? '7.1' : n ? `${n}ch` : '';
/** The name of a language in the language of the window. */
export const langName = c => { let n; try { n = new Intl.DisplayNames([document.documentElement.lang], { type: 'language' }).of(c); } catch { /* not a code that Windows knows */ } n = n && n !== c ? n : c.toUpperCase(); return n[0].toLocaleUpperCase() + n.slice(1); };
const baseName = p => p ? String(p).split(/[\\/]/).filter(Boolean).pop() ?? p : '';

/** `videos`: the films of the list when the options are for all of them, each with the subtitle that it has now: [{ id, path, name, sub: { path, burn } }]. `onSave` hears the options, and the subtitles that changed. */
export function openOptions({ file, format, opts, invoke, onSave, videos = [], heard = [], at }) {
  const media = file?.media ?? null;
  const isVideoFile = !media || media.kind === 'video';
  const isAudioFmt = ['mp3', 'm4a', 'opus', 'ogg', 'flac', 'alac', 'wav', 'aiff', 'ac3', 'wma', 'amr', 'wv'].includes(format);
  const isCopy = format === 'copy';
  const picDisabled = isAudioFmt || isCopy || !isVideoFile;
  const subContainerOk = ['mp4', 'mkv', 'webm', 'mov'].some(x => format.startsWith(x));

  let d = normalizeOpts(opts);
  let startStr = fmtTime(d.start);
  let endStr = fmtTime(d.end);
  let tab = at ?? (picDisabled ? 'trim' : 'pic');
  let detectMsg = '';
  let detectBusy = false;
  let errMsg = '';

  const initAudioState = src => {
    const list = media?.audio_tracks ?? [];
    if (!list.length) return [];
    const byId = new Map((src.audio_tracks ?? []).map(x => [x.index, x]));
    const useFilter = Array.isArray(src.audio_tracks), one = useFilter ? null : keepOne(list, src.sound_keep ?? '')?.track.index;
    return list.map(tr => {
      const prev = byId.get(tr.index);
      return {
        ...tr,
        enabled: useFilter ? !!prev : one == null || one === tr.index,
        passthrough: prev?.passthrough ?? src.audio_passthrough ?? false,
        mixdown: prev?.mixdown ?? src.audio_mixdown ?? '',
        gain_db: prev?.gain_db ?? src.audio_gain_db ?? 0,
        drc: prev?.drc ?? src.audio_drc ?? false,
        loudnorm: prev?.loudnorm ?? src.audio_loudnorm ?? false,
      };
    });
  };
  let audioState = initAudioState(d);

  const initSubEnabled = src => {
    const list = media?.sub_tracks ?? [];
    if (!list.length) return new Set();
    if (Array.isArray(src.sub_tracks)) return new Set(src.sub_tracks);
    return new Set(list.map(x => x.index));
  };
  let subEnabled = initSubEnabled(d);

  // Subtitles from files: for one film its own option, for many a pair for each.
  const many = !file && videos.length > 0, films = file ? (file.path ? [{ path: file.path }] : []) : videos;
  const firstPairs = videos.map(v => v.sub?.path ?? null);
  let pairs = [...firstPairs], hints = videos.map(() => ({}));
  let pool = [...new Set(pairs.filter(Boolean))], rest = [], beside = [], askAll = null;
  // Until it is touched, each keeps what it has.
  const firstBurn = videos.some(v => v.sub) && videos.every(v => !v.sub || v.sub.burn);
  let burnAll = firstBurn, burnTouched = false;
  const firstOnly = videos.some(v => v.sub) && videos.every(v => !v.sub || v.sub.only);
  let onlyAll = firstOnly, onlyTouched = false;
  const take = (paths, close) => {
    const r = match(films, paths, close);
    pool = [...new Set([...pool, ...paths])];
    r.films.forEach((x, n) => { if (x.sub) { pairs[n] = x.sub; hints[n] = x; } else if (x.many && !pairs[n]) hints[n] = x; });
    rest = [...new Set([...rest, ...r.rest])].filter(p => !pairs.includes(p));
    return r.films.some(x => x.sub);
  };
  const subChanges = () => many ? videos.map((v, n) => {
    const path = d.no_subs ? null : pairs[n], burn = path !== null && (burnTouched || !v.sub ? burnAll : v.sub.burn), only = path !== null && (onlyTouched || !v.sub ? onlyAll : !!v.sub.only);
    return { id: v.id, sub: path ? { path, burn, only } : null, same: path === firstPairs[n] && (!path || burn === v.sub.burn && only === !!v.sub.only) };
  }).filter(x => !x.same).map(({ id, sub }) => ({ id, sub })) : [];

  const buildResult = () => {
    const s = parseTime(startStr);
    const e = parseTime(endStr);
    if (Number.isNaN(s) || Number.isNaN(e) || (s != null && e != null && e <= s)) {
      errMsg = t('opt_trim_bad');
      return null;
    }
    errMsg = '';
    const out = { ...d };
    out.start = s != null && s > 0 ? s : null;
    out.end = e != null && e > 0 ? e : null;
    if (out.crop_mode !== 'manual') {
      out.crop_top = out.crop_bottom = out.crop_left = out.crop_right = 0;
    } else {
      out.crop_top = Math.max(0, Math.round(Number(out.crop_top) || 0));
      out.crop_bottom = Math.max(0, Math.round(Number(out.crop_bottom) || 0));
      out.crop_left = Math.max(0, Math.round(Number(out.crop_left) || 0));
      out.crop_right = Math.max(0, Math.round(Number(out.crop_right) || 0));
    }
    out.pad_top = Math.max(0, Math.round(Number(out.pad_top) || 0));
    out.pad_bottom = Math.max(0, Math.round(Number(out.pad_bottom) || 0));
    out.pad_left = Math.max(0, Math.round(Number(out.pad_left) || 0));
    out.pad_right = Math.max(0, Math.round(Number(out.pad_right) || 0));
    if (audioState.length > 0) {
      const kept = audioState.filter(x => x.enabled);
      const allDefault = kept.length === audioState.length && kept.every(x => !x.passthrough && !x.mixdown && Math.abs(x.gain_db) <= 0.05 && !x.drc && !x.loudnorm);
      out.audio_tracks = allDefault ? null : kept.map(x => ({
        index: x.index,
        passthrough: !!x.passthrough,
        mixdown: x.mixdown || '',
        gain_db: Number(x.gain_db) || 0,
        drc: !!x.drc,
        loudnorm: !!x.loudnorm,
      }));
      // What this file says about its sounds is all there is; the general settings must not come through behind it.
      Object.assign(out, { audio_passthrough: false, audio_mixdown: '', audio_gain_db: 0, audio_drc: false, audio_loudnorm: false, sound_keep: '' });
    }
    if (media?.sub_tracks?.length > 0) {
      out.sub_tracks = subEnabled.size === media.sub_tracks.length ? null : [...subEnabled];
    }
    return out;
  };

  return sheet(close => {
    const tabsBox = h('div', { class: 'opts-tabs' });
    const body = h('div', { class: 'form scroll opts-body' });
    let shownTab = '';
    const setBody = (...kids) => { const y = shownTab === tab ? body.scrollTop : 0; shownTab = tab; body.replaceChildren(...kids.flat(Infinity).filter(k => k != null && k !== false)); body.scrollTop = y; };
    const errEl = h('p', { class: 'bad' });

    // Same names beside the films are offered, never taken by themselves.
    if (films.some(f => f.path)) invoke('subs_beside', { paths: films.map(f => f.path).filter(Boolean) }).then(l => { beside = l; if (tab === 'sub' && match(films, l, true).films.some(x => x.sub)) render(); }, () => {});
    const pick = async (many, from) => { try { return await invoke('choose_subs', { folder: from, many }); } catch { return []; } };
    // Which sound stays, for all: only what the films in the list really have is offered, and which of them it does not fit is told.
    const soundPick = () => {
      if (file || !heard.some(f => f.tracks.length > 1) && !d.sound_keep) return null;
      const follow = heard.filter(f => !f.own), own = heard.length - follow.length, l = choices(follow), name = c => c.lang ? langName(c.lang) : t('snd_pos', c.pos), few = l => l.slice(0, 5).map(f => f.name).join(', ') + (l.length > 5 ? ` ${t('sub_more', l.length - 5)}` : '');
      const s = sel([['', t('snd_all')], ...l.map(c => [c.keep, t('snd_of', name(c), c.n, follow.length)]), ...(d.sound_keep && !l.some(c => c.keep === d.sound_keep) ? [[d.sound_keep, d.sound_keep.startsWith('lang:') ? langName(d.sound_keep.slice(5)) : t('snd_pos', d.sound_keep.slice(4))]] : [])], d.sound_keep, v => { d.sound_keep = v; render(); body.querySelector('.snd select')?.focus(); });
      const r = d.sound_keep ? follow.map(f => [f, keepOne(f.tracks, d.sound_keep)]) : [], lack = r.filter(x => !x[1]).map(x => x[0]), two = r.filter(x => x[1]?.several);
      return h('div', { class: 'snd', role: 'group', 'aria-label': t('snd_which') }, row(t('snd_which'), s), lack.length ? h('p', { class: 'note' }, t('snd_lack', few(lack))) : null,
        two.length ? h('p', { class: 'note' }, t('snd_two', two.slice(0, 5).map(([f, k]) => `${f.name} (${[`#${f.tracks.indexOf(k.track) + 1}`, chName(k.track.channels), k.track.title].filter(Boolean).join(' · ')})`).join(', ') + (two.length > 5 ? ` ${t('sub_more', two.length - 5)}` : ''))) : null, own && d.sound_keep ? h('p', { class: 'note' }, t('snd_own', own)) : null);
    };
    const onlyBox = (has, now, go, burn) => has ? h('div', {}, chk(t('sub_only'), now, go), h('small', { class: 'only-how' }, t(now ? 'sub_only_yes' : burn ? 'sub_only_burn' : 'sub_only_no'))) : null;
    const pairList = () => {
      const got = pairs.filter(Boolean).length, short = l => l.slice(0, 6).map(nameOf).join(', ') + (l.length > 6 ? ` ${t('sub_more', l.length - 6)}` : '');
      const line = (v, n) => {
        const name = v.path ? nameOf(v.path) : v.name, s = h('select', { class: 'in', 'aria-label': `${t('opt_tab_sub')}: ${name}` }), fill = l => { s.replaceChildren(h('option', { value: '' }, t('sub_without')), ...l.map(p => h('option', { value: p }, nameOf(p) + (l.some(q => q !== p && nameOf(q) === nameOf(p)) ? ` (${nameOf(folderOf(p))})` : '')))); s.value = pairs[n] ?? ''; };
        fill(pairs[n] ? [pairs[n]] : []); s.onfocus = () => { if (s.options.length < pool.length + 1) fill(pool); };
        s.onchange = () => { const was = pairs[n]; pairs[n] = s.value || null; hints[n] = { hand: true }; rest = [...new Set([...rest, ...(was ? [was] : [])])].filter(p => !pairs.includes(p)); render(); body.querySelectorAll('.pairs select')[n]?.focus(); };
        const note = pairs[n] ? (hints[n].how === 'episode' ? t('sub_by_episode') : hints[n].how === 'tail' ? t('sub_by_tail') : '') : t(hints[n].many ? 'sub_two' : hints[n].hand ? 'sub_hand' : 'sub_none');
        return h('li', { class: pairs[n] ? '' : 'none' }, h('div', { title: v.path ?? v.name }, h('b', {}, name), note ? h('small', {}, note) : null), s, h('button', { class: 'btn small', title: t('sub_other'), 'aria-label': `${t('sub_other')}: ${name}`, onclick: async () => { const [p] = await pick(false, startIn([v]) ?? startIn(films)); if (p) { pool = [...new Set([...pool, p])]; pairs[n] = p; hints[n] = {}; rest = rest.filter(q => q !== p); render(); } } }, '…'));
      };
      return [h('p', { class: got === videos.length ? 'opt-msg' : 'note', role: 'status' }, t('sub_got', got, videos.length)), got < videos.length ? h('p', { class: 'note lack' }, t('sub_lack', short(videos.filter((_, n) => !pairs[n]).map(v => v.path ?? v.name)))) : null, rest.length ? h('p', { class: 'note' }, t('sub_rest', short(rest))) : null,
        got ? onlyBox(videos.some((v, n) => pairs[n] && v.own), onlyAll, v => { onlyAll = v; onlyTouched = true; render(); }, burnAll && !isCopy) : null, got ? chk(t('sub_burn_all'), burnAll && !isCopy, v => { burnAll = v; burnTouched = true; render(); }, isCopy) : null,
        got && (isCopy || burnAll && videos.some((v, n) => pairs[n] && v.copy)) ? h('p', { class: 'note' }, t('sub_copy_adds')) : null, h('ul', { class: 'pairs' }, videos.map(line))];
    };
    const row = (label, ctrl) => h('div', { class: 'f' }, h('span', { class: 'lab' }, label), ctrl);

    const render = () => {
      errEl.textContent = errMsg;
      const tabs = [
        ['trim', t('opt_tab_trim')],
        ['pic', t('opt_tab_pic')],
        ['flt', t('opt_tab_flt')],
        ['aud', t('opt_tab_aud')],
        ...(!isAudioFmt ? [['sub', t('opt_tab_sub')]] : []),
      ];
      if (!tabs.some(([id]) => id === tab)) tab = tabs[0][0];
      tabsBox.replaceChildren(seg(tabs, tab, v => { tab = v; render(); }, t('opt_title')));

      if (tab === 'trim') {
        const chs = media?.chapters ?? [];
        const chSel = chs.length > 0 ? row(t('opt_chapter'), sel(
          [['', t('opt_ch_all')], ...chs.map((c, i) => [String(i), `${c.title || t('opt_ch_label', i + 1)} (${fmtTime(c.start)} – ${fmtTime(c.end)})`])],
          '',
          v => {
            if (v === '') { startStr = ''; endStr = ''; }
            else { const c = chs[Number(v)]; startStr = fmtTime(c.start); endStr = fmtTime(c.end); }
            render();
          },
        )) : null;
        setBody(
          h('div', { class: 'grid2' },
            h('label', { class: 'field' }, h('span', { class: 'lab' }, t('opt_start')), h('input', { class: 'in', type: 'text', placeholder: t('opt_time_ph'), value: startStr, oninput: e => { startStr = e.target.value; } })),
            h('label', { class: 'field' }, h('span', { class: 'lab' }, t('opt_end')), h('input', { class: 'in', type: 'text', placeholder: t('opt_time_ph'), value: endStr, oninput: e => { endStr = e.target.value; } })),
          ),
          chSel,
          h('p', { class: 'note' }, t('opt_trim_hint')),
        );
      } else if (tab === 'pic') {
        const note = isCopy ? h('p', { class: 'note' }, t('opt_copy_note')) : (isAudioFmt || !isVideoFile) ? h('p', { class: 'note' }, t('opt_audio_note')) : null;
        const canDetect = !picDisabled && file?.path && !file?.url;
        const detectBtn = canDetect ? h('button', {
          class: 'btn small',
          disabled: detectBusy,
          onclick: async () => {
            detectBusy = true;
            detectMsg = t('opt_detecting');
            render();
            try {
              const [top, bottom, left, right] = await invoke('detect_crop', { path: file.path });
              d.crop_mode = 'manual';
              d.crop_top = top; d.crop_bottom = bottom; d.crop_left = left; d.crop_right = right;
              detectMsg = t('opt_detected', top, bottom, left, right);
            } catch {
              detectMsg = t('opt_detect_none');
            }
            detectBusy = false;
            render();
          },
        }, t(detectBusy ? 'opt_detecting' : 'opt_detect')) : null;

        setBody(
          note,
          row(t('opt_crop'), h('div', { class: 'with' },
            seg([['', t('opt_crop_no')], ['auto', t('opt_crop_auto')], ['manual', t('opt_crop_man')]], d.crop_mode, v => { d.crop_mode = v; render(); }, t('opt_crop'), picDisabled),
            detectBtn,
          )),
          detectMsg ? h('p', { class: 'opt-msg' }, detectMsg) : null,
          d.crop_mode === 'manual' ? h('div', { class: 'grid4' },
            h('label', { class: 'field' }, h('span', { class: 'lab' }, t('opt_top')), numIn(d.crop_top, v => { d.crop_top = v; }, 0, 9999, 2, picDisabled)),
            h('label', { class: 'field' }, h('span', { class: 'lab' }, t('opt_bottom')), numIn(d.crop_bottom, v => { d.crop_bottom = v; }, 0, 9999, 2, picDisabled)),
            h('label', { class: 'field' }, h('span', { class: 'lab' }, t('opt_left')), numIn(d.crop_left, v => { d.crop_left = v; }, 0, 9999, 2, picDisabled)),
            h('label', { class: 'field' }, h('span', { class: 'lab' }, t('opt_right')), numIn(d.crop_right, v => { d.crop_right = v; }, 0, 9999, 2, picDisabled)),
          ) : null,
          row(t('opt_rotate'), seg([[0, '0°'], [90, '90°'], [180, '180°'], [270, '270°']], d.rotate, v => { d.rotate = v; render(); }, t('opt_rotate'), picDisabled)),
          row(t('opt_flip'), h('div', { class: 'inline-checks' },
            chk(t('opt_flip_h'), d.flip_h, v => { d.flip_h = v; }, picDisabled),
            chk(t('opt_flip_v'), d.flip_v, v => { d.flip_v = v; }, picDisabled),
          )),
          h('span', { class: 'lab', style: 'margin-top:4px' }, t('opt_pad')),
          h('div', { class: 'grid4' },
            h('label', { class: 'field' }, h('span', { class: 'lab' }, t('opt_top')), numIn(d.pad_top, v => { d.pad_top = v; }, 0, 4096, 2, picDisabled)),
            h('label', { class: 'field' }, h('span', { class: 'lab' }, t('opt_bottom')), numIn(d.pad_bottom, v => { d.pad_bottom = v; }, 0, 4096, 2, picDisabled)),
            h('label', { class: 'field' }, h('span', { class: 'lab' }, t('opt_left')), numIn(d.pad_left, v => { d.pad_left = v; }, 0, 4096, 2, picDisabled)),
            h('label', { class: 'field' }, h('span', { class: 'lab' }, t('opt_right')), numIn(d.pad_right, v => { d.pad_right = v; }, 0, 4096, 2, picDisabled)),
          ),
          row(t('opt_pad_color'), sel([['black', t('opt_black')], ['white', t('opt_white')], ['gray', t('opt_gray')]], d.pad_color || 'black', v => { d.pad_color = v; }, picDisabled)),
        );
      } else if (tab === 'flt') {
        const note = isCopy ? h('p', { class: 'note' }, t('opt_copy_note')) : (isAudioFmt || !isVideoFile) ? h('p', { class: 'note' }, t('opt_audio_note')) : null;
        setBody(
          note,
          row(t('opt_deint'), seg([['', t('opt_auto')], ['on', t('opt_on')], ['off', t('opt_off')]], d.deinterlace, v => { d.deinterlace = v; render(); }, t('opt_deint'), picDisabled)),
          row(t('opt_denoise'), seg([['', t('opt_none')], ['light', t('opt_light')], ['medium', t('opt_medium')], ['strong', t('opt_strong')]], d.denoise, v => { d.denoise = v; render(); }, t('opt_denoise'), picDisabled)),
          row(t('opt_sharpen'), seg([['', t('opt_none')], ['light', t('opt_light')], ['medium', t('opt_medium')], ['strong', t('opt_strong')]], d.sharpen, v => { d.sharpen = v; render(); }, t('opt_sharpen'), picDisabled)),
          row(t('opt_deblock'), seg([['', t('opt_none')], ['weak', t('opt_weak')], ['strong', t('opt_strong')]], d.deblock, v => { d.deblock = v; render(); }, t('opt_deblock'), picDisabled)),
          row(t('opt_fps'), sel([
            ['0', t('h0')], ['23.976', '23.976'], ['24', '24'], ['25', '25'], ['29.97', '29.97'], ['30', '30'], ['50', '50'], ['60', '60'],
          ], String(d.fps || 0), v => { d.fps = Number(v) || 0; }, picDisabled)),
          h('div', { class: 'checks-col' },
            chk(t('opt_detelecine'), d.detelecine, v => { d.detelecine = v; }, picDisabled),
            chk(t('opt_grayscale'), d.grayscale, v => { d.grayscale = v; }, picDisabled),
            chk(t('opt_hdr_sdr'), d.hdr_to_sdr, v => { d.hdr_to_sdr = v; }, picDisabled),
            chk(t('opt_strip_meta'), d.strip_metadata, v => { d.strip_metadata = v; }, false),
          ),
        );
      } else if (tab === 'aud') {
        const muteRow = !isAudioFmt ? chk(t('opt_mute'), d.mute, v => { d.mute = v; render(); }) : null;
        if (d.mute && !isAudioFmt) {
          setBody(muteRow);
          return;
        }
        if (audioState.length > 0) {
          const cards = audioState.map((tr, i) => {
            const label = [`#${i + 1}`, tr.codec?.toUpperCase(), chName(tr.channels), langOf(tr.lang) ? langName(langOf(tr.lang)) : '', tr.title].filter(Boolean).join(' · ');
            return h('div', { class: 'track-card' + (tr.enabled ? '' : ' off') },
              h('div', { class: 'track-head' },
                chk(label, tr.enabled, v => { tr.enabled = v; render(); }),
                h('div', { class: 'inline-checks' }, audioState.length > 1 && !(tr.enabled && audioState.filter(x => x.enabled).length === 1) ? h('button', { class: 'btn small', 'aria-label': `${t('snd_this')}: ${label}`, onclick: () => { for (const x of audioState) x.enabled = x === tr; render(); } }, t('snd_this')) : null,
                  chk(t('opt_passthrough'), tr.passthrough, v => { tr.passthrough = v; render(); }, !tr.enabled)),
              ),
              tr.enabled && !tr.passthrough ? h('div', { class: 'track-body' },
                h('div', { class: 'grid2' },
                  h('label', { class: 'field' }, h('span', { class: 'lab' }, t('opt_mixdown')), sel([['', t('h0')], ['stereo', 'Stereo'], ['mono', 'Mono'], ['5.1', '5.1']], tr.mixdown, v => { tr.mixdown = v; })),
                  h('label', { class: 'field' }, h('span', { class: 'lab' }, t('opt_gain')), numIn(tr.gain_db, v => { tr.gain_db = v; }, -20, 20, 0.5, false, false)),
                ),
                h('div', { class: 'inline-checks' },
                  chk(t('opt_drc'), tr.drc, v => { tr.drc = v; }),
                  chk(t('opt_loudnorm'), tr.loudnorm, v => { tr.loudnorm = v; }),
                ),
              ) : null,
            );
          });
          setBody(muteRow, ...cards);
        } else {
          setBody(
            muteRow,
            soundPick(),
            h('p', { class: 'note' }, t('opt_aud_global')),
            chk(t('opt_passthrough'), d.audio_passthrough, v => { d.audio_passthrough = v; render(); }),
            !d.audio_passthrough ? h('div', { class: 'checks-col' },
              row(t('opt_mixdown'), sel([['', t('h0')], ['stereo', 'Stereo'], ['mono', 'Mono'], ['5.1', '5.1']], d.audio_mixdown, v => { d.audio_mixdown = v; })),
              row(t('opt_gain'), numIn(d.audio_gain_db, v => { d.audio_gain_db = v; }, -20, 20, 0.5, false, false)),
              chk(t('opt_drc'), d.audio_drc, v => { d.audio_drc = v; }),
              chk(t('opt_loudnorm'), d.audio_loudnorm, v => { d.audio_loudnorm = v; }),
            ) : null,
          );
        }
      } else if (tab === 'sub') {
        const subs = media?.sub_tracks ?? [], besideN = match(films, beside, true).films.filter((x, n) => x.sub && x.sub !== (many ? pairs[n] : d.sub_ext)).length;
        const extRow = h('div', { class: 'sub-ext-box' },
          h('span', { class: 'lab' }, t('opt_sub_ext')),
          h('div', { class: 'with' },
            many && !d.sub_ext ? null : h('input', { class: 'in', type: 'text', readonly: true, value: baseName(d.sub_ext), placeholder: '—' }),
            h('button', {
              class: 'btn small',
              onclick: async () => {
                const l = await pick(many, startIn(films));
                if (!l.length) return;
                askAll = null;
                if (!many) { d.sub_ext = l[0]; d.sub_burn_track = null; }
                else if (!take(l) && l.length === 1 && !hints.some(x => x.many)) { rest = rest.filter(p => p !== l[0]); if (videos.length === 1) pairs[0] = l[0]; else askAll = l[0]; }
                render();
              },
            }, t('opt_sub_pick')),
            besideN ? h('button', { class: 'btn small', onclick: () => { askAll = null; if (many) take(match(films, beside, true).films.map(x => x.sub).filter(Boolean), true); else { d.sub_ext = match(films, beside, true).films[0].sub; d.sub_burn_track = null; } render(); } }, many ? t('sub_beside', besideN) : t('sub_beside_one')) : null,
            many && !d.sub_ext && pairs.some(Boolean) ? h('button', { class: 'btn small', onclick: () => { pairs = pairs.map(() => null); hints = hints.map(() => ({})); rest = []; render(); } }, t('opt_sub_clear')) : null,
            d.sub_ext ? h('button', { class: 'btn small', onclick: () => { d.sub_ext = null; if (!d.sub_burn_track) d.sub_burn = false; render(); } }, t('opt_sub_clear')) : null,
          ),
          d.sub_ext ? onlyBox(many ? videos.some(v => v.own) : subs.length > 0, d.sub_only, v => { d.sub_only = v; render(); }, d.sub_burn && !isCopy) : null, d.sub_ext && isCopy ? h('p', { class: 'note' }, t('sub_copy_adds')) : null,
          d.sub_ext ? chk(t('opt_sub_burn_ext'), d.sub_burn && !isCopy, v => { d.sub_burn = v; if (v) d.sub_burn_track = null; render(); }, isCopy) : null,
          askAll ? h('div', { class: 'warnbox', role: 'alert' }, t('sub_ask_all', nameOf(askAll), videos.length), h('div', { class: 'with', style: 'margin-top:8px' }, h('button', { class: 'btn small', onclick: () => { pairs = pairs.map(() => askAll); hints = hints.map(() => ({})); askAll = null; render(); } }, t('sub_yes_all', videos.length)), h('button', { class: 'btn small', onclick: () => { askAll = null; render(); } }, t('sub_no')))) : null,
          many && (pairs.some(Boolean) || rest.length || hints.some(x => x.many)) ? pairList() : null,
        );

        const trackList = subs.length > 0 ? subs.map((tr, i) => {
          const on = subEnabled.has(tr.index) && !(d.sub_only && d.sub_ext);
          const tags = [tr.drawn ? t('opt_sub_img') : t('opt_sub_text'), tr.forced ? t('opt_sub_forced') : ''].filter(Boolean).join(', ');
          const label = [`#${i + 1}`, tr.codec?.toUpperCase(), tr.lang, tr.title, tags && `(${tags})`].filter(Boolean).join(' · ');
          const isDef = d.sub_default === tr.index;
          const isBurn = d.sub_burn && !d.sub_ext && d.sub_burn_track === tr.index;
          return h('div', { class: 'track-card compact' + (on || isBurn ? '' : ' off') },
            h('div', { class: 'track-head' },
              chk(label, on, v => { if (v) { d.sub_only = false; subEnabled.add(tr.index); } else { subEnabled.delete(tr.index); if (isDef) d.sub_default = null; if (isBurn) { d.sub_burn = false; d.sub_burn_track = null; } } render(); }),
              h('div', { class: 'inline-checks' },
                h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: isDef, disabled: !on || isBurn, onchange: e => { d.sub_default = e.target.checked ? tr.index : null; render(); } }), h('span', {}, t('opt_sub_default'))),
                h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: isBurn, disabled: isCopy, onchange: e => { if (e.target.checked) { d.sub_burn = true; d.sub_burn_track = tr.index; d.sub_ext = null; } else { d.sub_burn = false; d.sub_burn_track = null; } render(); } }), h('span', {}, t('opt_sub_burn'))),
              ),
            ),
          );
        }) : many && pairs.some(Boolean) ? [] : [h('p', { class: 'note' }, t(media ? 'opt_sub_none' : many ? 'sub_many_how' : 'opt_sub_global'))];

        setBody(
          !subContainerOk && !d.sub_burn ? h('p', { class: 'note' }, t('opt_sub_copy_note')) : null,
          chk(t('opt_no_subs'), d.no_subs, v => { d.no_subs = v; render(); }),
          // Without films there is nobody whose subtitle it would be; it would go to all that come later.
          ...(d.no_subs ? [] : !file && !many ? [h('p', { class: 'note' }, t('sub_first'))] : [...trackList, extRow]),
        );
      }
    };

    render();
    // OK without a change is a Cancel: what is ready stays ready.
    const before = JSON.stringify(buildResult());

    return [
      h('h2', {}, file ? `${t('opt_file')} · ${baseName(file.path || file.link?.title || '')}` : t('opt_title')),
      tabsBox,
      body,
      errEl,
      h('div', { class: 'opts-end' },
        h('button', {
          class: 'btn',
          onclick: () => {
            d = defaultOpts();
            startStr = '';
            endStr = '';
            detectMsg = '';
            errMsg = '';
            audioState = initAudioState(d);
            subEnabled = initSubEnabled(d);
            pairs = pairs.map(() => null); hints = hints.map(() => ({})); rest = []; askAll = null;
            render();
          },
        }, t('opt_reset')),
        h('div', { class: 'end' },
          h('button', { class: 'btn', onclick: () => close() }, t('cancel')),
          h('button', {
            class: 'btn main',
            onclick: () => {
              const res = buildResult();
              if (!res) { tab = 'trim'; render(); return; }
              const subs = subChanges(); if (JSON.stringify(res) === before && !subs.length) { close(); return; }
              onSave?.(res, subs);
              close(res);
            },
          }, t('ok')),
        ),
      ),
    ];
  }, true).then(v => {
    if (v) return v;
    return null;
  });
}
