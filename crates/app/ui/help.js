// The guide in the window: F1 or the button. Everything in it lies on the PC.
import { h, sheet } from './dom.js';
import { t, pick } from './words.js';
import { connect, guide } from './help-text.js';

/** `exe`: where this MorfZ lies, for those who connect an assistant. */
export function openHelp(exe) {
  const list = guide(pick([0, 1])), code = connect(exe);
  return sheet((close, d) => {
    d.classList.add('help');
    const said = h('span', { class: 'good', role: 'status' });
    const part = b => b.kind === 'p' ? h('p', {}, b.text) : b.kind === 'code' ? h('div', { class: 'code' }, h('pre', { tabindex: 0 }, code), h('button', { class: 'btn small', onclick: () => navigator.clipboard.writeText(code).then(() => { said.textContent = t('copied'); }, () => { said.textContent = t('copy_bad'); }) }, t('copy')), said) : h(b.kind, {}, b.items.map(i => h('li', {}, i)));
    const text = h('div', { class: 'text scroll', tabindex: 0, role: 'document' }, list.map(c => h('section', { 'data-id': c.id }, h('h3', {}, c.title), c.body.map(part))));
    const mark = id => { for (const b of nav.children) { if (b.dataset.id === id) b.setAttribute('aria-current', 'true'); else b.removeAttribute('aria-current'); } };
    const nav = h('nav', { class: 'scroll', 'aria-label': t('contents') }, list.map((c, n) => h('button', { type: 'button', autofocus: !n, 'data-id': c.id, onclick: () => { const s = text.querySelector(`[data-id="${c.id}"]`); text.scrollTop = s.offsetTop - text.offsetTop; mark(c.id); } }, c.title)));
    // The chapter that one reads is marked; the last ones never reach the top.
    text.onscroll = () => { const all = [...text.children], y = text.scrollTop + text.offsetTop + 24, end = text.scrollTop + text.clientHeight >= text.scrollHeight - 2, now = nav.querySelector('[aria-current]')?.dataset.id, s = all.filter(x => x.offsetTop <= y).at(-1) ?? all[0]; if (!end || !all.some(x => x.dataset.id === now && x.offsetTop >= s.offsetTop)) mark(s.dataset.id); };
    mark(list[0].id);
    return [h('h2', {}, t('help')), h('div', { class: 'book' }, nav, text), h('div', { class: 'end' }, h('button', { class: 'btn main', onclick: () => close() }, t('close')))];
  }, true);
}
