// Which subtitle file belongs to which film, by their names. When two fit, nobody is chosen: a wrong subtitle is worse than none.
const NOTE = 'el gr ell gre greek ελληνικά ελληνικα en eng english de ger deu german fr fre fra french es spa spanish it ita italian pt por br ru rus tr tur bg bul ro rum ron sq alb sqi sr srp mk mac nl dut nld pl pol sv swe no nor da dan fi fin cs cze ces hu hun ar ara he heb zh chi zho ja jpn ko kor uk ukr hr hrv sl slv forced sdh cc hi default full utf8 utf-8'.split(' ');
const TAIL = new RegExp(`^(?:[ ._-]+[\\[(]?(?:${NOTE.join('|')})[\\])]?)+$`);
/** Endings that are also words or parts of titles ("Dr. No", "Beat It"); and one that stands apart like a word. */
const ODD = new Set('no it hi he de es da ro is mac full default'.split(' ')), doubtful = tail => /\s/.test(tail) || tail.split(/[ ._\-[\]()]+/).some(x => ODD.has(x));
export const folderOf = p => p.replace(/[\\/][^\\/]*$/, '');
export const nameOf = p => p.split(/[\\/]/).pop();
/** One way of writing for all: capitals, the two ways of storing an accent, and the sigma at the end of a word. */
const same = s => s.normalize('NFC').toLowerCase().replace(/ς/g, 'σ');
const stem = p => same(nameOf(p).replace(/\.[^.]*$/, ''));
/** "s1e2" out of S01E02 or 1x02; two numbers in one name are one more kind, and sizes such as 1920x1080 are none. */
export function episode(name) {
  const m = /(?<![a-z\d])s(\d{1,2})[ ._-]*((?:e\d{1,3}[ ._-]*)+)(?!\d)/.exec(name) ?? /(?<![a-z\d])(\d{1,2})(x\d{2,3})(?![\dx])/.exec(name);
  return m && `s${+m[1]}` + m[2].match(/\d+/g).map(n => 'e' + +n).join('');
}
/** films: [{ path }] or [{ name }] for one from a link; subs: whole paths. Gives for each film { sub, how } or { many: true } or {}, and the subtitles that nobody took. `close`: only names that are the same, no episode numbers. */
export function match(films, subs, close) {
  const F = films.map(f => ({ stem: f.path ? stem(f.path) : same(f.name ?? ''), dir: f.path ? same(folderOf(f.path)) : null })), T = subs.map(p => ({ path: p, stem: stem(p), dir: same(folderOf(p)) })), out = F.map(() => ({}));
  const exact = (f, s) => f.stem === s.stem, owned = new Set(T.filter(s => F.some(f => exact(f, s)))), noted = (f, s) => !owned.has(s) && s.stem.startsWith(f.stem) && TAIL.test(s.stem.slice(f.stem.length));
  F.forEach((f, n) => {
    for (const fits of [exact, noted]) {
      const all = T.filter(s => fits(f, s)), near = all.filter(s => s.dir === f.dir);
      // From another folder only when no other film could mean the same one.
      const pool = near.length ? near : all.filter(s => !F.some(g => g !== f && fits(g, s)));
      if (pool.length === 1) { out[n] = { sub: pool[0].path, how: fits === noted && doubtful(pool[0].stem.slice(f.stem.length)) ? 'tail' : 'name' }; return; }
      if (all.length) { out[n] = { many: true }; return; }
    }
  });
  if (!close) {
    const taken = new Set(out.map(o => o.sub).filter(Boolean)), free = T.filter(s => !taken.has(s.path)), E = F.map(f => episode(f.stem)), G = free.map(s => episode(s.stem));
    E.forEach((e, n) => { if (!e || out[n].sub || out[n].many) return; const s = free.filter((_, i) => G[i] === e); if (!s.length) return; out[n] = s.length === 1 && E.filter(x => x === e).length === 1 ? { sub: s[0].path, how: 'episode' } : { many: true }; });
  }
  const used = new Set(out.map(o => o.sub)); return { films: out, rest: subs.filter(p => !used.has(p)) };
}
/** Where the dialog opens: the folder that all share, or the one of the first. */
export const startIn = films => { const f = films.find(x => x.path); return f ? folderOf(f.path) + (/^[a-z]:$/i.test(folderOf(f.path)) ? '\\' : '') : null; };
/** The options of a film together with the subtitle that it was given for itself. */
export function withSub(opts, sub) {
  if (!sub) return opts; const o = { ...opts, sub_ext: sub.path, sub_burn: sub.burn, sub_only: !!sub.only, sub_burn_track: null };
  // It was asked for after "no subtitles": then it is the only one.
  return o.no_subs ? { ...o, no_subs: false, sub_tracks: [] } : o;
}
/** What becomes of subtitles in a format (as `recipe_plan` in formats.rs does it): 'add' and 'burn' for one that the user asked for, 'own' for those that stay in the film; nothing when none will be there. */
export function subPlan(media, format, kind, o) {
  if (media.kind !== 'video' || kind !== 'video' || o.no_subs) return null;
  const tracks = media.sub_tracks ?? [], holds = format === 'copy' || /^(mp4|mkv|webm|mov)_/.test(format), title = x => [x.lang, x.title].filter(Boolean).join(' ') || x.codec?.toUpperCase();
  const burn = o.sub_burn && format !== 'copy';
  // Those made of pictures stay only in MKV; "same quality" becomes MKV because of them.
  const stay = holds ? tracks.filter(x => !(o.sub_only && o.sub_ext) && !(burn && !o.sub_ext && x.index === o.sub_burn_track) && (!o.sub_tracks || o.sub_tracks.includes(x.index)) && (!x.drawn || format === 'copy' || format.startsWith('mkv_'))) : [];
  const names = stay.map(title), own = stay.length > 0;
  if (o.sub_ext) { if (burn || holds) return { how: burn ? 'burn' : 'add', own, names: [nameOf(o.sub_ext), ...names] }; }
  else if (burn) { const x = tracks.find(x => x.index === o.sub_burn_track); if (x) return { how: 'burn', own, names: [title(x), ...names] }; }
  return own ? { how: 'own', own: false, names } : null;
}
