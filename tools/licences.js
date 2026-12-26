// Writes docs/THIRD-PARTY.txt: whose code is in the program, and under which licence.
// Run with `node tools/licences.js` after a change to Cargo.lock.
const { execSync } = require('child_process');
const fs = require('fs');
const path = require('path');
const root = path.join(__dirname, '..');
const run = c => execSync(c, { cwd: root, maxBuffer: 1 << 26, stdio: ['ignore', 'pipe', 'ignore'] }).toString();

const inside = new Set(run('cargo tree --locked -p rancor-shell -e normal --target x86_64-pc-windows-msvc --prefix none --format {p}')
    .split('\n').map(l => l.split(' ').slice(0, 2).join(' ')).filter(l => l && !l.startsWith('rancor-')));
const all = JSON.parse(run('cargo metadata --locked --format-version 1')).packages.filter(p => inside.has(`${p.name} v${p.version}`));
all.sort((a, b) => (a.name + a.version < b.name + b.version ? -1 : 1));
if (all.length !== inside.size) throw new Error('some packages were not found');

const texts = new Map();
let out = 'Rancor is under the GNU GPL, version 3. It contains the following, each under its own licence.\nThe texts are below the list.\n\n';
for (const p of all) {
    out += `${p.name} ${p.version}  ${p.license}\n    ${p.repository || p.homepage || ''}\n`;
    const dir = path.dirname(p.manifest_path);
    const files = fs.readdirSync(dir).filter(f => /^(licen[sc]e|copying|unlicense|notice)/i.test(f) && fs.statSync(path.join(dir, f)).isFile());
    if (!files.length) console.warn(`no licence text in ${p.name}`);
    for (const f of files) {
        const t = fs.readFileSync(path.join(dir, f), 'utf8').replace(/\r/g, '').trim();
        texts.set(t, [...(texts.get(t) || []), `${p.name} ${p.version}`]);
    }
}
out += 'Emoji names (Unicode CLDR)  Unicode-3.0\n    https://github.com/unicode-org/cldr-json\n';
texts.set(fs.readFileSync(path.join(__dirname, 'unicode-licence.txt'), 'utf8').replace(/\r/g, '').trim(), ['Emoji names (Unicode CLDR)']);
for (const [t, who] of texts) out += `\n${'='.repeat(80)}\n${who.join(', ')}\n${'='.repeat(80)}\n\n${t}\n`;
fs.writeFileSync(path.join(root, 'docs', 'THIRD-PARTY.txt'), out);
console.log(`${all.length} packages, ${texts.size} texts`);
