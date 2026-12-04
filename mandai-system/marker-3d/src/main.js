// Marker 3D: cảnh, camera, thuyết minh từng bước, đổi ngôn ngữ, chế độ tự chạy.
import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { UI, OVERVIEW, SYSTEMS, REPORT5, LIST3 } from './content.js';
import { skyTex } from './textures.js';
import { env, buildHub, buildLane, box, M, clamp, X0, GAP } from './world.js';
import { buildDiagram } from './diagram2d.js';

// ---------- tham số URL ----------
// ?lang=ja|vi  ?view=3d|2d  ?sys=0..3  ?step=1..  ?auto=0|1  ?dur=<giây mỗi bước>  ?kiosk=1  ?names=1
const qs = new URLSearchParams(location.search);
const store = {
  get(k) { try { return localStorage.getItem(k); } catch { return null; } },
  set(k, v) { try { localStorage.setItem(k, v); } catch { /* không lưu được thì thôi */ } },
};
const LANGS = ['ja', 'vi'];
let lang = LANGS.includes(qs.get('lang'))
  ? qs.get('lang')
  : LANGS.includes(store.get('marker3d.lang'))
    ? store.get('marker3d.lang')
    : (navigator.language || '').toLowerCase().startsWith('vi') ? 'vi' : 'ja';
const VIEWS = ['3d', '2d'];
let view = VIEWS.includes(qs.get('view'))
  ? qs.get('view')
  : VIEWS.includes(store.get('marker3d.view')) ? store.get('marker3d.view') : '3d';
const KIOSK = qs.get('kiosk') === '1';
const STEP_SEC = clamp(parseFloat(qs.get('dur')) || 11, 4, 120);
let autoplay = qs.has('auto') ? qs.get('auto') !== '0' : true;
env.lang = () => lang;
env.showClient = qs.get('names') === '1';
const T = (o) => (o && (o[lang] ?? o.ja)) || '';
const $ = (id) => document.getElementById(id);
if (KIOSK) document.body.classList.add('kiosk');

// ---------- cảnh ----------
const canvas = $('scene');
// Không có WebGL thì vẫn chạy được: chỉ dùng sơ đồ 2D, nút 3D bị khoá.
let renderer = null;
try {
  renderer = new THREE.WebGLRenderer({ canvas, antialias: true, powerPreference: 'high-performance' });
} catch (e) {
  console.warn(UI.nogl.ja, e);
  view = '2d';
}
const SMALL = Math.min(innerWidth, innerHeight) < 600;
if (renderer) {
  renderer.setPixelRatio(Math.min(devicePixelRatio || 1, SMALL ? 1.5 : 2));
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFSoftShadowMap;
}

const scene = new THREE.Scene();
scene.background = skyTex();
scene.fog = new THREE.Fog(0xdfe7f8, 110, 230);
const camera = new THREE.PerspectiveCamera(34, 1, 0.5, 500);

scene.add(new THREE.HemisphereLight(0xffffff, 0xd9deee, 1.35));
const sun = new THREE.DirectionalLight(0xfff4e2, 2.3);
sun.position.set(-22, 44, 30);
sun.target.position.set(2, 0, 0);
sun.castShadow = true;
sun.shadow.mapSize.set(SMALL ? 2048 : 4096, SMALL ? 2048 : 4096);
Object.assign(sun.shadow.camera, { left: -38, right: 38, top: 30, bottom: -30, near: 5, far: 130 });
sun.shadow.bias = -0.0004;
sun.shadow.normalBias = 0.04;
sun.shadow.radius = 5;
scene.add(sun, sun.target);

const ground = new THREE.Mesh(new THREE.CircleGeometry(260, 72), new THREE.MeshStandardMaterial({ color: 0xd6e0f5, roughness: 1 }));
ground.rotation.x = -Math.PI / 2;
ground.position.y = -1;
ground.receiveShadow = true;
scene.add(ground);
const island = box(57, 1, 38, M('#f7f8fd'), 0.5);
island.position.set(2.5, -0.5, 0);
scene.add(island);

const LANE_Z = [-11, 0, 11];
const hub = buildHub(SYSTEMS.map((s) => s.color));
scene.add(hub.group);
const lanes = SYSTEMS.map((s, i) => {
  const L = buildLane(s, i, LANE_Z[i], (c) => hub.flash(c));
  scene.add(L.group);
  return L;
});
const clickables = [...hub.clickables, ...lanes.flatMap((l) => l.clickables)];

const ring = new THREE.Mesh(
  new THREE.RingGeometry(2.55, 2.85, 64),
  new THREE.MeshBasicMaterial({ color: 0xffffff, transparent: true, opacity: 0.8, depthWrite: false, side: THREE.DoubleSide })
);
ring.rotation.x = -Math.PI / 2;
ring.renderOrder = 3;
ring.visible = false;
scene.add(ring);

// ---------- camera ----------
const controls = new OrbitControls(camera, canvas);
controls.enableDamping = true;
controls.dampingFactor = 0.08;
controls.maxPolarAngle = 1.45;
controls.minDistance = 7;
controls.maxDistance = 150;
controls.zoomSpeed = 0.7;
let userCtl = false;
controls.addEventListener('start', () => {
  userCtl = true;
  touched();
});

const V = (x, y, z) => new THREE.Vector3(x, y, z);
function poseFor(sys, step) {
  if (sys < 0) {
    if (step === 0) return { t: V(3.2, 0, 0.6), o: V(6, 41, 52), sway: 0.1 };
    return { t: V(-17.4, 2.5, 0.4), o: V(9, 6.5, 14.5), sway: 0.06 };
  }
  const z = LANE_Z[sys];
  if (step === 0) return { t: V(-11.5, 0.5, z * 0.7 + 0.4), o: V(6, 23, 23), sway: 0.05 };
  // góc nhìn dốc để dây chuyền phía trước không che dây chuyền đang xem
  return { t: V(X0 + GAP * step + 0.2, 2.2, z - 0.4), o: V(3, 13.4, 13.6), sway: 0.05 };
}
let fit = 1;
const want = { t: V(0, 0, 0), o: V(0, 0, 1), sway: 0 };
const tmpA = V(0, 0, 0);
const tmpB = V(0, 0, 0);
const UP = V(0, 1, 0);

function resize() {
  const w = innerWidth;
  const h = innerHeight;
  layout2d();
  if (!renderer) return;
  renderer.setSize(w, h, false);
  camera.aspect = w / h;
  fit = clamp(1.72 / camera.aspect, 1, 4.2);
  // dời cảnh lên trên / sang phải để không bị bảng chữ che
  const wide = w > 900;
  camera.setViewOffset(w, h, wide ? -Math.min(120, w * 0.07) : 0, Math.round(h * (wide ? 0.1 : 0.14)), w, h);
  camera.updateProjectionMatrix();
  // màn hình dọc phải lùi camera xa hơn: nới giới hạn zoom và sương mù theo
  controls.maxDistance = 150 * fit;
  scene.fog.near = 110 * fit;
  scene.fog.far = 230 * fit + 60;
}
addEventListener('resize', resize);

// ---------- thuyết minh ----------
const seq = [];
OVERVIEW.forEach((_, i) => seq.push({ sys: -1, step: i }));
SYSTEMS.forEach((s, si) => s.steps.forEach((_, i) => seq.push({ sys: si, step: i })));
let cur = 0;
let elapsed = 0;
let lastTouch = performance.now();

function stepsOf(sys) {
  return sys < 0 ? OVERVIEW : SYSTEMS[sys].steps;
}
function indexOf(sys, step) {
  return seq.findIndex((s) => s.sys === sys && s.step === step);
}
function touched() {
  lastTouch = performance.now();
  document.body.classList.remove('idle');
  $('hint').classList.add('off');
}

function setPose(snap) {
  const { sys, step } = seq[cur];
  const p = poseFor(sys, step);
  want.t.copy(p.t);
  want.o.copy(p.o);
  want.sway = p.sway;
  userCtl = false;
  if (sys < 0) {
    ring.visible = step === 1;
    ring.position.copy(hub.userPos).setY(0.34);
    ring.scale.setScalar(0.55);
    ring.material.color.set('#ffd84a');
  } else {
    ring.visible = true;
    ring.material.color.set(SYSTEMS[sys].color);
    if (step === 0) {
      ring.position.copy(hub.userPos).setY(0.34);
      ring.scale.setScalar(0.55);
    } else {
      ring.position.set(X0 + GAP * step, 0.44, LANE_Z[sys]);
      ring.scale.setScalar(1);
    }
  }
  if (snap) {
    controls.target.copy(want.t);
    camera.position.copy(want.t).addScaledVector(want.o, fit);
  }
}

function go(i, manual) {
  cur = ((i % seq.length) + seq.length) % seq.length;
  elapsed = 0;
  if (manual) {
    touched();
    setAuto(false);
  }
  renderCaption();
  setPose(false);
  d2.update(seq[cur].sys, seq[cur].step);
}

function fillLegend(lg, s) {
  lg.textContent = '';
  const items = s.legend === 'report5' ? REPORT5 : s.legend === 'list3' ? LIST3 : [];
  items.forEach((it, i) => {
    const el = document.createElement('span');
    const b = document.createElement('b');
    b.style.setProperty('--c', it.c);
    if (s.legend === 'list3') b.className = 'soft';
    b.textContent = s.legend === 'report5' ? String(i + 1) : '';
    el.append(b, document.createTextNode(T(it)));
    lg.append(el);
  });
}

function renderCaption() {
  const { sys, step } = seq[cur];
  const steps = stepsOf(sys);
  const s = steps[step];
  const color = sys < 0 ? '#262a4f' : SYSTEMS[sys].color;
  document.documentElement.style.setProperty('--sys', color);
  document.body.classList.toggle('ov', sys < 0); // tổng quan: giao diện tối của 2D đổi màu nhấn sang vàng Marker
  $('capSys').textContent = sys < 0 ? '' : `${sys + 1}. ${T(SYSTEMS[sys].name)}`;
  const role = $('capRole');
  role.textContent = T(UI.roles[s.role]);
  role.dataset.role = s.role;
  $('capCount').textContent = `${step + 1} / ${steps.length}`;
  $('capTitle').textContent = T(s.title);
  $('capBody').textContent = T(s.body);

  fillLegend($('capLegend'), s);

  const dots = $('capDots');
  dots.textContent = '';
  steps.forEach((st, i) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.setAttribute('aria-label', `${i + 1}. ${T(st.title)}`);
    b.title = T(st.title);
    if (i === step) b.setAttribute('aria-current', 'true');
    b.addEventListener('click', () => go(indexOf(sys, i), true));
    dots.append(b);
  });

  document.querySelectorAll('#nav button').forEach((b) => {
    if (Number(b.dataset.sys) === sys) b.setAttribute('aria-current', 'true');
    else b.removeAttribute('aria-current');
  });
  const cap = $('caption');
  cap.classList.remove('cap-swap');
  void cap.offsetWidth;
  cap.classList.add('cap-swap');
}

function buildNav() {
  const nav = $('nav');
  nav.textContent = '';
  const add = (sys, num, color, name, desc, tag) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.dataset.sys = String(sys);
    b.style.setProperty('--c', color);
    const n = document.createElement('span');
    n.className = 'num';
    n.textContent = num;
    const nm = document.createElement('span');
    nm.className = 'name';
    nm.textContent = name;
    if (tag) {
      const tg = document.createElement('span');
      tg.className = 'tag';
      tg.textContent = tag;
      nm.append(tg);
    }
    const ds = document.createElement('span');
    ds.className = 'desc';
    ds.textContent = desc;
    b.append(n, nm, ds);
    b.addEventListener('click', () => go(indexOf(sys, 0), true));
    nav.append(b);
  };
  add(-1, 'M', '#262a4f', T(UI.overview), T(UI.overviewSub));
  SYSTEMS.forEach((s, i) => add(i, String(i + 1), s.color, T(s.name), T(s.sub), env.showClient ? s.client : ''));
}

function applyLang() {
  const is2d = view === '2d';
  document.documentElement.lang = lang;
  document.title = `Marker — ${T(is2d ? UI.subtitle2d : UI.subtitle)}`;
  $('subtitle').dataset.i18n = is2d ? 'subtitle2d' : 'subtitle';
  $('hint').dataset.i18n = is2d ? 'hint2d' : 'hint';
  document.querySelectorAll('[data-i18n]').forEach((el) => {
    el.textContent = T(UI[el.dataset.i18n]);
  });
  document.querySelectorAll('[data-tip]').forEach((el) => {
    el.title = T(UI[el.dataset.tip]);
    el.setAttribute('aria-label', el.title);
  });
  document.querySelectorAll('.seg button[data-lang]').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.lang === lang)));
  document.querySelectorAll('.seg button[data-view]').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.view === view)));
  if (!renderer) {
    const b3 = document.querySelector('.seg button[data-view="3d"]');
    b3.disabled = true;
    b3.title = T(UI.no3d);
  }
  $('btnFull').setAttribute('aria-label', T(UI.full));
  $('btnFull').title = T(UI.full);
  env.labels.forEach((l) => l.redraw());
  d2.redraw();
  buildNav();
  renderCaption();
  layout2d();
}

// ---------- sơ đồ 2D ----------
const d2 = buildDiagram($('d2'), {
  T,
  onPick: (sys, step) => go(indexOf(sys, step), true),
  onTouch: touched,
  showClient: env.showClient,
});

// Bảng thuyết minh cao thấp theo từng bước: lấy chiều cao lớn nhất để sơ đồ không co giãn khi chuyển bước.
function captionMaxHeight() {
  const c = $('caption').cloneNode(true);
  c.removeAttribute('id');
  c.removeAttribute('aria-live');
  c.setAttribute('aria-hidden', 'true');
  c.classList.remove('cap-swap');
  c.style.visibility = 'hidden';
  c.style.pointerEvents = 'none';
  document.body.append(c);
  let h = 0;
  for (const { sys, step } of seq) {
    const s = stepsOf(sys)[step];
    c.querySelector('#capSys').textContent = sys < 0 ? '' : `${sys + 1}. ${T(SYSTEMS[sys].name)}`;
    c.querySelector('#capTitle').textContent = T(s.title);
    c.querySelector('#capBody').textContent = T(s.body);
    fillLegend(c.querySelector('#capLegend'), s);
    h = Math.max(h, c.offsetHeight);
  }
  c.remove();
  return h;
}
function layout2d() {
  if (view !== '2d') return;
  const wide = innerWidth > 900;
  const nav = $('nav').getBoundingClientRect();
  const head = document.querySelector('.top').getBoundingClientRect();
  const cap = $('caption').getBoundingClientRect();
  d2.setRegion({
    left: wide ? nav.right + 20 : 8,
    top: wide ? head.bottom + 16 : nav.bottom + 6,
    right: innerWidth - (wide ? 18 : 8),
    bottom: cap.bottom - captionMaxHeight() - 12,
  });
}
function setView(v) {
  if (!VIEWS.includes(v) || (v === '3d' && !renderer)) return;
  const changed = v !== view;
  view = v;
  if (changed) store.set('marker3d.view', v);
  document.body.classList.toggle('view-2d', v === '2d');
  document.querySelector('meta[name="theme-color"]').content = v === '2d' ? '#050816' : '#e6ecf8';
  applyLang();
  if (v === '2d') d2.update(seq[cur].sys, seq[cur].step, false);
  else {
    resize();
    setPose(true);
  }
}
function setLang(l) {
  if (!LANGS.includes(l) || l === lang) return;
  lang = l;
  store.set('marker3d.lang', l);
  applyLang();
}
function setAuto(on) {
  autoplay = on;
  $('btnAuto').setAttribute('aria-pressed', String(on));
  if (!on) $('capBar').style.width = '0%';
}

// ---------- thao tác ----------
$('btnAuto').addEventListener('click', () => { touched(); setAuto(!autoplay); elapsed = 0; });
$('btnPrev').addEventListener('click', () => go(cur - 1, true));
$('btnNext').addEventListener('click', () => go(cur + 1, true));
document.querySelectorAll('.seg button[data-lang]').forEach((b) => b.addEventListener('click', () => { touched(); setLang(b.dataset.lang); }));
document.querySelectorAll('.seg button[data-view]').forEach((b) => b.addEventListener('click', () => { touched(); setView(b.dataset.view); }));
$('zoomFit').addEventListener('click', () => { touched(); d2.fit(); });
$('zoomIn').addEventListener('click', () => { touched(); d2.zoomBy(1.3); });
$('zoomOut').addEventListener('click', () => { touched(); d2.zoomBy(1 / 1.3); });
$('d2').addEventListener('pointermove', (e) => { if (KIOSK && e.pointerType === 'mouse') touched(); });
$('btnFull').addEventListener('click', () => {
  touched();
  if (document.fullscreenElement) document.exitFullscreen?.();
  else document.documentElement.requestFullscreen?.().catch(() => {});
});
addEventListener('keydown', (e) => {
  if (e.target instanceof HTMLButtonElement && (e.key === ' ' || e.key === 'Enter')) return;
  if (e.key === 'ArrowRight' || e.key === 'PageDown') go(cur + 1, true);
  else if (e.key === 'ArrowLeft' || e.key === 'PageUp') go(cur - 1, true);
  else if (e.key === ' ') { e.preventDefault(); touched(); setAuto(!autoplay); elapsed = 0; }
  else if (e.key === '0') go(0, true);
  else if (['1', '2', '3'].includes(e.key) && SYSTEMS[Number(e.key) - 1]) go(indexOf(Number(e.key) - 1, 0), true);
  else if (e.key === 'l' || e.key === 'L') setLang(lang === 'ja' ? 'vi' : 'ja');
  else if (e.key === 'v' || e.key === 'V') { touched(); setView(view === '2d' ? '3d' : '2d'); }
  else if (e.key === 'f' || e.key === 'F') $('btnFull').click();
});

const ray = new THREE.Raycaster();
const ptr = new THREE.Vector2();
let down = null;
function pick(ev) {
  const r = canvas.getBoundingClientRect();
  ptr.set(((ev.clientX - r.left) / r.width) * 2 - 1, -((ev.clientY - r.top) / r.height) * 2 + 1);
  ray.setFromCamera(ptr, camera);
  const hits = ray.intersectObjects(clickables, true);
  for (const h of hits) {
    let o = h.object;
    if (!o.visible) continue;
    while (o) {
      if (o.userData.nav) return o.userData.nav;
      o = o.parent;
    }
  }
  return null;
}
canvas.addEventListener('pointerdown', (e) => { down = { x: e.clientX, y: e.clientY }; touched(); });
canvas.addEventListener('pointerup', (e) => {
  if (!down) return;
  const moved = Math.hypot(e.clientX - down.x, e.clientY - down.y);
  down = null;
  if (moved > 6) return;
  const nav = pick(e);
  if (nav) go(indexOf(nav.sys, nav.step), true);
});
let hoverT = 0;
canvas.addEventListener('pointermove', (e) => {
  if (e.pointerType !== 'mouse' || down) return;
  const now = performance.now();
  if (now - hoverT < 80) return;
  hoverT = now;
  canvas.style.cursor = pick(e) ? 'pointer' : 'grab';
  if (KIOSK) touched();
});

// Máy yếu (dưới ~24 khung hình/giây trong 3 giây đầu): giảm độ nét và bóng đổ một lần.
let qT = 0;
let qN = 0;
let qDone = false;
function tuneQuality(raw) {
  if (qDone) return;
  qT += raw;
  qN++;
  if (qT < 3) return;
  qDone = true;
  if (qN / qT < 24) {
    renderer.setPixelRatio(1);
    sun.shadow.mapSize.set(2048, 2048);
    sun.shadow.map?.dispose();
    sun.shadow.map = null;
    resize();
  }
}

// ---------- vòng lặp ----------
const clock = new THREE.Clock();
let time = 0;
function frame() {
  const raw = clock.getDelta();
  const dt = Math.min(raw, 0.05);
  const is3d = view === '3d';
  if (is3d) frame3d(raw, dt);

  if (autoplay && !document.hidden) {
    elapsed += Math.min(raw, 1); // theo giờ thật, máy chậm vẫn chuyển bước đúng nhịp
    $('capBar').style.width = `${Math.min(100, (elapsed / STEP_SEC) * 100)}%`;
    if (elapsed >= STEP_SEC) go(cur + 1, false);
  } else if (KIOSK && performance.now() - lastTouch > 20000) {
    setAuto(true);
    elapsed = 0;
    setPose(false);
    d2.fit();
  }
  if (KIOSK && performance.now() - lastTouch > 4000) document.body.classList.add('idle');

  if (is3d) renderer.render(scene, camera);
  requestAnimationFrame(frame);
}

// Phần chỉ chạy khi đang xem 3D (ở chế độ 2D bỏ qua để nhẹ máy)
function frame3d(raw, dt) {
  tuneQuality(raw);
  time += dt;
  lanes.forEach((l) => l.update(time, dt));
  hub.update(dt);

  if (!userCtl) {
    const k = 1 - Math.exp(-dt * 2.4);
    tmpA.copy(want.o).multiplyScalar(fit).applyAxisAngle(UP, Math.sin(time * 0.22) * want.sway);
    tmpB.copy(want.t).add(tmpA);
    camera.position.lerp(tmpB, k);
    controls.target.lerp(want.t, k);
  }
  controls.update();

  const curSys = seq[cur].sys;
  const curStep = seq[cur].step;
  const near = innerWidth < 900 ? 0 : 1; // màn hình hẹp: chỉ hiện nhãn của trạm đang xem
  lanes.forEach((l) => { l.showArc = curSys < 0 || curSys === l.index; });
  for (const L of env.labels) {
    if (L.group != null) L.sprite.visible = L.group === curSys && (L.station == null ? true : curStep >= 1 && Math.abs(L.station - (curStep - 1)) <= near);
    else if (L.title) L.sprite.visible = curSys < 0 || (curStep === 0 && (L.lane == null || L.lane === curSys));
    if (!L.sprite.visible || L.fixed) continue;
    const s = clamp(camera.position.distanceTo(L.sprite.getWorldPosition(tmpA)) / L.ref, L.min, L.max);
    L.sprite.scale.set(L.w * s, L.h * s, 1);
  }
  if (ring.visible) {
    const base = ring.position.y > 0.4 ? 1 : 0.55;
    ring.scale.setScalar(base * (1 + Math.sin(time * 3.2) * 0.04));
    ring.material.opacity = 0.55 + Math.sin(time * 3.2) * 0.3;
  }
}

// ---------- khởi động ----------
resize();
const s0 = parseInt(qs.get('sys') ?? '', 10);
if (s0 >= 0 && s0 <= SYSTEMS.length) {
  const sys = s0 - 1;
  const st = clamp((parseInt(qs.get('step') ?? '1', 10) || 1) - 1, 0, stepsOf(sys).length - 1);
  cur = Math.max(0, indexOf(sys, st));
}
time = parseFloat(qs.get('t')) || 0; // chỉ dùng khi chụp ảnh kiểm tra
setAuto(autoplay);
setView(view); // gọi applyLang và dựng đúng kiểu hiển thị lúc mở
setPose(true);
d2.update(seq[cur].sys, seq[cur].step, false);
setTimeout(() => $('hint').classList.add('off'), 14000);
requestAnimationFrame(frame);
// ?debug=1: cho kịch bản kiểm thử hỏi "bấm vào điểm này thì tới bước nào"
if (qs.get('debug') === '1') window.__marker = { pick: (x, y) => pick({ clientX: x, clientY: y }), state: () => seq[cur] };
