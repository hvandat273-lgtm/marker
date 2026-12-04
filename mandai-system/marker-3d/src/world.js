// Các khối dựng cảnh: trạm trung tâm Marker, dây chuyền, trạm xử lý, nhãn chữ.
import * as THREE from 'three';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import { tex, rr, FONT, EDITION_COLORS, hubScreenTex, beltTex } from './textures.js';
import { REPORT5, UI } from './content.js';

export const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
export const smooth = (a, b, x) => {
  const t = clamp((x - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
};
export const ease = (t) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2);
export const lerp = (a, b, t) => a + (b - a) * t;

export const X0 = -8; // điểm đầu băng chuyền
export const GAP = 6; // khoảng cách giữa hai trạm
export const CYCLE = 5.6; // giây cho một nhịp (di chuyển + xử lý)
export const MOVE = 0.3; // phần đầu của nhịp dùng để di chuyển
export const HUB_TOP = new THREE.Vector3(-19.0, 5.7, -2.3);
export const HUB_OUT = new THREE.Vector3(-14.8, 0.3, 2.1); // đầu bút: nơi 3 nét bút xuất phát

export const env = { lang: () => 'ja', labels: [], showClient: false };
const T = (o) => (o && (o[env.lang()] ?? o.ja)) || '';

const V = (x, y, z) => new THREE.Vector3(x, y, z);
const NAVY = '#262a4f';

const mats = new Map();
export function M(color, o) {
  if (o) return new THREE.MeshStandardMaterial({ color, roughness: 0.78, ...o });
  if (!mats.has(color)) mats.set(color, new THREE.MeshStandardMaterial({ color, roughness: 0.78 }));
  return mats.get(color);
}
export function tint(hex, a) {
  return '#' + new THREE.Color(hex).lerp(new THREE.Color('#ffffff'), a).getHexString();
}
function shade(hex, a) {
  return '#' + new THREE.Color(hex).lerp(new THREE.Color('#10132b'), a).getHexString();
}
function shadow(m, cast = true, receive = true) {
  m.castShadow = cast;
  m.receiveShadow = receive;
  return m;
}
export function box(w, h, d, mat, r = 0.07) {
  const rad = Math.max(0.004, Math.min(r, w / 2 - 0.002, h / 2 - 0.002, d / 2 - 0.002));
  return shadow(new THREE.Mesh(new RoundedBoxGeometry(w, h, d, 2, rad), mat));
}
function cyl(rt, rb, h, mat, seg = 28) {
  return shadow(new THREE.Mesh(new THREE.CylinderGeometry(rt, rb, h, seg), mat));
}
function at(m, x, y, z) {
  m.position.set(x, y, z);
  return m;
}
function glow(color, intensity = 0.8) {
  return new THREE.MeshStandardMaterial({ color, emissive: color, emissiveIntensity: intensity, roughness: 0.5 });
}
function basic(color, opacity = 1) {
  return new THREE.MeshBasicMaterial({
    color,
    transparent: opacity < 1,
    opacity,
    depthWrite: opacity >= 1,
    side: THREE.DoubleSide,
  });
}

// ---------- nhãn chữ (sprite) ----------
export function makeLabel(getText, o = {}) {
  const { h = 0.62, badge = null, accent = NAVY, solid = false, plain = false, color = null, group = null } = o;
  const canvas = document.createElement('canvas');
  const ctx = canvas.getContext('2d');
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  const sprite = new THREE.Sprite(
    new THREE.SpriteMaterial({ map: texture, depthTest: false, depthWrite: false, transparent: true })
  );
  sprite.renderOrder = 20;
  const L = {
    sprite,
    h,
    w: h,
    group,
    station: o.station ?? null,
    lane: o.lane ?? null,
    title: !!o.title,
    fixed: !!o.fixed,
    ref: o.ref ?? 22,
    min: o.min ?? 0.5,
    max: o.max ?? 2.2,
    redraw() {
      const text = getText();
      const Hpx = 96;
      const font = `800 50px ${FONT}`;
      ctx.font = font;
      const tw = Math.ceil(ctx.measureText(text).width);
      const bw = badge != null ? 72 : 0;
      const pad = plain ? 8 : 30;
      const Wpx = tw + pad * 2 + bw;
      canvas.width = Wpx;
      canvas.height = Hpx;
      ctx.clearRect(0, 0, Wpx, Hpx);
      if (!plain) {
        ctx.fillStyle = solid ? accent : 'rgba(255,255,255,0.97)';
        rr(ctx, 3, 3, Wpx - 6, Hpx - 6, 45);
        ctx.fill();
        if (!solid) {
          ctx.strokeStyle = accent;
          ctx.lineWidth = 5;
          ctx.stroke();
        }
      }
      ctx.textBaseline = 'middle';
      if (badge != null) {
        ctx.fillStyle = solid ? '#ffffff' : accent;
        ctx.beginPath();
        ctx.arc(48, Hpx / 2, 32, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = solid ? accent : '#ffffff';
        ctx.font = `900 42px ${FONT}`;
        ctx.textAlign = 'center';
        ctx.fillText(badge, 48, Hpx / 2 + 2);
      }
      ctx.font = font;
      ctx.textAlign = 'left';
      ctx.fillStyle = color || (solid ? '#ffffff' : '#1d2242');
      ctx.fillText(text, pad + bw + (badge != null ? 4 : 0) - (badge != null ? 12 : 0), Hpx / 2 + 2);
      texture.dispose(); // kích thước canvas đổi theo ngôn ngữ
      texture.needsUpdate = true;
      L.w = (h * Wpx) / Hpx;
      sprite.scale.set(L.w, h, 1);
    },
  };
  env.labels.push(L);
  L.redraw();
  return L;
}

// ---------- màn hình vẽ động ----------
function makeScreen(w, h, pxW, pxH, draw) {
  const c = document.createElement('canvas');
  c.width = pxW;
  c.height = pxH;
  const cx = c.getContext('2d');
  const t = new THREE.CanvasTexture(c);
  t.colorSpace = THREE.SRGBColorSpace;
  t.anisotropy = 8;
  const group = new THREE.Group();
  group.add(box(w + 0.3, h + 0.3, 0.2, M('#1b1e3d'), 0.1));
  const face = new THREE.Mesh(new THREE.PlaneGeometry(w, h), new THREE.MeshBasicMaterial({ map: t, toneMapped: false }));
  face.position.z = 0.105;
  group.add(face);
  let last = -1;
  let lastLang = '';
  const S = {
    group,
    set(p) {
      const lg = env.lang();
      if (Math.abs(p - last) < 0.012 && lg === lastLang) return;
      last = p;
      lastLang = lg;
      draw(cx, pxW, pxH, p, lg);
      t.needsUpdate = true;
    },
  };
  S.set(0);
  return S;
}

function drawReport(cx, w, h, p, lg) {
  cx.fillStyle = '#ffffff';
  cx.fillRect(0, 0, w, h);
  cx.fillStyle = NAVY;
  cx.fillRect(0, 0, w, 72);
  cx.fillStyle = '#ffd84a';
  rr(cx, 22, 20, 10, 32, 5);
  cx.fill();
  cx.fillStyle = '#fff';
  cx.font = `800 34px ${FONT}`;
  cx.textBaseline = 'middle';
  cx.textAlign = 'left';
  cx.fillText(UI.reportTitle[lg], 46, 38);
  const counts = [3, 5, 1, 2, 48];
  REPORT5.forEach((r, i) => {
    const y = 90 + i * 64;
    const pi = clamp(p * 1.5 - i * 0.1, 0, 1);
    cx.fillStyle = r.c;
    cx.beginPath();
    cx.arc(48, y + 26, 23, 0, Math.PI * 2);
    cx.fill();
    cx.fillStyle = '#fff';
    cx.font = `900 28px ${FONT}`;
    cx.textAlign = 'center';
    cx.fillText(String(i + 1), 48, y + 28);
    cx.textAlign = 'left';
    cx.fillStyle = '#1d2242';
    cx.font = `700 25px ${FONT}`;
    cx.fillText(r[lg], 86, y + 14);
    const tw = w - 86 - 92;
    cx.fillStyle = '#eceff6';
    rr(cx, 86, y + 32, tw, 16, 8);
    cx.fill();
    if (pi > 0.01) {
      cx.fillStyle = r.c;
      rr(cx, 86, y + 32, Math.max(16, tw * r.v * pi), 16, 8);
      cx.fill();
    }
    cx.fillStyle = '#1d2242';
    cx.font = `800 30px ${FONT}`;
    cx.textAlign = 'right';
    cx.fillText(String(Math.round(counts[i] * pi)), w - 24, y + 30);
    cx.textAlign = 'left';
  });
}

const DAY_ROWS = [
  ['s', '■ 1日目'], ['a'], ['c'], ['a'],
  ['s', '■ 2日目'], ['a'], ['c'],
  ['s', '■ 通し'], ['a'],
  ['s', '■ 削除'], ['d'],
];
const ROW_STYLE = {
  a: { bg: '#e2efda', tag: '追加', fg: '#2c7a3f' },
  c: { bg: '#fff2cc', tag: '変更', fg: '#9a6b00' },
  d: { bg: '#f2f2f2', tag: '削除', fg: '#6b7285' },
};
function drawDays(cx, w, h, p) {
  cx.fillStyle = '#ffffff';
  cx.fillRect(0, 0, w, h);
  const rh = (h - 12) / DAY_ROWS.length;
  const n = Math.floor(p * DAY_ROWS.length + 0.001);
  cx.textBaseline = 'middle';
  DAY_ROWS.forEach((r, i) => {
    const y = 6 + i * rh;
    if (i >= n) {
      cx.fillStyle = '#f1f3f9';
      cx.fillRect(8, y + 3, w - 16, rh - 6);
      return;
    }
    if (r[0] === 's') {
      cx.fillStyle = '#12a073';
      cx.fillRect(8, y + 3, w - 16, rh - 6);
      cx.fillStyle = '#fff';
      cx.font = `800 23px ${FONT}`;
      cx.fillText(r[1], 20, y + rh / 2 + 1);
      return;
    }
    const st = ROW_STYLE[r[0]];
    cx.fillStyle = st.bg;
    cx.fillRect(8, y + 2, w - 16, rh - 4);
    cx.fillStyle = st.fg;
    cx.font = `800 20px ${FONT}`;
    cx.fillText(st.tag, 20, y + rh / 2 + 1);
    cx.fillStyle = 'rgba(30,40,80,0.32)';
    rr(cx, 86, y + rh / 2 - 6, 150 + ((i * 37) % 60), 12, 6);
    cx.fill();
    if (r[0] === 'c') {
      rr(cx, 330, y + rh / 2 - 6, 70, 12, 6);
      cx.fill();
      cx.fillStyle = st.fg;
      cx.font = `900 22px ${FONT}`;
      cx.fillText('→', 410, y + rh / 2 + 1);
      rr(cx, 444, y + rh / 2 - 6, 84, 12, 6);
      cx.fill();
    }
  });
}

const EDITION_NAMES = ['日常版', '郊外小型版', '毎日来店型版'];
function drawExcel(cx, w, h, p) {
  cx.fillStyle = '#ffffff';
  cx.fillRect(0, 0, w, h);
  cx.fillStyle = '#eef1f8';
  cx.fillRect(0, 0, w, 62);
  cx.textBaseline = 'middle';
  let x = 14;
  EDITION_NAMES.forEach((nm, i) => {
    cx.font = `800 22px ${FONT}`;
    const tw = cx.measureText(nm).width + 34;
    cx.fillStyle = i === 0 ? EDITION_COLORS[0] : '#ffffff';
    rr(cx, x, 12, tw, 40, 12);
    cx.fill();
    cx.fillStyle = i === 0 ? '#ffffff' : EDITION_COLORS[i];
    cx.fillText(nm, x + 17, 33);
    x += tw + 10;
  });
  const kinds = ['a', 'c', 'a', 'a', 'c', 'd', 'a'];
  const rh = 42;
  const n = Math.floor(p * 1.25 * kinds.length + 0.001);
  kinds.forEach((k, i) => {
    const y = 74 + i * rh;
    if (i >= n) {
      cx.fillStyle = '#f1f3f9';
      cx.fillRect(14, y, w - 28, rh - 5);
      return;
    }
    const st = ROW_STYLE[k];
    cx.fillStyle = st.bg;
    cx.fillRect(14, y, w - 28, rh - 5);
    cx.fillStyle = st.fg;
    cx.font = `800 20px ${FONT}`;
    cx.fillText(st.tag, 26, y + rh / 2 - 2);
    cx.fillStyle = 'rgba(30,40,80,0.3)';
    rr(cx, 96, y + rh / 2 - 9, 170 + ((i * 41) % 70), 12, 6);
    cx.fill();
    rr(cx, 380, y + rh / 2 - 9, 60, 12, 6);
    cx.fill();
  });
  if (p > 0.72) {
    cx.fillStyle = '#1d9d5c';
    rr(cx, w - 196, h - 62, 180, 48, 24);
    cx.fill();
    cx.fillStyle = '#fff';
    cx.font = `800 24px ${FONT}`;
    cx.textAlign = 'center';
    cx.fillText('Excel  ↓', w - 106, h - 37);
    cx.textAlign = 'left';
  }
}

// ---------- giấy tờ trên khay ----------
const paperMat = M('#ffffff');
export function makeSheet(key, w = 0.95, h = 1.3) {
  const front = new THREE.MeshStandardMaterial({ map: tex(key), roughness: 0.9 });
  const m = new THREE.Mesh(new THREE.BoxGeometry(w, h, 0.035), [paperMat, paperMat, paperMat, paperMat, front, paperMat]);
  m.castShadow = true;
  return m;
}
function makePayload(keys) {
  const g = new THREE.Group();
  const n = keys.length;
  keys.forEach((k, i) => {
    const off = i - (n - 1) / 2;
    const s = makeSheet(k);
    s.position.set(off * 0.9, 0.8, -off * 0.1);
    s.rotation.x = -0.36;
    s.rotation.y = -off * 0.07;
    g.add(s);
  });
  return g;
}

function tokenMesh(color, w = 0.34, h = 0.44) {
  const m = new THREE.Mesh(new THREE.BoxGeometry(w, h, 0.05), M(color));
  m.castShadow = true;
  return m;
}
function makeTokens(parent, defs) {
  defs.forEach((t) => {
    parent.add(t.mesh);
    t.mesh.visible = false;
  });
  return (d) => {
    for (const t of defs) {
      if (d <= t.a || d >= t.b + 0.1) {
        t.mesh.visible = false;
        continue;
      }
      const u = clamp((d - t.a) / (t.b - t.a), 0, 1);
      const e = ease(u);
      t.mesh.visible = true;
      t.mesh.position.lerpVectors(t.from, t.to, e);
      t.mesh.position.y += Math.sin(Math.PI * e) * (t.arc ?? 0.9);
      const s = u < 1 ? Math.min(1, u * 6) : 1 - smooth(t.b, t.b + 0.1, d);
      t.mesh.scale.setScalar(Math.max(s, 0.001));
      t.mesh.rotation.z = (1 - e) * 0.6;
    }
  };
}

function pad(g, sys) {
  g.add(at(box(4.3, 0.1, 5.4, M(tint(sys.color, 0.7)), 0.05), 0, 0.05, 0));
}

// ---------- các trạm ----------
function stScanner(sys, { screen, db }) {
  const g = new THREE.Group();
  pad(g, sys);
  const white = M('#ffffff');
  for (const z of [-1.3, 1.3]) {
    g.add(at(box(0.4, 3.1, 0.4, white), 0, 1.55, z));
    g.add(at(box(0.72, 0.2, 0.72, M(sys.color)), 0, 0.2, z));
  }
  g.add(at(box(0.56, 0.42, 3.1, white), 0, 3.2, 0));
  const lampMat = glow(sys.color, 0.4);
  g.add(at(box(0.62, 0.1, 2.2, lampMat, 0.04), 0, 2.96, 0));
  const mon = at(box(1.5, 1.98, 0.16, M('#1b1e3d'), 0.08), 0, 4.42, 0);
  mon.rotation.x = -0.16;
  const face = new THREE.Mesh(new THREE.PlaneGeometry(1.32, 1.8), new THREE.MeshBasicMaterial({ map: tex(screen) }));
  face.position.z = 0.085;
  mon.add(face);
  g.add(mon);
  const light = new THREE.Mesh(new THREE.PlaneGeometry(2.3, 2.75), basic(sys.color, 0.26));
  light.rotation.y = Math.PI / 2;
  light.position.y = 1.55;
  g.add(light);
  const edge = at(new THREE.Mesh(new THREE.BoxGeometry(0.06, 0.06, 2.3), basic('#ffffff', 0.9)), 0, 0.26, 0);
  g.add(edge);
  if (db) {
    for (let i = 0; i < 3; i++) {
      g.add(at(cyl(0.6, 0.6, 0.34, M(i % 2 ? '#ffffff' : sys.color)), 1.35, 0.27 + i * 0.4, -1.95));
    }
  }
  return {
    group: g,
    labelY: 6.1,
    labelZ: -0.2,
    update({ d }) {
      const on = d > 0.04 && d < 0.6;
      light.visible = edge.visible = on;
      if (on) {
        const u = (d - 0.04) / 0.56;
        const x = lerp(-1.3, 1.3, 1 - Math.abs(1 - 2 * u));
        light.position.x = edge.position.x = x;
      }
      lampMat.emissiveIntensity = on ? 1.3 : 0.35;
    },
  };
}

function stWarehouse(sys) {
  const g = new THREE.Group();
  pad(g, sys);
  const white = M('#ffffff');
  g.add(at(box(3.7, 3.5, 0.14, M(tint(sys.color, 0.55))), 0, 1.85, -2.35));
  for (const x of [-1.85, 1.85]) g.add(at(box(0.16, 3.6, 0.9, white), x, 1.8, -1.95));
  [0.5, 1.6, 2.7].forEach((y, r) => {
    g.add(at(box(3.6, 0.12, 0.9, white), 0, y, -1.95));
    for (let i = 0; i < 7; i++) {
      if ((i + r * 2) % 5 === 4) continue;
      const col = [sys.color, tint(sys.color, 0.4), '#ffd84a', shade(sys.color, 0.35)][(i + r) % 4];
      g.add(at(box(0.36, 0.82, 0.62, M(col), 0.04), -1.5 + i * 0.5, y + 0.47, -1.95));
    }
  });
  g.add(at(box(3.9, 0.36, 1.0, M(sys.color)), 0, 3.72, -1.95));
  const chips = ['chipO', 'chipT', 'chipX'].map((k, i) => {
    const s = makeSheet(k, 0.62, 0.85);
    s.rotation.x = -0.3;
    s.userData.x = (i - 1) * 0.85;
    g.add(s);
    return s;
  });
  return {
    group: g,
    labelY: 5.4,
    update({ d, mv, time }) {
      chips.forEach((s, i) => {
        const a = 0.06 + i * 0.17;
        const b = a + 0.17;
        const u = smooth(a, b, d);
        let sc = d >= b ? 0 : 1 - 0.55 * u;
        if (d === 0) sc = smooth(0.3, 0.95, mv);
        s.visible = sc > 0.01;
        s.scale.setScalar(Math.max(sc, 0.001));
        s.position.set(s.userData.x * (1 - 0.6 * u), lerp(3.15, 1.35, u) + (u === 0 ? Math.sin(time * 2.2 + i) * 0.07 : 0), 0.25);
      });
    },
  };
}

function stScope(sys, laneIndex) {
  const g = new THREE.Group();
  pad(g, sys);
  const white = M('#ffffff');
  for (const x of [-1.85, 1.85]) g.add(at(box(0.22, 2.4, 0.22, white), x, 1.2, -1.95));
  g.add(at(box(4.1, 1.6, 0.18, white), 0, 3.05, -1.95));
  const backCol = '#3a3f73';
  g.add(at(box(1.9, 1.36, 0.08, M(sys.color), 0.05), -0.99, 3.05, -1.83));
  g.add(at(box(1.9, 1.36, 0.08, M(backCol), 0.05), 0.99, 3.05, -1.83));
  const lf = makeLabel(() => T(UI.front), { h: 0.5, plain: true, color: '#ffffff', fixed: true, group: laneIndex });
  lf.sprite.position.set(-0.99, 3.05, -1.7);
  const lb = makeLabel(() => T(UI.back), { h: 0.5, plain: true, color: '#ffffff', fixed: true, group: laneIndex });
  lb.sprite.position.set(0.99, 3.05, -1.7);
  g.add(lf.sprite, lb.sprite);
  g.add(at(box(1.4, 0.6, 1.0, M('#aab1c8')), 1.3, 0.4, 2.0));
  g.add(at(box(1.14, 0.06, 0.76, M('#6d7590'), 0.02), 1.3, 0.71, 2.0));
  const ln = makeLabel(() => '× ' + T(UI.notPosted), { h: 0.36, fixed: true, accent: '#6d7590', group: laneIndex });
  ln.sprite.position.set(1.3, 1.35, 2.0);
  g.add(ln.sprite);
  const from = V(0, 1.3, 0.1);
  const defs = [
    { mesh: tokenMesh(tint(sys.color, 0.25)), to: V(-1.3, 3.0, -1.72) },
    { mesh: tokenMesh('#8a90c8'), to: V(0.7, 3.0, -1.72) },
    { mesh: tokenMesh('#aab1c8'), to: V(1.2, 0.85, 2.0), arc: 1.3 },
    { mesh: tokenMesh(tint(sys.color, 0.25)), to: V(-0.7, 3.0, -1.72) },
    { mesh: tokenMesh('#8a90c8'), to: V(1.3, 3.0, -1.72) },
    { mesh: tokenMesh('#aab1c8'), to: V(1.45, 0.85, 2.0), arc: 1.3 },
  ].map((t, i) => ({ ...t, from, a: 0.05 + i * 0.085, b: 0.05 + i * 0.085 + 0.15 }));
  const tok = makeTokens(g, defs);
  return { group: g, labelY: 4.9, update: ({ d }) => tok(d) };
}

function stMatch(sys, { double }) {
  const g = new THREE.Group();
  pad(g, sys);
  const frame = M('#ffffff');
  const mk = (key, x, z = -1.9) => {
    const f = at(box(1.72, 2.3, 0.12, frame, 0.06), x, 2.55, z);
    const s = makeSheet(key, 1.5, 2.06);
    s.position.z = 0.08;
    f.add(s);
    f.rotation.x = -0.12;
    g.add(f);
    g.add(at(box(0.22, 1.5, 0.22, frame), x, 0.75, z - 0.05));
    return f;
  };
  mk('need', -1.55);
  if (double) {
    const b = mk('flyerB', 1.85, -2.1);
    b.position.y = 2.75;
  }
  mk('cells', 1.55);
  const colors = ['#2eaa6a', '#2eaa6a', '#e5484d', '#2eaa6a'];
  const links = colors.map((c, i) => {
    const y = 3.2 - i * 0.42;
    const bar = at(new THREE.Mesh(new THREE.BoxGeometry(1.36, 0.07, 0.07), basic(c)), 0, y, -1.82 + (3.2 - y) * 0.12);
    const dot = new THREE.Mesh(new THREE.SphereGeometry(0.13, 16, 12), basic(c));
    bar.add(dot);
    g.add(bar);
    return { bar, dot };
  });
  return {
    group: g,
    labelY: 4.9,
    update({ d, time }) {
      links.forEach((l, i) => {
        l.bar.visible = d > 0.06 + i * 0.12;
        const dir = i % 2 ? -1 : 1;
        l.dot.position.x = dir * (((time * 0.9 + i * 0.3) % 1) * 1.36 - 0.68);
      });
    },
  };
}

function stAI(sys) {
  const g = new THREE.Group();
  pad(g, sys);
  const violet = '#7a5cff';
  g.add(at(cyl(1.0, 1.15, 0.3, M('#ffffff'), 36), 0, 0.25, -1.6));
  const ringMat = glow(violet, 1.0);
  const baseRing = at(new THREE.Mesh(new THREE.TorusGeometry(0.72, 0.06, 10, 48), ringMat), 0, 0.42, -1.6);
  baseRing.rotation.x = Math.PI / 2;
  g.add(baseRing);
  const beam = at(new THREE.Mesh(new THREE.CylinderGeometry(0.45, 0.72, 2.0, 28, 1, true), basic(violet, 0.13)), 0, 1.45, -1.6);
  g.add(beam);
  const orb = new THREE.Group();
  const ball = shadow(
    new THREE.Mesh(
      new THREE.SphereGeometry(0.74, 36, 24),
      new THREE.MeshStandardMaterial({ color: violet, emissive: '#4b34d6', emissiveIntensity: 0.55, roughness: 0.32 })
    )
  );
  orb.add(ball);
  const eyes = [-0.25, 0.25].map((x) => {
    const e = new THREE.Mesh(new THREE.CapsuleGeometry(0.075, 0.16, 4, 10), basic('#ffffff'));
    e.position.set(x, 0.1, 0.69);
    orb.add(e);
    return e;
  });
  const halo = new THREE.Mesh(new THREE.TorusGeometry(1.08, 0.045, 10, 64), glow('#ffd84a', 0.6));
  orb.add(halo);
  g.add(orb);
  const mag = new THREE.Group();
  mag.add(new THREE.Mesh(new THREE.TorusGeometry(0.44, 0.07, 10, 40), M(NAVY)));
  mag.add(new THREE.Mesh(new THREE.CircleGeometry(0.42, 32), basic('#bfe6ff', 0.4)));
  const handle = cyl(0.07, 0.07, 0.62, M(NAVY), 12);
  handle.position.set(0.52, -0.52, 0);
  handle.rotation.z = Math.PI / 4;
  handle.castShadow = false;
  mag.add(handle);
  mag.position.set(1.2, 2.9, -0.9);
  g.add(mag);
  const burstMat = basic(violet, 0.8);
  const burst = at(new THREE.Mesh(new THREE.TorusGeometry(0.9, 0.045, 8, 48), burstMat), 0, 0.95, 0);
  burst.rotation.x = Math.PI / 2;
  g.add(burst);
  const want = V(0, 0, 0);
  return {
    group: g,
    labelY: 5.2,
    labelZ: -1.5,
    update({ d, time, dt }) {
      const busy = d > 0.05 && d < 0.6;
      orb.position.set(busy ? Math.sin(time * 1.3) * 0.25 : 0, 3.25 + Math.sin(time * 1.7) * 0.12, -1.5);
      orb.rotation.x = busy ? 0.28 : 0.05;
      halo.rotation.set(1.25 + Math.sin(time * 0.7) * 0.2, time * 0.9, 0);
      const blink = (time % 3.4) < 0.14 ? 0.15 : 1;
      eyes.forEach((e) => e.scale.set(1, blink, 1));
      if (busy) want.set(Math.sin(d * 15) * 0.75, 1.72 + Math.cos(d * 22) * 0.18, 0.72);
      else want.set(1.2, 2.9, -0.9);
      mag.position.lerp(want, 1 - Math.exp(-dt * 7));
      ringMat.emissiveIntensity = busy ? 1.6 + Math.sin(time * 9) * 0.5 : 0.8;
      beam.material.opacity = busy ? 0.22 : 0.1;
      const u = clamp((d - 0.6) / 0.16, 0, 1);
      burst.visible = u > 0 && u < 1;
      burst.scale.setScalar(1 + u * 1.8);
      burstMat.opacity = 0.8 * (1 - u);
    },
  };
}

function screenProgress(f, a, b) {
  return f.d === 0 ? 1 - smooth(0.45, 0.9, f.mv) : smooth(a, b, f.d);
}

function stReport(sys, { crops }) {
  const g = new THREE.Group();
  pad(g, sys);
  g.add(at(box(2.0, 0.16, 1.0, M('#ffffff')), 0.2, 0.18, -1.95));
  g.add(at(box(0.36, 1.5, 0.26, M('#ffffff')), 0.2, 0.9, -1.98));
  const scr = makeScreen(4.2, 2.76, 640, 420, drawReport);
  scr.group.position.set(0.2, 2.98, -1.8);
  scr.group.rotation.x = -0.1;
  g.add(scr.group);
  const pics = [];
  if (crops) {
    for (let i = 0; i < 3; i++) {
      const s = makeSheet('crop', 0.88, 1.2);
      s.position.set(3.02 + (i % 2) * 0.12, 3.85 - i * 1.3, -1.45);
      s.rotation.set(-0.1, -0.18, (i - 1) * 0.07);
      g.add(s);
      pics.push(s);
    }
  }
  return {
    group: g,
    labelY: 5.5,
    sink: V(0.2, 2.9, -1.7),
    update(f) {
      const p = screenProgress(f, 0.28, 0.72);
      scr.set(p);
      pics.forEach((s, i) => {
        const k = smooth(0.35 + i * 0.18, 0.5 + i * 0.18, p);
        s.visible = k > 0.01;
        s.scale.setScalar(Math.max(k, 0.001));
      });
    },
  };
}

function stEditions(sys, laneIndex) {
  const g = new THREE.Group();
  pad(g, sys);
  g.add(at(box(4.2, 0.9, 1.3, M('#ffffff')), 0, 0.5, -1.95));
  const xs = [-1.35, 0, 1.35];
  xs.forEach((x, i) => {
    g.add(at(box(1.14, 0.8, 1.0, M(EDITION_COLORS[i])), x, 1.33, -1.95));
    g.add(at(box(0.9, 0.06, 0.76, M(shade(EDITION_COLORS[i], 0.45)), 0.02), x, 1.74, -1.95));
    const lb = makeLabel(() => EDITION_NAMES[i], { h: 0.4, fixed: true, accent: EDITION_COLORS[i], group: laneIndex });
    lb.sprite.position.set(x, i === 1 ? 3.25 : 2.65, -1.95);
    g.add(lb.sprite);
  });
  const from = V(0, 1.3, 0.1);
  const defs = [0, 1, 2, 0, 2, 1].map((b, i) => ({
    mesh: tokenMesh(EDITION_COLORS[b]),
    from,
    to: V(xs[b], 1.95, -1.95),
    a: 0.05 + i * 0.085,
    b: 0.05 + i * 0.085 + 0.15,
    arc: 1.1,
  }));
  const tok = makeTokens(g, defs);
  return { group: g, labelY: 4.5, update: ({ d }) => tok(d) };
}

function stDays(sys) {
  const g = new THREE.Group();
  pad(g, sys);
  g.add(at(box(1.8, 0.16, 1.0, M('#ffffff')), 0, 0.18, -1.95));
  g.add(at(box(0.36, 1.5, 0.26, M('#ffffff')), 0, 0.9, -1.98));
  const scr = makeScreen(3.6, 2.7, 560, 420, drawDays);
  scr.group.position.set(0, 2.95, -1.8);
  scr.group.rotation.x = -0.1;
  g.add(scr.group);
  return { group: g, labelY: 5.5, update: (f) => scr.set(screenProgress(f, 0.08, 0.6)) };
}

function stExcel(sys) {
  const g = new THREE.Group();
  pad(g, sys);
  g.add(at(box(2.0, 0.16, 1.0, M('#ffffff')), 0.2, 0.18, -1.95));
  g.add(at(box(0.36, 1.5, 0.26, M('#ffffff')), 0.2, 0.9, -1.98));
  const scr = makeScreen(4.2, 2.8, 640, 426, drawExcel);
  scr.group.position.set(0.2, 2.98, -1.8);
  scr.group.rotation.x = -0.1;
  g.add(scr.group);
  const file = makeSheet('xlsx', 0.95, 1.3);
  g.add(file);
  return {
    group: g,
    labelY: 5.5,
    sink: V(0.2, 2.9, -1.7),
    update(f) {
      const p = screenProgress(f, 0.28, 0.72);
      scr.set(p);
      const k = smooth(0.75, 0.95, p);
      file.visible = k > 0.01;
      file.scale.setScalar(Math.max(k, 0.001));
      file.position.set(lerp(1.6, 3.05, k), 2.2 + Math.sin(f.time * 2) * 0.08, lerp(-1.6, -0.9, k));
      file.rotation.set(-0.15, -0.25, 0.06);
    },
  };
}

function buildStation(kind, sys, laneIndex) {
  switch (kind) {
    case 'readList': return stScanner(sys, { screen: 'need', db: true });
    case 'readListPlain': return stScanner(sys, { screen: 'need', db: false });
    case 'readFlyer': return stScanner(sys, { screen: 'cells', db: false });
    case 'warehouse': return stWarehouse(sys);
    case 'scope': return stScope(sys, laneIndex);
    case 'match': return stMatch(sys, { double: sys.id === 'mandai' });
    case 'ai': return stAI(sys);
    case 'report': return stReport(sys, { crops: false });
    case 'reportCrop': return stReport(sys, { crops: true });
    case 'editions': return stEditions(sys, laneIndex);
    case 'days': return stDays(sys);
    case 'excel': return stExcel(sys);
    default: throw new Error('unknown station ' + kind);
  }
}

function ribbon(curve, half, color, opacity) {
  const N = 56;
  const pos = [];
  const idx = [];
  const p = V(0, 0, 0);
  const tg = V(0, 0, 0);
  for (let i = 0; i <= N; i++) {
    curve.getPointAt(i / N, p);
    curve.getTangentAt(i / N, tg);
    const nx = -tg.z;
    const nz = tg.x;
    const l = Math.hypot(nx, nz) || 1;
    pos.push(p.x + (nx / l) * half, p.y, p.z + (nz / l) * half, p.x - (nx / l) * half, p.y, p.z - (nz / l) * half);
    if (i < N) {
      const a = i * 2;
      idx.push(a, a + 1, a + 2, a + 1, a + 3, a + 2);
    }
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  geo.setIndex(idx);
  const m = new THREE.Mesh(geo, basic(color, opacity));
  m.renderOrder = 2;
  return m;
}

// ---------- một dây chuyền ----------
export function buildLane(sys, index, z, onArrive) {
  const n = sys.stations.length;
  const g = new THREE.Group();
  g.position.set(0, 0.3, z);
  const xEnd = X0 + GAP * n;

  const baseLen = xEnd + 4.2 + 14;
  g.add(at(box(baseLen, 0.3, 6.3, M(tint(sys.color, 0.87)), 0.14), -14 + baseLen / 2, -0.15, 0));

  const bx0 = X0 - 1.3;
  const bl = xEnd + 1.7 - bx0;
  g.add(at(box(bl, 0.12, 1.75, M('#2c3150'), 0.05), bx0 + bl / 2, 0.06, 0));
  const bt = beltTex();
  bt.repeat.set(bl / 0.9, 1);
  const belt = new THREE.Mesh(new THREE.PlaneGeometry(bl - 0.1, 1.6), new THREE.MeshStandardMaterial({ map: bt, roughness: 0.9 }));
  belt.rotation.x = -Math.PI / 2;
  belt.position.set(bx0 + bl / 2, 0.123, 0);
  belt.receiveShadow = true;
  g.add(belt);
  for (const zz of [-0.95, 0.95]) g.add(at(box(bl, 0.2, 0.12, M('#ffffff'), 0.04), bx0 + bl / 2, 0.1, zz));

  const stops = [X0];
  const stations = sys.stations.map((s, i) => {
    const st = buildStation(s.kind, sys, index);
    const x = X0 + GAP * (i + 1);
    stops.push(x);
    st.group.position.set(x, 0, 0);
    st.group.userData.nav = { sys: index, step: i + 1 };
    g.add(st.group);
    const lb = makeLabel(() => T(s.label), { h: 0.62, badge: String(i + 1), accent: sys.color, group: index, station: i });
    lb.sprite.position.set(x, st.labelY, st.labelZ ?? -1.9);
    lb.sprite.userData.nav = { sys: index, step: i + 1 };
    g.add(lb.sprite);
    return st;
  });

  const carriers = [];
  for (let k = 0; k < n; k++) {
    const c = new THREE.Group();
    const tray = at(box(3.0, 0.14, 1.25, M('#eef1f8'), 0.06), 0, 0.07, 0);
    c.add(tray);
    const A = makePayload(sys.payloads[k]);
    const B = k < n - 1 ? makePayload(sys.payloads[k + 1]) : null;
    c.add(A);
    if (B) c.add(B);
    c.position.y = 0.13;
    g.add(c);
    carriers.push({ g: c, tray, A, B });
  }
  const sink = stations[n - 1].sink || V(0.2, 2.9, -1.7);

  // nét bút từ Marker vào dây chuyền
  const oz = HUB_OUT.z - z;
  const stroke = new THREE.CatmullRomCurve3(
    [V(HUB_OUT.x, 0.02, oz), V(-14.3, 0.02, oz * 0.45), V(-12.4, 0.02, 0), V(bx0 + 0.2, 0.02, 0)],
    false,
    'centripetal'
  );
  g.add(ribbon(stroke, 0.42, sys.color, 0.6));
  const dots = [0, 1, 2].map(() => {
    const m = new THREE.Mesh(new THREE.SphereGeometry(0.17, 16, 12), glow(sys.color, 1.2));
    g.add(m);
    return m;
  });

  // đường kết quả quay về Marker
  const p0 = V(xEnd + 0.2, 4.55, -1.8);
  const p2 = V(HUB_TOP.x, HUB_TOP.y - 0.3, HUB_TOP.z - z);
  const p1 = V((p0.x + p2.x) / 2, 9.5, (p0.z + p2.z) / 2);
  const arc = new THREE.QuadraticBezierCurve3(p0, p1, p2);
  const arcMesh = new THREE.Mesh(new THREE.TubeGeometry(arc, 72, 0.035, 6), basic(sys.color, 0.32));
  g.add(arcMesh);
  const packet = [0, 1, 2, 3, 4].map((i) => {
    const m = new THREE.Mesh(new THREE.SphereGeometry(0.3 - i * 0.045, 16, 12), basic(i === 0 ? '#ffffff' : sys.color, i === 0 ? 1 : 0.75 - i * 0.12));
    g.add(m);
    return m;
  });
  const halo = new THREE.Mesh(new THREE.SphereGeometry(0.46, 16, 12), basic(sys.color, 0.35));
  g.add(halo);

  const title = makeLabel(
    () => T(sys.name) + (env.showClient && sys.client ? `（${sys.client}）` : ''),
    { h: 0.95, badge: String(index + 1), accent: sys.color, solid: true, ref: 26, min: 0.3, max: 1.7, title: true, lane: index }
  );
  title.sprite.center.set(0, 0.5);
  title.sprite.position.set(-13.4, 2.6, -1.9);
  title.sprite.userData.nav = { sys: index, step: 0 };
  g.add(title.sprite);

  const offset = index * 0.31;
  let arrived = true;
  const f = { d: 0, mv: 0, m: 0, p: 0, time: 0, dt: 0 };

  return {
    group: g,
    index,
    z,
    stops,
    clickables: [...stations.map((s) => s.group), title.sprite],
    showArc: true,
    update(time, dt) {
      const ph = time / CYCLE + offset;
      const p = ph % 1;
      const mv = Math.min(p / MOVE, 1);
      const m = ease(mv);
      const d = p < MOVE ? 0 : (p - MOVE) / (1 - MOVE);
      f.d = d; f.mv = mv; f.m = m; f.p = p; f.time = time; f.dt = dt;

      carriers.forEach((c, k) => {
        c.g.position.x = lerp(stops[k], stops[k + 1], m);
        const last = k === n - 1;
        const sw = last ? 0.24 : 0.62;
        let sA = 1;
        let trayS = 1;
        if (k === 0 && d === 0) sA = trayS = smooth(0, 0.45, mv);
        if (last) {
          const e = smooth(sw - 0.14, sw, d);
          sA = 1 - e;
          c.A.position.set(sink.x * e, e * 1.7, sink.z * e);
          trayS = 1 - smooth(0.82, 0.96, d);
        } else {
          c.A.position.set(0, 0, 0);
          if (d >= sw) sA = 0;
        }
        c.A.visible = sA > 0.01;
        c.A.scale.setScalar(Math.max(sA, 0.001));
        if (c.B) {
          const on = d >= sw;
          c.B.visible = on;
          if (on) {
            const u = (d - sw) / 0.12;
            c.B.scale.setScalar(1 + (u < 1 ? Math.sin(Math.PI * u) * 0.22 : 0));
          }
        }
        c.tray.visible = trayS > 0.01;
        c.tray.scale.setScalar(Math.max(trayS, 0.001));
      });

      stations.forEach((s) => s.update(f));
      bt.offset.x = -((Math.floor(ph) + m) * GAP) / 0.9;

      dots.forEach((dm, i) => {
        const u = (time * 0.22 + i / 3 + offset) % 1;
        stroke.getPointAt(u, dm.position);
        dm.position.y = 0.28;
        dm.scale.setScalar(Math.sin(Math.PI * u) * 0.9 + 0.2);
      });

      const u = clamp(p / 0.62, 0, 1);
      arcMesh.visible = this.showArc;
      const fly = this.showArc && u < 1 && time > CYCLE * (1 - offset) + 0.01;
      packet.forEach((pm, i) => {
        pm.visible = fly;
        if (fly) arc.getPoint(clamp(ease(u) - i * 0.022, 0, 1), pm.position);
      });
      halo.visible = fly;
      if (fly) {
        halo.position.copy(packet[0].position);
        arrived = false;
      } else if (!arrived) {
        arrived = true;
        onArrive(sys.color);
      }
    },
  };
}

// ---------- trạm trung tâm Marker ----------
function makePerson() {
  const g = new THREE.Group();
  for (const x of [-0.14, 0.14]) g.add(at(cyl(0.11, 0.11, 0.6, M(NAVY), 12), x, 0.3, 0));
  g.add(at(shadow(new THREE.Mesh(new THREE.CapsuleGeometry(0.3, 0.55, 6, 16), M('#ffffff'))), 0, 1.12, 0));
  g.add(at(shadow(new THREE.Mesh(new THREE.SphereGeometry(0.27, 24, 16), M('#f3cfae'))), 0, 1.92, 0));
  const hair = new THREE.Mesh(new THREE.SphereGeometry(0.29, 24, 16, 0, Math.PI * 2, 0, Math.PI * 0.55), M('#3a2a22'));
  hair.position.set(0, 1.95, -0.02);
  hair.rotation.x = -0.3;
  g.add(hair);
  g.scale.setScalar(1.2);
  return g;
}

export function buildHub(sysColors) {
  const g = new THREE.Group();
  g.add(at(box(8, 0.3, 30, M('#2b2f58'), 0.14), -18, 0.15, 0));

  const set = new THREE.Group();
  set.position.set(-19.2, 0.3, -2.5);
  set.rotation.y = 0.5;
  set.add(at(box(2.0, 0.2, 1.1, M('#3a3f73')), 0, 0.1, 0));
  set.add(at(box(0.44, 1.3, 0.3, M('#3a3f73')), 0, 0.8, -0.05));
  set.add(at(box(7.3, 4.5, 0.3, M('#1b1e3d'), 0.16), 0, 3.6, 0));
  const face = new THREE.Mesh(new THREE.PlaneGeometry(6.9, 4.05), new THREE.MeshBasicMaterial({ map: hubScreenTex(sysColors), toneMapped: false }));
  face.position.set(0, 3.6, 0.156);
  set.add(face);
  const barMat = new THREE.MeshStandardMaterial({ color: '#ffd84a', emissive: '#ffd84a', emissiveIntensity: 0.5, roughness: 0.5 });
  set.add(at(box(3.2, 0.1, 0.1, barMat, 0.04), 0, 1.22, 0.16));
  // bàn, laptop, người phụ trách
  set.add(at(box(2.6, 0.1, 1.15, M('#dfe4f2')), 0.2, 1.0, 3.3));
  for (const x of [-0.9, 1.3]) set.add(at(box(0.12, 1.0, 0.9, M('#c9cfe3')), x, 0.5, 3.3));
  set.add(at(box(0.85, 0.05, 0.58, M('#8e98b6'), 0.02), 0.2, 1.08, 3.35));
  const lid = at(box(0.85, 0.56, 0.05, M('#8e98b6'), 0.02), 0.2, 1.34, 3.05);
  lid.rotation.x = 0.2;
  set.add(lid);
  const person = makePerson();
  person.position.set(0.2, 0, 4.35);
  person.rotation.y = Math.PI;
  set.add(person);
  set.userData.nav = { sys: -1, step: 1 };
  g.add(set);

  // cây bút dạ quang: "Marker" vẽ ra 3 luồng
  const pen = new THREE.Group();
  pen.position.copy(HUB_OUT);
  pen.add(at(box(0.3, 0.34, 0.14, M('#ffd84a'), 0.03), 0, 0.17, 0));
  pen.add(at(cyl(0.3, 0.15, 0.46, M(NAVY)), 0, 0.56, 0));
  pen.add(at(cyl(0.36, 0.36, 3.0, M('#ffd84a')), 0, 2.28, 0));
  pen.add(at(cyl(0.375, 0.375, 0.5, M('#ffffff')), 0, 2.2, 0));
  pen.add(at(cyl(0.38, 0.38, 0.4, M(NAVY)), 0, 3.96, 0));
  pen.rotation.set(0.62, 0, -0.38);
  pen.scale.setScalar(0.85);
  g.add(pen);

  const label = makeLabel(() => T(UI.hubLabel), { h: 0.9, accent: NAVY, solid: true, ref: 26, min: 0.3, max: 1.7, title: true });
  label.sprite.position.set(-19.2, 6.95, -2.5);
  label.sprite.userData.nav = { sys: -1, step: 1 };
  g.add(label.sprite);

  let pulse = 0;
  return {
    group: g,
    clickables: [set, label.sprite],
    userPos: V(-17.0, 0.3, 1.3),
    flash(color) {
      barMat.color.set(color);
      barMat.emissive.set(color);
      pulse = 1;
    },
    update(dt) {
      pulse = Math.max(0, pulse - dt * 0.7);
      barMat.emissiveIntensity = 0.5 + pulse * 2.6;
    },
  };
}
