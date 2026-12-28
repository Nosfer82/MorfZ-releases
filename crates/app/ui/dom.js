// Small building blocks shared by the window and its forms.
import { t } from './words.js';

/** Builds an element. Text always goes in as text, so a file name can never become markup. */
export function h(tag, props = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (v == null || v === false) continue;
    if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else if (k === 'class') e.className = v;
    else if (k === 'value' || k === 'checked') e[k] = v;
    else e.setAttribute(k, v === true ? '' : v);
  }
  e.append(...kids.flat(Infinity).filter(k => k != null && k !== false));
  return e;
}

let sheets = 0;
/** Shows a dialog; its promise gives what `close` was called with, or null for Cancel and Esc. */
export function sheet(build, wide) {
  return new Promise(res => {
    const back = document.activeElement;
    const d = h('dialog', { class: 'sheet' + (wide ? ' wide' : '') });
    const close = (v = null) => { if (!d.isConnected) return; d.close(); d.remove(); back?.focus?.(); res(v); };
    d.append(...build(close, d).filter(Boolean));
    const title = d.querySelector('h2');
    if (title) { title.id ||= 'sheet' + ++sheets; d.setAttribute('aria-labelledby', title.id); }
    d.addEventListener('cancel', e => { e.preventDefault(); close(); });
    d.addEventListener('close', () => close());
    document.body.append(d);
    d.showModal();
  });
}
/** Cancel and the main button; Enter presses the main one. */
export function ends(close, word, value) {
  const go = () => { const v = value(); if (v) close(v); };
  queueMicrotask(() => document.querySelector('dialog:last-of-type')?.addEventListener('keydown', e => { if (e.key === 'Enter' && e.target.tagName === 'INPUT' && e.target.type !== 'checkbox') { e.preventDefault(); go(); } }));
  return h('div', { class: 'end' }, h('button', { class: 'btn', onclick: () => close() }, t('cancel')), h('button', { class: 'btn main', onclick: go }, word));
}
export const tell = (title, text) => sheet(close => [h('h2', {}, title), h('p', {}, text), h('div', { class: 'end' }, h('button', { class: 'btn main', autofocus: true, onclick: () => close() }, t('ok')))]);
/** A question with named answers; the last one is the main button. With `danger`, Enter means Cancel. */
export const choose = (title, text, answers, danger) => sheet(close => [h('h2', {}, title), text && h('p', {}, text), h('div', { class: 'end' }, h('button', { class: 'btn', autofocus: danger, onclick: () => close() }, t('cancel')), answers.map(([v, word], i) => h('button', { class: 'btn' + (i < answers.length - 1 ? '' : danger ? ' danger' : ' main'), autofocus: !danger && i === answers.length - 1, onclick: () => close(v) }, word)))]);
