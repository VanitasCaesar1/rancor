// The desktop: scenes that follow the scroll, one piece of glass that flows between them, and claws.
import { glass, letters } from './glass.js';
const root = document.documentElement, $ = s => document.querySelector(s), $$ = s => [...document.querySelectorAll(s)];
const desk = $('.desk'), clamp = (v, a, b) => Math.min(b, Math.max(a, v)), hex = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16) / 255);

(function tell() {
  const now = new Date();
  $('#clock').textContent = now.toLocaleDateString('en-GB', { weekday: 'short', day: 'numeric' }) + '  ' + now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  setTimeout(tell, 60000 - now % 60000 + 50);
})();

const world = (seed, ...c) => ({ seed, c: new Float32Array(c.flatMap(hex)) });
const OLD = world(-1, '#7d8ca3', '#aab6c6', '#aab6c6', '#aab6c6', '#aab6c6');
const EMBER = world(1.0, '#1a0410', '#6a0a24', '#e02a26', '#ff7a1c', '#ffd27a'), COBALT = world(2.3, '#040a26', '#0d2390', '#1f57ff', '#36c5ff', '#e2fbff');
const ORCHID = world(3.7, '#190424', '#5a0d80', '#d41fa4', '#ff6f9c', '#ffe0c4'), REEF = world(5.2, '#02171a', '#054a42', '#06a06c', '#a4ea3a', '#f6ffbe');
const HONEY = world(6.1, '#1c0d02', '#6e3603', '#ee9a02', '#ffd640', '#fff8d6'), ROSE = world(7.9, '#1f040c', '#8a0f38', '#ff3d5e', '#ff9d8a', '#ffeccf');
const INK = world(9.4, '#030408', '#0c1018', '#2b3444', '#8496ad', '#f4f8ff'), DAY = world(4.4, '#fdf3e6', '#ffe3c2', '#ffb98f', '#8fd0ff', '#ffffff');
const ORDER = [['top', EMBER], ['glass', COBALT], ['search', ORCHID], ['windows', REEF], ['panels', HONEY], ['island', COBALT], ['files', ROSE], ['draw', EMBER], ['rest', INK], ['install', DAY]];

let W = 0, H = 0, S = 1, now = 0, shown = OLD, next = EMBER, ripping = null, born = false;
let time = 0, pace = 1, last = 0, awake = 0, running = false, seen = true, dirty = true;
const gpu = root.classList.contains('live') && glass($('#gl'));
if (!gpu) root.classList.remove('live');
else {
  // In the film the places to jump to lie along the scroll, not on the scenes.
  $$('.ch').forEach(c => { c.id = 'scene-' + c.id; });
  $$('.mark').forEach(m => { m.id = m.dataset.id; });
  if (location.hash.length > 1) document.getElementById(location.hash.slice(1))?.scrollIntoView({ behavior: 'instant' });
  $('#gl').addEventListener('webglcontextlost', e => e.preventDefault());
  $('#gl').addEventListener('webglcontextrestored', () => location.reload());
}

/* ---- The dock ---- */
const dock = $('.dock'), icons = [...dock.querySelectorAll('a')];
let grow = 0, goal = 0, at = 0;
function lens() {
  if (!goal && !grow) return;
  grow += (goal - grow) * .24;
  if (Math.abs(goal - grow) < .004) grow = goal;
  const pill = desk.dataset.bar === 'pill', step = (pill ? 24 : 48) + 6, r = dock.getBoundingClientRect(), mid = r.left + r.width / 2;
  icons.forEach((a, i) => {
    const d = Math.min(1, Math.abs(at - (mid + (i - (icons.length - 1) / 2) * step)) / 130);
    a.style.setProperty('--m', (1 + (pill ? 0 : .55) * grow * (Math.cos(d * Math.PI) + 1) / 2).toFixed(3));
  });
}
dock.addEventListener('pointermove', e => { if (e.pointerType === 'mouse') { goal = 1; at = e.clientX; wake(); } });
dock.addEventListener('pointerleave', () => { goal = 0; wake(); });

/* ---- What the visitor sets ---- */
const set = { tint: .22, bend: 1, kind: 'liquid' };
const LOD = { liquid: 3.1, frosted: 5.4, plain: 3 };
for (const id of ['tint', 'bend']) {
  const r = $('#' + id), go = () => { set[id] = r.value / 100; r.style.setProperty('--at', (r.value - r.min) / (r.max - r.min) * 100 + '%'); wake(); };
  r.addEventListener('input', go); go();
}
$$('[name=kind]').forEach(r => r.addEventListener('change', () => { set.kind = r.value; wake(); }));
$$('[name=bar]').forEach(r => r.addEventListener('change', () => { desk.dataset.bar = r.value; icons.forEach(a => a.style.removeProperty('--m')); grow = goal = 0; wake(); }));

/* ---- The search ---- */
const PLACES = [
  ['Files', 'files', 'files', 'App'], ['Settings', 'glass', 'settings', 'App'], ['Terminal', 'windows', 'terminal', 'Open window'], ['Paint', 'draw', 'paint', 'App'],
  ['Sticky Notes', 'panels', 'sticky', 'App'], ['Notepad', 'windows', 'notes', 'App'], ['Download Rancor', 'install', 'downloads', 'Get it'], ['Recycle Bin', 'leave', 'bin', 'Remove it again'],
  ['Screenshot and drawing', 'draw', 'paint', 'Win+Shift+S'], ['Notification Centre', 'panels', 'sticky', 'Win+N'], ['All windows', 'windows', 'terminal', 'Win+Tab'],
  ['Clear or frosted glass', 'glass', 'settings', 'Setting'], ['Keyboard shortcuts', 'keys', 'start', 'List'], ['What goes online', 'online', 'settings', 'Privacy'],
];
const find = $('#find'), found = $('#found');
let pick = 0;
function sum(q) {
  if (!/^[\d\s+\-*/().,x×÷]+$/.test(q) || !/\d\s*[+\-*/x×÷]\s*[\d(.]/.test(q)) return null;
  try { const v = Function('return (' + q.replace(/[x×]/g, '*').replace(/÷/g, '/').replace(/,/g, '.').replace(/\b0+(?=\d)/g, '') + ')')(); return Number.isFinite(v) ? +v.toFixed(8) : null; } catch { return null; }
}
function seek(q, chosen = 0) {
  q = q.trim().toLowerCase(); pick = chosen; found.textContent = '';
  const row = (inner, cls) => { const li = document.createElement('li'); li.className = cls || ''; li.append(...inner); found.append(li); return li; };
  const v = sum(q), el = (t, text) => Object.assign(document.createElement(t), { textContent: text });
  if (v !== null) { const a = el('a', '= ' + v.toLocaleString('en-GB', { maximumFractionDigits: 6 })); a.className = 'sum'; row([a]); }
  const score = n => { n = n.toLowerCase(); return n.startsWith(q) ? 0 : n.includes(' ' + q) ? 1 : n.includes(q) ? 2 : 9; };
  PLACES.map(p => [score(p[0]), p]).filter(p => q ? p[0] < 9 : true).sort((a, b) => a[0] - b[0]).slice(0, v === null ? 6 : 3).forEach(([, p]) => {
    const a = document.createElement('a'), i = new Image(34, 34);
    a.href = '#' + p[1]; a.tabIndex = -1; i.src = `img/i-${p[2]}.webp`; i.alt = '';
    a.append(i, el('b', p[0]), el('small', p[3])); row([a]);
  });
  if (!found.children.length) row([Object.assign(el('a', 'Nothing here is called that. In Rancor, Enter would search the web.'), { className: 'none' })]);
  mark();
}
const mark = () => [...found.children].forEach((l, i) => i === pick ? l.setAttribute('aria-current', 'true') : l.removeAttribute('aria-current'));
let mine = false, typing;
find.addEventListener('focus', () => { if (!mine) { mine = true; clearTimeout(typing); find.value = ''; seek(''); } });
find.addEventListener('input', () => seek(find.value));
find.addEventListener('keydown', e => {
  const n = found.children.length;
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); pick = (pick + (e.key === 'ArrowDown' ? 1 : n - 1)) % n; mark(); }
  if (e.key === 'Enter') { found.children[pick]?.querySelector('a[href]')?.click(); find.blur(); }
});
seek('');
// Until somebody takes over, it types by itself.
function show(words = ['scre', '48*1.19', 'files'], w = 0, n = 0) {
  clearTimeout(typing);
  if (mine || now !== 2) return;
  const t = words[w];
  find.value = t.slice(0, n); seek(find.value);
  if (n < t.length) typing = setTimeout(show, n ? 95 + Math.random() * 90 : 650, words, w, n + 1);
  else if (w + 1 < words.length) typing = setTimeout(show, 1900, words, w + 1, 0);
}

/* ---- Windows that can be thrown about ---- */
let layer = 1;
$$('.win').forEach(w => {
  let from, x = 0, y = 0, v = [0, 0], last;
  const put = () => { w.style.setProperty('--dx', x + 'px'); w.style.setProperty('--dy', y + 'px'); };
  w.addEventListener('pointerdown', e => { from = [e.clientX - x, e.clientY - y]; last = [e.clientX, e.clientY]; v = [0, 0]; w.setPointerCapture(e.pointerId); w.classList.add('held'); w.style.zIndex = ++layer; e.stopPropagation(); });
  w.addEventListener('pointermove', e => { if (!from) return; x = e.clientX - from[0]; y = e.clientY - from[1]; v = [v[0] * .6 + (e.clientX - last[0]) * .4, v[1] * .6 + (e.clientY - last[1]) * .4]; last = [e.clientX, e.clientY]; put(); });
  const drop = () => {
    if (!from) return;
    from = null; w.classList.remove('held'); x += v[0] * 14; y += v[1] * 14; put();
    // Whatever flies off the desktop comes back.
    requestAnimationFrame(() => setTimeout(() => { const r = w.getBoundingClientRect(), d = desk.getBoundingClientRect(); if (r.right < d.left + 60 || r.left > d.right - 60 || r.bottom < d.top + 60 || r.top > d.bottom - 90) { x = y = 0; put(); } }, 800));
  };
  w.addEventListener('pointerup', drop); w.addEventListener('pointercancel', drop);
});

/* ---- The pen ---- */
const pen = $('#pen'), ink = pen.getContext('2d'), undo = $('#undo'), lines = [];
function redraw() {
  const r = devicePixelRatio || 1; pen.width = pen.clientWidth * r; pen.height = pen.clientHeight * r;
  ink.strokeStyle = '#fff04a'; ink.lineWidth = 5 * r; ink.lineCap = ink.lineJoin = 'round';
  for (const l of lines) {
    ink.beginPath(); ink.moveTo(l[0][0] * pen.width, l[0][1] * pen.height);
    for (let i = 1; i < l.length; i++) { const a = l[i], b = l[i + 1] || a; ink.quadraticCurveTo(a[0] * pen.width, a[1] * pen.height, (a[0] + b[0]) / 2 * pen.width, (a[1] + b[1]) / 2 * pen.height); }
    ink.stroke();
  }
  undo.hidden = !lines.length;
}
const spot = e => [e.offsetX / pen.clientWidth, e.offsetY / pen.clientHeight];
let drawing = false;
pen.addEventListener('pointerdown', e => { drawing = true; pen.setPointerCapture(e.pointerId); lines.push([spot(e)]); redraw(); e.stopPropagation(); });
pen.addEventListener('pointermove', e => { if (drawing) { lines.at(-1).push(spot(e)); redraw(); } });
for (const t of ['pointerup', 'pointercancel']) pen.addEventListener(t, () => drawing = false);
undo.addEventListener('click', () => { lines.pop(); redraw(); });

/* ---- Getting it ---- */
const film = $('#film'), clip = film.querySelector('video'), got = $('#got');
// Nobody sees the desktop behind these, so it need not be drawn.
const top = d => { if (d.open) return; d.showModal(); seen = false; };
for (const d of [film, got]) {
  d.addEventListener('close', () => { clip.pause(); seen = true; wake(); if (location.hash === '#film') history.replaceState(null, '', location.pathname); });
  d.addEventListener('click', e => { if (e.target === d) d.close(); });
}
function play() { if (!clip.src) clip.src = 'film.mp4'; top(film); clip.play().catch(() => {}); }
$$('[data-film]').forEach(a => a.addEventListener('click', e => { if (e.ctrlKey || e.metaKey || e.shiftKey) return; e.preventDefault(); play(); }));
$$('a.button[href$="rancor-setup.exe"]').forEach(a => a.addEventListener('click', () => setTimeout(top, 500, got)));
$$('[data-copy]').forEach(b => b.addEventListener('click', async () => {
  let ok = true;
  try { await navigator.clipboard.writeText(b.dataset.copy); } catch { ok = false; getSelection().selectAllChildren(b.previousElementSibling); }
  $('#said').textContent = b.textContent = ok ? 'Copied' : 'Ctrl+C';
  clearTimeout(b.t); b.t = setTimeout(() => { b.textContent = 'Copy'; }, 2200);
}));
if (location.hash === '#film') { clip.src = 'film.mp4'; top(film); }
addEventListener('hashchange', () => { if (location.hash === '#film') play(); });

/* ---- Claws ---- */
const mask = document.createElement('canvas'), mc = mask.getContext('2d');
const scars = [], rnd = (a, b) => a + Math.random() * (b - a);
// A scar is a path, torn by three claws. `open` says how wide it gapes for its age.
function tear(points, wide, gap, age, life, whole) {
  const n = points.length;
  if (n < 2) return;
  for (let c = -1; c <= 1; c++) {
    const late = (c + 1) * .055, t = age - late;
    if (t <= 0) continue;
    const reach = whole ? clamp(t / .3, 0, 1) : 1, gape = whole ? clamp((t - .16) / .5, 0, 1) ** 2.2 : 0;
    const w = whole ? wide * (.12 + gape) : wide * (c ? .72 : 1) * clamp((life - t) / (life * .55), 0, 1) ** .7;
    const up = [], down = [], m = Math.max(2, Math.ceil((n - 1) * reach) + 1);
    for (let i = 0; i < Math.min(m, n); i++) {
      const a = points[Math.max(0, i - 1)], b = points[Math.min(n - 1, i + 1)], len = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
      const nx = -(b[1] - a[1]) / len, ny = (b[0] - a[0]) / len, f = i / (Math.min(m, n) - 1 || 1);
      const taper = Math.sin(Math.PI * clamp(f, .001, .999)) ** .75, h = w * (taper * (1 - gape) + gape) * .5;
      const j = points[i][2 + (c + 1)] * Math.min(h, 16), o = c * gap * (.75 + .25 * taper);
      up.push([points[i][0] + nx * (o + h + j), points[i][1] + ny * (o + h + j)]);
      down.push([points[i][0] + nx * (o - h + j * .4), points[i][1] + ny * (o - h + j * .4)]);
    }
    mc.beginPath(); up.concat(down.reverse()).forEach((p, i) => i ? mc.lineTo(p[0], p[1]) : mc.moveTo(p[0], p[1])); mc.fill();
  }
}
const rough = (x, y) => [x, y, rnd(-.35, .35), rnd(-.35, .35), rnd(-.35, .35)];
function across() {
  // From the top right to the bottom left, a little beyond the screen.
  const a = [W * rnd(.72, .86) + H * .2, -H * .25], b = [W * rnd(.14, .28) - H * .2, H * 1.25], v = [];
  for (let i = 0; i <= 26; i++) { const f = i / 26, bow = Math.sin(f * Math.PI) * W * .05; v.push(rough(a[0] + (b[0] - a[0]) * f + bow, a[1] + (b[1] - a[1]) * f)); }
  return v;
}

/* ---- The film ---- */
const scenes = $$('.ch'), shapes = [], fixed = $$('[data-fixed]'), GLASS_MAX = 14;
const spring = (v = 0) => ({ x: v, v: 0, to: v });
const step = (s, dt, stiff, damp) => { s.v += ((s.to - s.x) * stiff - s.v * damp) * dt; s.x += s.v * dt; };
const words = $$('.word').map((el, i) => ({ el, i, melt: spring(70), rect: [0, 0, 1, 1], k: 1, on: false, at: scenes.indexOf(el.closest('.ch')) }));
const pointer = { x: 0, y: 0, in: false }, drop = { x: spring(), y: spring(), r: spring() }, lean = [0, 0], shade = [0, 0, 0, 0].map(() => spring());
const tint = { t: spring(.3), f: spring(3), b: spring(1), light: spring(0), dark: spring(0) };

const rect = (el, d) => { const r = el.getBoundingClientRect(); return [r.left - d.left, r.top - d.top, r.width, r.height]; };
let home = [];
function measure() {
  const d = desk.getBoundingClientRect();
  if (d.width !== W || d.height !== H || dirty) {
    W = d.width; H = d.height; dirty = false;
    gpu.size(W, H, S); mask.width = Math.ceil(W / 2); mask.height = Math.ceil(H / 2);
    for (const w of words) {
      const [x, y, rw, most] = rect(w.el, d), low = rect(w.el.parentElement.querySelector('.low'), d), rh = Math.max(60, Math.min(most, low[1] - y - 22)), tall = rw / rh < 1.7 && w.el.dataset.lines.includes(' ');
      const key = tall ? 'tall' : 'wide';
      if (w.key !== key) { w.key = key; w.f = letters(tall ? w.el.dataset.lines.split(' ') : [w.el.dataset.word], 'Anybody', w.at ? 'ultra-expanded' : tall ? 'condensed' : 'extra-condensed', w.at ? 900 : 760); gpu.word(w.i, w.f); }
      const iw = w.f.w - 2 * w.f.pad, ih = w.f.h - 2 * w.f.pad;
      w.k = Math.min(rw / iw, rh / ih);
      w.rect = [x + (rw - iw * w.k) / 2 - w.f.pad * w.k, y + (rh - ih * w.k) / 2 - w.f.pad * w.k, w.f.w * w.k, w.f.h * w.k];
    }
    home = scenes.map(s => ({
      panes: [...s.querySelectorAll('[data-glass]')].filter(p => p.offsetWidth).map(p => { const [x, y, w, h] = rect(p, d); return [x + w / 2, y + h / 2, w / 2, h / 2, +p.dataset.glass, p]; }),
      text: (t => { if (!t) return null; const [x, y, w, h] = rect(t, d); return [x + w / 2, y + h / 2, w / 2, h / 2]; })(s.querySelector('.words, .low, h2')),
    }));
    redraw();
  }
  return d;
}
function shape(i) { return shapes[i] ||= { p: [0, 0, 0, 0, 0].map(() => spring()), on: false }; }
const aim = (s, v, jump) => v.forEach((n, i) => { s.p[i].to = n; if (jump) { s.p[i].x = n; s.p[i].v = 0; } });
function lay(d) {
  // Bar and dock keep their place; the rest of the glass belongs to the scene.
  const pill = desk.dataset.bar === 'pill', dull = desk.classList.contains('dull');
  fixed.forEach((el, i) => {
    const s = shape(i), [x, y, w, h] = rect(el, d);
    if (el.dataset.fixed === 'dock') aim(s, dull ? [W / 2, H + 60, 90, 20, 20] : [x + w / 2, y + h / 2, w / 2, h / 2, pill ? h / 2 : 23], !s.on);
    else if (!pill || !w) aim(s, [W / 2, dull ? -60 : 4, W / 2 + 30, 28, 4], !s.on);
    else aim(s, [x + w / 2, y + h / 2, w / 2, h / 2, h / 2], !s.on);
    s.on = true;
  });
  const panes = born ? home[now].panes.map(p => { const [x, y, w, h] = rect(p[5], d); return [x + w / 2, y + h / 2, w / 2, h / 2, p[4]]; }) : [];
  for (let i = 0; i < 3; i++) {
    const s = shape(3 + i), p = panes[i];
    if (p) {
      if (!s.on) {
        // New glass comes out of what is there: another pane, or the middle of the word that melts.
        const o = shapes.slice(3).find(t => t.on && t !== s)?.p.map(v => v.x) || [W * (.3 + .2 * i), H * .32, 1, 1, 1];
        s.p.forEach((v, k) => { v.x = k < 2 ? o[k] : 2; v.v = 0; });
      }
      s.on = true; aim(s, p);
    } else if (s.on) {
      const o = panes[0] || [s.p[0].x + (W / 2 - s.p[0].x) * .3, now === 0 || ORDER[now][0] === 'rest' ? H * .34 : H * 1.2, 0, 0, 0];
      aim(s, [o[0], o[1], 0, 0, 0]); s.on = false;
    }
  }
}
function go(i) {
  if (i !== now || !desk.dataset.at) {
    now = i; desk.dataset.at = ORDER[i][0];
    scenes.forEach((s, k) => { s.classList.toggle('on', k === i && born); s.inert = k !== i; });
    icons.forEach(a => a.hash === '#' + ORDER[i][0] ? a.setAttribute('aria-current', 'true') : a.removeAttribute('aria-current'));
    clearTimeout(go.t);
    const stage = $('.stage'); stage.classList.remove('out');
    if (ORDER[i][0] === 'windows') go.t = setTimeout(() => stage.classList.add('out'), 750);
    if (i === 2) show(); else clearTimeout(typing);
  }
  if (born && !ripping && shown !== ORDER[i][1]) rip(ORDER[i][1]);
  wake();
}
function rip(to) { next = to; scars.length = 0; ripping = { t: 0, path: across() }; }
function ink_(w) { desk.dataset.ink = w === DAY ? 'dark' : 'light'; }

const box = new Float32Array(GLASS_MAX * 4), radii = new Float32Array(GLASS_MAX), wr = new Float32Array(8), wh = new Float32Array(6);
const slow = []; let tuned = 0;
function frame(t) {
  if (!running) return;
  const raw = (t - last) / 1000; last = t;
  const dt = clamp(raw, .001, .034);
  awake -= raw;
  // After a while without anybody it comes to rest, and then nothing is drawn at all.
  pace += ((awake > 1.5 ? 1 : 0) - pace) * Math.min(1, dt * 1.6);
  time += dt * pace;
  lens();
  const d = measure();
  lay(d);
  // Slow computers get fewer pixels rather than fewer pictures.
  if (raw < .2 && tuned < 3 && time > 1) { slow.push(raw); if (slow.length === 50) { slow.sort((a, b) => a - b); if (slow[30] > .024 && S > .6) { S *= .75; dirty = true; tuned++; } slow.length = 0; } }

  let moving = 0;
  for (let n = 0; n < 2; n++) {
    const h = dt / 2;
    shapes.forEach((s, i) => s.p.forEach((v, k) => step(v, h, i === 2 && desk.dataset.bar === 'mac' && k > 1 ? 900 : 150, i === 2 && desk.dataset.bar === 'mac' && k > 1 ? 60 : 17)));
    words.forEach(w => { w.melt.to = born && w.at === now ? 0 : 74; step(w.melt, h, w.melt.to ? 60 : 95, w.melt.to ? 17 : 12); });
    const inHand = pointer.in && now === 0 && born;
    drop.x.to = pointer.x; drop.y.to = pointer.y; drop.r.to = inHand || (pointer.in && ORDER[now][0] === 'rest') ? clamp(W * .026, 18, 40) : 0;
    step(drop.x, h, 190, 19); step(drop.y, h, 190, 19); step(drop.r, h, 120, 15);
    const day = shown === DAY || (ripping && next === DAY && ripping.t > .45), txt = born && home[now].text;
    tint.t.to = set.kind === 'plain' ? 1 : (day ? .3 : now === 4 ? .42 : .12) + set.tint * .8; tint.f.to = LOD[set.kind]; tint.b.to = set.kind === 'liquid' ? set.bend : set.kind === 'frosted' ? set.bend * .5 : 0; tint.light.to = day ? 1 : 0;
    tint.dark.to = txt ? .88 : 0;
    if (txt) txt.forEach((v, i) => { shade[i].to = v; });
    for (const k in tint) step(tint[k], h, 90, 19);
    shade.forEach(v => step(v, h, 120, 22));
  }
  shapes.forEach(s => s.p.forEach(v => moving = Math.max(moving, Math.abs(v.v))));
  lean[0] += ((pointer.x / W - .5) * 2 - lean[0]) * .05; lean[1] += ((pointer.y / H - .5) * -2 - lean[1]) * .05;
  desk.style.setProperty('--lx', lean[0].toFixed(3)); desk.style.setProperty('--ly', lean[1].toFixed(3));

  // The marks of the claws.
  if (ripping || scars.length || frame.marks) {
    mc.setTransform(1, 0, 0, 1, 0, 0); mc.fillStyle = '#000'; mc.fillRect(0, 0, mask.width, mask.height); mc.fillStyle = '#fff'; mc.scale(.5, .5);
    if (ripping) {
      ripping.t += dt;
      const gap = Math.hypot(W, H * .6) * .3;
      tear(ripping.path, gap * 1.5, gap, ripping.t, 9, true);
      if (ripping.t > .45) ink_(next);
      if (ripping.t > .8) { shown = next; ripping = null; mc.setTransform(1, 0, 0, 1, 0, 0); mc.fillStyle = '#000'; mc.fillRect(0, 0, mask.width, mask.height); if (shown !== ORDER[now][1]) rip(ORDER[now][1]); }
    } else {
      for (let i = scars.length; i--;) { const s = scars[i]; if (!s.held) s.age += dt; if (s.age > 1.7) { scars.splice(i, 1); continue; } tear(s.path, s.wide, s.gap, s.age + .12, 1.82, false); }
    }
    frame.marks = ripping || scars.length;
    gpu.mask(mask);
  }

  box.fill(0);
  shapes.forEach((s, i) => { const p = s.p; box.set([p[0].x, p[1].x, Math.max(0, p[2].x), Math.max(0, p[3].x)], i * 4); radii[i] = Math.max(1, p[4].x); });
  words.forEach((w, i) => { wr.set(w.rect, i * 4); const deep = clamp(w.k * 26, 9, 44); wh.set([w.k, w.melt.x * clamp(w.k * 1.1, .6, 2) * .9, w.melt.x > 68 ? 0 : deep], i * 3); });
  const L = tint.light.x, mix = (a, b) => a + (b - a) * L;
  gpu.draw({
    time, lean, a: shown, b: next, shade: shade.map(v => v.x), dark: clamp(tint.dark.x, 0, 1), under: ripping ? 1 : 0, boxes: box, radii, count: shapes.length, join: 5 + clamp(moving * .05, 0, 58),
    words: { rect: wr, how: wh }, drop: [drop.x.x, drop.y.x, Math.max(0, drop.r.x)],
    lamp: pointer.in ? [drop.x.x, drop.y.x - 60] : [W * (.3 + .25 * Math.sin(time * .4)), -H * .2],
    frost: tint.f.x, tint: clamp(tint.t.x, 0, 1), tone: [mix(.075, 1), mix(.04, .985), mix(.09, .97)], bend: Math.max(0, tint.b.x),
  });
  if (seen && !document.hidden && (awake > 0 || ripping || scars.length)) requestAnimationFrame(frame); else running = false;
}
function wake() {
  if (!gpu) {
    root.style.setProperty('--pane', set.kind === 'plain' ? 1 : .4 + set.tint * .6);
    root.style.setProperty('--haze', set.kind === 'frosted' ? '44px' : '18px');
  }
  if (!gpu || !H) return;
  awake = 14;
  if (!running && seen && !document.hidden) { running = true; last = performance.now(); requestAnimationFrame(frame); }
}

function follow() {
  const r = $('.film').getBoundingClientRect(), one = H * 1.15;
  go(clamp(Math.round(-r.top / one), 0, ORDER.length - 1));
}

async function start() {
  S = Math.min(devicePixelRatio || 1, 1.5) * (innerWidth * innerHeight > 2.6e6 ? .75 : 1);
  await Promise.race([document.fonts.load('900 260px Anybody'), new Promise(r => setTimeout(r, 2500))]);
  H = desk.clientHeight;
  const here = clamp(Math.round(-$('.film').getBoundingClientRect().top / (H * 1.15)), 0, ORDER.length - 1), old = $('.old');
  desk.classList.add('dull');
  go(here);
  const bare = here > 0;
  if (!bare) old.classList.add('up');
  // The old taskbar has a moment, and then it has had it.
  setTimeout(() => {
    rip(ORDER[now][1]);
    setTimeout(() => {
      born = true; desk.classList.remove('dull'); scenes[now].classList.add('on');
      if (now === 2) show();
      if (!bare) shred(old);
    }, 190);
  }, bare ? 0 : 650);
  addEventListener('scroll', follow, { passive: true });
  addEventListener('resize', () => { dirty = true; wake(); follow(); });
  document.addEventListener('visibilitychange', wake);
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; wake(); }).observe(desk);
  addEventListener('pointermove', e => {
    const d = desk.getBoundingClientRect(); pointer.x = e.clientX - d.left; pointer.y = e.clientY - d.top; pointer.in = e.pointerType === 'mouse';
    if (!drop.r.x) { drop.x.x = pointer.x; drop.y.x = pointer.y; }
    wake();
  }, { passive: true });
  root.addEventListener('pointerleave', () => { pointer.in = false; });
  // Scratching.
  let scar = null;
  desk.addEventListener('pointerdown', e => {
    if (e.button || !born || ripping || e.target.closest('a, button, input, label, .pane, .win, .paper, .dock, .bar, .line')) return;
    e.preventDefault(); document.activeElement?.blur?.();
    // What shows through is any world but this one, at its brightest.
    if (!scars.length) { const w = [REEF, COBALT, ORCHID, HONEY].filter(v => v !== shown); next = w[Math.random() * w.length | 0]; }
    scar = { path: [rough(pointer.x = e.clientX, pointer.y = e.clientY - desk.getBoundingClientRect().top)], age: 0, held: true, wide: clamp(W * .03, 18, 44), gap: clamp(W * .036, 24, 54), touch: e.pointerType !== 'mouse' };
  });
  addEventListener('pointermove', e => {
    if (!scar || scar.touch) return;
    const p = scar.path.at(-1), y = e.clientY - desk.getBoundingClientRect().top;
    if (Math.hypot(e.clientX - p[0], y - p[1]) < 13) return;
    scar.path.push(rough(e.clientX, y));
    if (scar.path.length === 2) scars.push(scar);
    if (scar.path.length > 90) scar.path.shift();
    desk.classList.add('scratched'); wake();
  });
  const let_go = e => {
    if (!scar) return;
    if (scar.path.length < 3 && e.type === 'pointerup') {
      // A tap is a short swipe.
      const [x, y] = scar.path[0], l = clamp(W * .16, 90, 210); scar.path = [];
      for (let i = 0; i <= 10; i++) { const f = i / 10 - .5; scar.path.push(rough(x - f * l * .75 + Math.sin(i / 10 * Math.PI) * 10, y + f * l)); }
      if (!scars.includes(scar)) scars.push(scar);
      desk.classList.add('scratched');
    }
    scar.held = false; scar = null; wake();
  };
  addEventListener('pointerup', let_go); addEventListener('pointercancel', let_go);
}
function shred(old) {
  const n = 4, w = old.clientWidth;
  for (let i = 0; i < n; i++) {
    const c = old.cloneNode(true), a = i / n * 100, b = (i + 1) / n * 100;
    c.style.clipPath = `polygon(${a + (i ? 1.4 : 0)}% 0, ${b + (i < n - 1 ? 1.4 : 0)}% 0, ${b - (i < n - 1 ? 1.4 : 0)}% 100%, ${a - (i ? 1.4 : 0)}% 100%)`;
    c.style.transformOrigin = `${(a + b) / 2}% 50%`;
    desk.append(c);
    const up = -rnd(90, 230), side = (i - 1.5) * w * .05, turn = rnd(-50, 50);
    c.animate([{ transform: 'none', easing: 'cubic-bezier(.1,.7,.4,1)' }, { transform: `translate(${side}px,${up}px) rotate(${turn * .6}deg)`, offset: .34, easing: 'cubic-bezier(.6,0,.9,.5)' }, { transform: `translate(${side * 2}px,340px) rotate(${turn * 2}deg)` }], { duration: 1050 + i * 60, fill: 'forwards' }).onfinish = () => c.remove();
  }
  old.remove();
}
if (gpu) start(); else { $$('.ch').forEach(c => c.classList.add('on')); $('.stage').classList.add('out'); }
