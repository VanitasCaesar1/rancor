// The page works without any of this; it only makes the desktop feel like one.
const root = document.documentElement, body = document.body, $ = s => document.querySelector(s);
const still = matchMedia('(prefers-reduced-motion: reduce)');

// The clock in the bar.
const clock = $('#clock');
(function tell() {
  const now = new Date();
  const day = now.toLocaleDateString('en-GB', { weekday: 'short', day: 'numeric' });
  clock.textContent = day + '  ' + now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  setTimeout(tell, 60000 - now % 60000 + 50);
})();

// The sun goes down as the page goes on, and comes back.
let asked = false;
function scene() {
  asked = false;
  const v = scrollY / innerHeight, left = (root.scrollHeight - innerHeight - scrollY) / innerHeight;
  // Night in the middle of the page, and the first light at its end.
  root.style.setProperty('--t', Math.min(1, v / 1.6, .62 + left / 2.5).toFixed(3));
  root.style.setProperty('--shift', Math.min(1.6, v).toFixed(3));
}
addEventListener('scroll', () => { if (!asked) { asked = true; requestAnimationFrame(scene); } }, { passive: true });
scene();

// The dock grows under the pointer.
const dock = $('.dock'), icons = [...dock.querySelectorAll('a')], REACH = 130, MOST = 0.5;
let grow = 0, goal = 0, at = 0, running = false;
function lens() {
  grow += (goal - grow) * .24;
  if (Math.abs(goal - grow) < .004) grow = goal;
  // Measured from where the icons are at rest, so that growing does not move the goal.
  const size = parseFloat(getComputedStyle(dock).height) - 18, step = size + 6, mid = dock.getBoundingClientRect(), middle = mid.left + mid.width / 2;
  icons.forEach((a, i) => {
    const x = middle + (i - (icons.length - 1) / 2) * step, d = Math.min(1, Math.abs(at - x) / REACH);
    a.style.setProperty('--m', (1 + MOST * grow * (Math.cos(d * Math.PI) + 1) / 2).toFixed(3));
  });
  if (goal || grow) requestAnimationFrame(lens); else running = false;
}
function point(on, x) {
  goal = on && body.dataset.bar === 'mac' && !still.matches ? 1 : 0;
  at = x;
  if (!running) { running = true; requestAnimationFrame(lens); }
}
dock.addEventListener('pointermove', e => { if (e.pointerType === 'mouse') point(true, e.clientX); });
dock.addEventListener('pointerleave', e => point(false, e.clientX));

// A dot under the section that is on the screen.
const seen = new IntersectionObserver(list => list.forEach(e => {
  if (!e.isIntersecting) return;
  icons.forEach(a => a.hash === '#' + e.target.id ? a.setAttribute('aria-current', 'true') : a.removeAttribute('aria-current'));
}), { rootMargin: '-45% 0px -45% 0px' });
document.querySelectorAll('section').forEach(s => seen.observe(s));

// The glass and the bar.
const tint = $('#tint');
function glaze() {
  root.style.setProperty('--tint', (44 + tint.value * .5).toFixed(0) + '%');
  tint.style.setProperty('--at', tint.value + '%');
}
tint.addEventListener('input', glaze);
document.querySelectorAll('[name=kind], [name=bar]').forEach(r => r.addEventListener('change', () => {
  body.dataset[r.name] = r.value;
  point(false, 0);
}));
document.querySelector('.sheet').reset?.();
glaze();

// All windows at once: they part by themselves the first time they are seen.
const stage = $('.stage'), spread = $('#spread');
function part(on) {
  stage.classList.toggle('out', on);
  spread.setAttribute('aria-pressed', on);
  spread.textContent = on ? 'Put them back' : 'Lay them out';
}
spread.addEventListener('click', () => { once.disconnect(); part(!stage.classList.contains('out')); });
const once = new IntersectionObserver(([e]) => { if (e.isIntersecting) { once.disconnect(); setTimeout(part, 500, true); } }, { threshold: .55 });
once.observe(stage);
