// New versions from MorfZ's own page. Nothing is fetched before the user presses the button.
import { h } from './dom.js';
import { t } from './words.js';

const { invoke } = window.__TAURI__.core;
let box = null, getting = '', keep = {};
const shut = () => { box?.remove(); box = null; };
function show(title, text, ...buttons) { shut(); box = h('div', { class: 'job note', id: 'newer', role: 'status', style: 'grid-template-columns:minmax(0,1fr)' }, h('b', {}, title), h('span', {}, text), h('div', { class: 'end', style: 'grid-column:1' }, buttons.map(([word, go, main]) => h('button', { class: 'btn small' + (main ? ' main' : ''), onclick: go }, t(word))))); document.getElementById('jobs').append(box); }
/** `asked`: the user wants to know now, and hears it also when there is nothing. `keep`: the settings, how to save them, what must not be broken off, and how to close. */
export async function look(k, asked) {
  keep = k; const { set, save } = k; if (getting || !asked && (!set.updates || Date.now() - set.looked < 20 * 3600e3)) return;
  let n; try { n = await invoke('update_look'); } catch (e) { console.info('update', e); if (asked) show(t('u_bad'), '', ['close', shut]); return; }
  set.looked = Date.now(); save(); if (!n) { if (asked) show(t('u_none'), '', ['close', shut]); return; } if (!asked && set.skipped === n.version) return;
  show(t('u_new', n.version), t(n.install ? 'u_how' : 'u_hand'), ['u_not', () => { set.skipped = n.version; save(); shut(); }], [n.install ? 'u_go' : 'u_page', () => n.install ? go(n.version) : (shut(), invoke('update_page')), true]);
}
async function go(version) {
  if (keep.busy()) { box.querySelector('span').textContent = t('u_busy'); return; }
  getting = version; show(t('u_get', version, 0), '', ['cancel', () => { invoke('update_stop'); }]);
  try { await invoke('update_go'); show(t('u_open'), ''); await keep.close(); } catch (e) { shut(); if (e !== 'stopped') show(t(e === 'wrong' ? 'u_wrong' : 'u_bad'), '', ['close', shut]); } finally { getting = ''; }
}
window.__TAURI__.event.listen('update', e => { if (getting && box) box.querySelector('b').textContent = t('u_get', getting, Math.floor(e.payload * 100)); });
