// Which sound of a film stays when only one shall. `formats.rs` decides by the same rules and reads the same words; a test compares the two.
/** One line for each language: the short code, and the others that files use for it. */
export const LANGS = `
el ell gre greek
en eng english
de deu ger german
fr fra fre french
es spa spanish
it ita italian
pt por portuguese
ru rus russian
tr tur turkish
bg bul
ro ron rum
sq sqi alb
sr srp
mk mkd mac
hr hrv
sl slv
bs bos
nl nld dut
pl pol
cs ces cze
sk slk slo
hu hun
sv swe
no nor nob nb nno nn
da dan
fi fin
is isl ice
et est
lv lav
lt lit
uk ukr
hy hye arm
ka kat geo
ar ara
he heb iw
fa fas per
hi hin
ur urd
bn ben
ta tam
te tel
ml mal
zh zho chi cmn
ja jpn
ko kor
th tha
vi vie
id ind in
ms msa may
ca cat
la lat
`;
/** Titles of sounds that are not the film itself. */
export const ASIDE = `comment kommentar descri director σχόλι σχολι`;
const code = new Map(LANGS.trim().split('\n').flatMap(l => { const [a, ...more] = l.split(' '); return [a, ...more].map(x => [x, a]); })), aside = ASIDE.split(' ');
/** "en" out of eng, en-US or English; nothing when it is not told. */
export const langOf = s => { const x = (s ?? '').trim().toLowerCase().split(/[-_]/)[0]; return ['', 'und', 'mis', 'mul', 'zxx', 'qaa'].includes(x) ? '' : code.get(x) ?? x; };
const isAside = t => { const x = (t.title ?? '').normalize('NFC').toLowerCase(); return aside.some(w => x.includes(w)); };
/** keep: '' for all, "lang:en" or "pos:2". Gives the track that stays and whether there were several to choose from, or nothing when the film has none like it: then all stay. */
export function keepOne(tracks, keep) {
  if (keep.startsWith('pos:')) { const t = tracks[+keep.slice(4) - 1]; return t ? { track: t, several: false } : null; }
  if (!keep.startsWith('lang:')) return null;
  const l = tracks.filter(t => langOf(t.lang) === keep.slice(5)); if (!l.length) return null;
  const film = l.filter(t => !isAside(t)), from = film.length ? film : l; return { track: from.find(t => t.default) ?? from[0], several: l.length > 1 };
}
/** What a film can be asked for: [{ keep, lang | pos, n }], the languages with the most films first. */
export function choices(films) {
  const n = new Map(); for (const f of films) for (const l of new Set(f.tracks.map(t => langOf(t.lang)).filter(Boolean))) n.set(l, (n.get(l) ?? 0) + 1);
  const most = Math.max(0, ...films.map(f => f.tracks.length)), pos = most > 1 ? Array.from({ length: Math.min(most, 9) }, (_, i) => ({ keep: `pos:${i + 1}`, pos: i + 1, n: films.filter(f => f.tracks.length > i).length })) : [];
  return [...[...n].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).map(([lang, n]) => ({ keep: 'lang:' + lang, lang, n })), ...pos];
}
/** The sounds that will be in the new file, or null when nothing is known or nothing is left out. */
export function soundPlan(media, format, kind, o) {
  const all = media.audio_tracks ?? []; if (!all.length || kind === 'image' || format === 'gif') return null;
  if (kind === 'video' && o.mute) return { kept: [], all: all.length };
  let l = Array.isArray(o.audio_tracks) ? all.filter(t => o.audio_tracks.some(x => x.index === t.index)) : o.sound_keep ? (x => x ? [x.track] : all)(keepOne(all, o.sound_keep)) : all;
  // Old boxes and files of sound hold one.
  if (kind === 'audio' || ['avi_xvid', 'mpg', 'wmv'].includes(format)) l = l.slice(0, 1);
  return l.length < all.length ? { kept: l, all: all.length } : null;
}
