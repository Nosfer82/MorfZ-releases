// The window that installs, updates and removes MorfZ.
import { t, all, speak } from './words.js';
import { h } from './dom.js';
import { win as winIcon } from './icons.js';

const { invoke } = window.__TAURI__.core, win = window.__TAURI__.window.getCurrentWindow(), box = document.getElementById('setup');
const now = await invoke('setup_state');
speak(now.language === 'el');
document.documentElement.className = 'tinted winb' + (matchMedia('(prefers-color-scheme: dark)').matches ? ' dark' : '');
invoke('set_look', { theme: '', glass: 'tinted' }).catch(console.error);
const why = e => all['e_' + e] ? t('e_' + e) : String(e).replace(/^disk: /, '');
const page = (title, text, body, ...buttons) => box.replaceChildren(
  h('button', { class: 'shut', 'aria-label': t('close'), onclick: () => win.close() }, winIcon('close')),
  h('header', { 'data-tauri-drag-region': true }, h('img', { src: 'logo.png', alt: '' }), h('div', {}, h('h1', {}, title), h('p', {}, text))), h('div', { class: 'form' }, body), h('div', { class: 'end' }, buttons));
const btn = (word, go, kind = '') => h('button', { class: 'btn ' + kind, autofocus: !!kind, onclick: go }, t(word));
const busy = word => page(t(word), t('i_wait'), h('div', { class: 'meter track busy' }, h('i')));
const failed = (e, again) => page(t('i_failed'), why(e), null, btn('close', () => win.close()), btn('again', again, 'main'));
const tick = (word, on, small) => { const i = h('input', { type: 'checkbox', checked: on }); return [i, h('label', { class: 'check' }, i, h('span', {}, t(word), small ? h('small', {}, t(small)) : null))]; };

let tried = false;
function install() {
  if (!now.complete) return page(t('i_failed'), t('i_incomplete'), null, btn('close', () => win.close(), 'main'));
  const dir = h('input', { class: 'in', id: 'folder', value: now.folder, spellcheck: 'false' });
  const [menu, a] = tick('i_menu', now.start_menu), [desk, b] = tick('i_desk', now.desktop);
  const pick = async () => { const p = await invoke('choose_folder'); if (p) dir.value = /[\\/]morfz$/i.test(p) ? p : p.replace(/[\\/]$/, '') + '\\MorfZ'; };
  const go = async () => {
    const choice = { folder: dir.value.trim(), start_menu: menu.checked, desktop: desk.checked };
    busy('i_installing');
    try { await invoke('setup_install', { choice }); } catch (e) { Object.assign(now, choice); return failed(e, install); }
    // Asked for from the program itself: it comes back without another click.
    if (now.auto) { await invoke('setup_open'); return win.close(); }
    page(t('i_done'), t('i_doneW'), h('p', { class: 'note' }, t('i_next')), btn('close', () => win.close()), btn('i_open', async () => { await invoke('setup_open'); win.close(); }, 'main'));
  };
  page(t(now.installed ? 'i_update' : 'i_install'), t('i_version', now.version), [h('div', { class: 'f' }, h('label', { class: 'lab', for: 'folder' }, t('i_folder')), h('div', { class: 'with' }, dir, h('button', { class: 'btn', onclick: pick }, t('i_choose')))), a, b],
    btn('cancel', () => win.close()), btn(now.installed ? 'i_updateDo' : 'i_installDo', go, 'main'));
  if (now.auto && !tried) { tried = true; go(); }
}
function remove() {
  if (!now.installed) return page(t('i_failed'), t('e_not_installed'), null, btn('close', () => win.close(), 'main'));
  const [keep, a] = tick('i_keep', true, 'i_keepW');
  page(t('i_remove'), t('i_removeW'), a, btn('cancel', () => win.close()), btn('i_removeDo', async () => {
    const k = keep.checked; busy('i_removing');
    try { await invoke('setup_remove', { keep: k }); } catch (e) { return failed(e, remove); }
    page(t('i_removed'), t('i_removedW'), null, btn('close', () => win.close(), 'main'));
  }, 'danger'));
}
now.removes ? remove() : install();
await win.show(); await win.setFocus();
document.documentElement.dataset.ready = '1';
addEventListener('keydown', e => { if (e.key === 'Escape') win.close(); });
