// node tools/manual.mjs <file>: the guide of the window as one page that needs nothing else, for the packages. The text is in crates/app/ui/help-text.js.
import fs from 'node:fs';
import { connect, guide } from '../crates/app/ui/help-text.js';
const safe = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const part = b => b.kind === 'p' ? `<p>${safe(b.text)}</p>` : b.kind === 'code' ? `<pre>${safe(connect('C:\\...\\MorfZ.exe'))}</pre>` : `<${b.kind}>${b.items.map(i => `<li>${safe(i)}</li>`).join('')}</${b.kind}>`;
const book = (at, lang, title, contents, other, back) => { const l = guide(at); return `<article lang="${lang}" id="${lang}"><h1>${title}</h1><p><a href="#${other[0]}">${other[1]}</a></p><nav aria-label="${contents}"><ul>${l.map(c => `<li><a href="#${lang}-${c.id}">${safe(c.title)}</a></li>`).join('')}</ul></nav>${l.map(c => `<section id="${lang}-${c.id}"><h2>${safe(c.title)}</h2>${c.body.map(part).join('')}</section>`).join('\n')}<p><a href="#${lang}">${back}</a></p></article>`; };
fs.writeFileSync(process.argv[2], `<!doctype html>
<html lang="el"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>MorfZ</title><style>:root{color-scheme:light dark}body{font:16px/1.6 "Segoe UI",sans-serif;max-width:46em;margin:0 auto;padding:24px}h2{margin-top:2em}li{margin:.35em 0}pre{padding:12px;border:1px solid #8888;border-radius:8px;overflow:auto}article+article{margin-top:5em;border-top:1px solid #8888}</style></head><body>
${book(1, 'el', 'Οδηγός του MorfZ', 'Περιεχόμενα', ['en', 'In English'], 'Πάνω')}
${book(0, 'en', 'The MorfZ guide', 'Contents', ['el', 'Στα ελληνικά'], 'Top')}
</body></html>
`);
