"""Writes docs/Licences.txt: the licence texts that must travel with MorfZ."""
import glob, os, subprocess
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
reg = glob.glob(os.path.expanduser('~/.cargo/registry/src/*/'))[0]
tree = subprocess.run(['cargo', 'tree', '-e', 'normal', '--target', 'x86_64-pc-windows-msvc', '--prefix', 'none', '--format', '{p}|{l}'],
                      capture_output=True, text=True, encoding='utf8', cwd=root + '/crates/app', check=True).stdout
crates = sorted({l.replace(' (*)', '') for l in tree.splitlines() if '|' in l and '(proc-macro)' not in l and not l.startswith('morfz ')})
read = lambda p: open(p, encoding='utf8', errors='replace').read().strip()
groups = {}
for c in crates:
    name, lic = c.split('|'); n, v = name.split()[:2]; folder = f'{reg}{n}-{v[1:]}'
    files = sorted(glob.glob(folder + '/LICEN[SC]E*') + glob.glob(folder + '/COPYING*') + glob.glob(folder + '/fonts/*.txt'))
    body = '\n\n'.join(read(p) for p in files if os.path.isfile(p) and not ('APACHE' in os.path.basename(p).upper() and 'MIT' in lic))
    groups.setdefault(body, []).append(f'{n} {v} ({lic})')
out = ['Built into MorfZ.exe, with thanks to everybody who wrote them:\n']
for body, names in sorted(groups.items(), key=lambda g: g[1]):
    out.append('-' * 78 + '\n' + '\n'.join(names) + '\n' + '-' * 78 + '\n' + (body or 'Its package has no licence text; the whole text of the licence named above is at the end of this file.') + '\n')
# The terms of the program itself first; at the end the whole texts for parts whose package has none.
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""
def whole(mark, end):
    for p in filter(os.path.isfile, sorted(glob.glob(reg + '*/LICENSE*'))):
        t = open(p, encoding='utf8', errors='replace').read()
        if mark in t[:400] and end in t: return t.strip()
    raise SystemExit('no whole text: ' + mark)
def ends():
    line = '=' * 78
    return ['\n'.join([line, 'Whole texts of licences, for the parts above whose package has none', line,
        'The source code of every part named "name v1.2.3" is at https://crates.io/crates/<name>, unchanged. The copyright belongs to the authors named there.', '',
        'MIT License', '', 'Copyright (c) the authors of the part', '', MIT, '', '-' * 78, whole('Apache License', 'END OF TERMS AND CONDITIONS'), '', '-' * 78, whole('Mozilla Public License', 'Incompatible With Secondary Licenses'), '', '-' * 78, whole('Boost Software License', 'machine-executable object code')]) + '\n']
head = read(root + '/docs/PARTS.txt')
open(root + '/docs/Licences.txt', 'w', encoding='utf8', newline='\r\n').write('\n'.join([head + '\n\n' + '=' * 78 + '\n'] + out + ends()))
print(len(crates), 'parts; without text:', [n for b, ns in groups.items() if not b for n in ns])
