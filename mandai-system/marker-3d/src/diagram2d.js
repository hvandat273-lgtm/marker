// Sơ đồ 2D kiểu mạng nơ-ron: nền tối, mỗi bước là một nơ-ron phát sáng xếp theo lớp,
// dây nối thẳng giữa các lớp, tín hiệu chạy trên dây của bước đang xem.
// Dùng chung nội dung và thứ tự bước với cảnh 3D; main.js gọi update(sys, step) mỗi lần đổi bước.
import { D2, SYSTEMS } from './content.js';

const W = 1280;
const H = 580;
const ROWS = [138, 300, 462]; // tâm của ba hàng (ba hệ thống)
const COLS = [240, 400, 560, 720, 880, 1040]; // tâm của sáu lớp
const R = 30;
const R_AI = 36;
const HUB = { x: 76, y: 300, r: 44 };
const END = { x: 1204, y: 300, r: 44 };
const AI_COL = 4;
const OUT_COL = 5;
// các lớp theo vai trò: người phụ trách | chương trình (3 lớp) | AI | kết quả
const LAYERS = [
  { role: 'user', from: 0, to: 0 },
  { role: 'prog', from: 1, to: 3 },
  { role: 'ai', from: AI_COL, to: AI_COL },
  { role: 'out', from: OUT_COL, to: OUT_COL },
];
const EDITION_COLORS = ['#6f9bff', '#2fd0c6', '#b98cff'];
const ROLE_COLOR = { user: '#ffb300', prog: '#4d8dff', ai: '#9d7bff', out: '#35c98a' };
const FOCUS_BELOW = 0.62; // màn hình hẹp: khi cả sơ đồ bị thu nhỏ hơn mức này thì phóng vào bước đang xem

const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
const rgb = (hex) => {
  const n = parseInt(hex.slice(1), 16);
  return [n >> 16, (n >> 8) & 255, n & 255];
};
const rgba = (hex, a) => `rgba(${rgb(hex).join(',')},${a})`;
const mix = (hex, t) => `rgb(${rgb(hex).map((v) => Math.round(v + (255 - v) * t)).join(',')})`; // pha với trắng
// màu của một hệ thống: gốc, sáng, rất sáng và các mức trong suốt (không dùng color-mix để chạy được trên trình duyệt cũ)
const tones = (c) =>
  `--c:${c};--cl:${mix(c, 0.42)};--ct:${mix(c, 0.82)};--c12:${rgba(c, 0.12)};--c26:${rgba(c, 0.26)};--c40:${rgba(c, 0.4)};--c60:${rgba(c, 0.6)}`;

const svgIcon = (body) =>
  `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;
const DOC_SCAN = '<rect x="5" y="3" width="14" height="18" rx="2.2"/><path d="M8.5 7.5h7M8.5 16.5h5"/><path d="M2.5 12h19"/>';
const ICON = {
  attach: '<path d="M19.5 11.2l-7.6 7.6a4.6 4.6 0 0 1-6.5-6.5l8.1-8.1a3.1 3.1 0 0 1 4.4 4.4l-8 8a1.6 1.6 0 0 1-2.3-2.3l7.3-7.2"/>',
  readList: DOC_SCAN,
  readListPlain: DOC_SCAN,
  readFlyer: '<rect x="4" y="3" width="16" height="18" rx="2.2"/><rect x="7" y="6.5" width="4" height="4.5" rx=".8"/><rect x="13" y="6.5" width="4" height="4.5" rx=".8"/><rect x="7" y="13.5" width="4" height="4.5" rx=".8"/><rect x="13" y="13.5" width="4" height="4.5" rx=".8"/>',
  match: '<rect x="2.5" y="5" width="6.5" height="14" rx="1.6"/><rect x="15" y="5" width="6.5" height="14" rx="1.6"/><path d="M10.6 9.6h3.2m-1.3-1.4l1.4 1.4-1.4 1.4M13.4 14.4h-3.2m1.3-1.4l-1.4 1.4 1.4 1.4"/>',
  ai: '<circle cx="10.5" cy="13.5" r="7"/><path d="M8.2 12.2v2.2M12.8 12.2v2.2"/><path d="M19 2.2l.9 2.1 2.1.9-2.1.9-.9 2.1-.9-2.1-2.1-.9 2.1-.9z" fill="currentColor"/>',
  report: '<rect x="3.5" y="3.5" width="17" height="17" rx="2.6"/><path d="M7.5 8.5h.01M7.5 12h.01M7.5 15.5h.01"/><path d="M10.5 8.5h6M10.5 12h4M10.5 15.5h6"/>',
  reportCrop: '<rect x="2.5" y="4" width="10.5" height="16" rx="2"/><path d="M5.5 8.5h4.5M5.5 12h3"/><rect x="15" y="9" width="7" height="7" rx="1.4" stroke-dasharray="2 1.7"/>',
  warehouse: '<ellipse cx="12" cy="6" rx="7.5" ry="3"/><path d="M4.5 6v12c0 1.7 3.4 3 7.5 3s7.5-1.3 7.5-3V6"/><path d="M4.5 12c0 1.7 3.4 3 7.5 3s7.5-1.3 7.5-3"/>',
  scope: '<rect x="3" y="6.5" width="11" height="14" rx="1.8"/><path d="M8 3.5h11a2 2 0 0 1 2 2V17"/><path d="M5.8 13.6l2 2 3.6-4"/>',
  editions: EDITION_COLORS.map((c, i) => `<rect x="${2.5 + i * 6.7}" y="6.5" width="5.6" height="11" rx="1.4" fill="${c}" stroke="none"/>`).join(''),
  days: '<rect x="3.5" y="4.5" width="17" height="16" rx="2.4"/><path d="M3.5 9.5h17M8 2.8v3.4M16 2.8v3.4"/><path d="M7.5 13.5h3M13.5 13.5h3M7.5 17h3"/>',
  excel: '<rect x="2.5" y="3.5" width="13" height="17" rx="2.2"/><path d="M2.5 9h13M2.5 14.5h13M8 9v11.5"/><path d="M19.5 8.5v8m-2.4-2.4l2.4 2.4 2.4-2.4"/>',
  crop: '<rect x="4" y="4" width="16" height="16" rx="2.4" stroke-dasharray="2.6 2.2"/><path d="M7.5 16l3.2-3.6 2.4 2.4 1.8-1.8 1.8 2"/>',
  check: '<path d="M5 12.5l4.2 4.2L19 7.5" stroke-width="3.4"/>',
};

const el = (tag, cls, html) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (html != null) e.innerHTML = html;
  return e;
};
const esc = (s) => String(s).replace(/[&<>]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c]);
const RINGS = '<i class="d2-ring"></i><i class="d2-ring b"></i>';

// đoạn thẳng nối hai nơ-ron, cắt ở mép vòng tròn
function seg(a, b, gap = 5) {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const d = Math.hypot(dx, dy) || 1;
  const p = (o, s) => `${(o.x + (dx / d) * s).toFixed(1)} ${(o.y + (dy / d) * s).toFixed(1)}`;
  return `M${p(a, a.r + gap)}L${p(b, -(b.r + gap))}`;
}

export function buildDiagram(root, { T, onPick, onTouch = () => {}, showClient = false }) {
  root.classList.add('d2');
  const stage = el('div', 'd2-stage');
  stage.style.width = W + 'px';
  stage.style.height = H + 'px';
  root.append(stage);

  const NS = 'http://www.w3.org/2000/svg';
  const svgEl = (tag, attrs) => {
    const e = document.createElementNS(NS, tag);
    for (const k in attrs) e.setAttribute(k, attrs[k]);
    return e;
  };
  const svg = svgEl('svg', { class: 'd2-wires', viewBox: `0 0 ${W} ${H}`, width: W, height: H, 'aria-hidden': 'true' });

  const layersEl = []; // { el, role }
  const lanesEl = []; // dải sáng của hàng + nhãn tên hệ thống
  const nodes = []; // { el, sys, step, x, y }
  const wires = []; // { el, sys, from }  from = -1: Marker -> bước 0 ; from = k: bước k -> k+1 (k cuối: -> Marker)
  const texts = []; // các hàm vẽ lại chữ khi đổi ngôn ngữ

  // vị trí từng nơ-ron: người phụ trách ở lớp 0, chương trình ở lớp 1-3, AI ở lớp 4, kết quả ở lớp 5.
  // Hệ không dùng AI thì đi thẳng từ lớp 3 sang lớp kết quả.
  const grid = SYSTEMS.map((s, i) =>
    s.steps.map((st, k) => {
      const col = st.role === 'ai' ? AI_COL : st.role === 'out' ? OUT_COL : k;
      return { x: COLS[col], y: ROWS[i], r: st.role === 'ai' ? R_AI : R, col, sys: i, step: k };
    })
  );
  const usesAI = SYSTEMS.map((s) => s.steps.some((st) => st.role === 'ai'));

  // ----- các lớp (cột) theo vai trò -----
  LAYERS.forEach((L) => {
    const c = ROLE_COLOR[L.role];
    const band = el('div', 'd2-layer', '<span class="d2-layer-h"><u></u><span></span></span>');
    band.style.cssText = `left:${COLS[L.from] - 72}px;top:4px;width:${COLS[L.to] - COLS[L.from] + 144}px;height:${H - 8}px;--rc:${c};--rt:${mix(c, 0.55)};--r14:${rgba(c, 0.14)};--r07:${rgba(c, 0.07)};--r03:${rgba(c, 0.03)}`;
    texts.push(() => { band.querySelector('span span').textContent = T(D2.role[L.role]); });
    stage.append(band);
    layersEl.push({ el: band, role: L.role });
  });

  // ----- dải sáng của hàng đang xem -----
  SYSTEMS.forEach((s, i) => {
    const lane = el('div', 'd2-lane');
    lane.style.cssText = `left:150px;top:${ROWS[i] - 52}px;width:${W - 300}px;${tones(s.color)}`;
    stage.append(lane);
    lanesEl.push(lane);
  });

  stage.append(svg);

  // ----- dây mờ giữa các lớp kề nhau (chỉ để tạo hình mạng nơ-ron, không phải luồng dữ liệu thật) -----
  let gi = 0;
  const flat = grid.flat();
  for (let c = 0; c < OUT_COL; c++) {
    for (const a of flat.filter((n) => n.col === c)) {
      for (const b of flat.filter((n) => n.col === c + 1)) {
        if (a.sys === b.sys) continue;
        // hệ không dùng AI thì không vẽ dây mờ nào chạm vào lớp AI
        if ((b.col === AI_COL && !usesAI[a.sys]) || (a.col === AI_COL && !usesAI[b.sys])) continue;
        const p = svgEl('path', { class: 'd2-syn', d: seg(a, b) });
        p.style.animationDelay = `${-((gi++ * 0.83) % 6).toFixed(2)}s`;
        svg.append(p);
      }
    }
  }

  // một dây thật: quầng sáng + nét chính + tín hiệu chạy (vệt sáng và quầng của vệt)
  const wire = (sys, from, a, b) => {
    const d = seg(a, b);
    const g = svgEl('g', { class: 'd2-wire' });
    // --dl: lệch pha để tín hiệu trên các dây không chạy đều tăm tắp
    g.style.cssText = `--fc:${SYSTEMS[sys].color};--fl:${mix(SYSTEMS[sys].color, 0.42)};--dl:${-((wires.length * 0.41) % 1.5).toFixed(2)}s`;
    g.append(
      svgEl('path', { class: 'glow', d }),
      svgEl('path', { class: 'line', d }),
      svgEl('path', { class: 'halo', d }),
      svgEl('path', { class: 'dots', d })
    );
    svg.append(g);
    wires.push({ el: g, sys, from });
  };

  // ----- nhãn tên hệ thống (nằm trên lớp dây) -----
  SYSTEMS.forEach((s, i) => {
    const head = el('button', 'd2-lane-h');
    head.type = 'button';
    head.style.cssText = `left:${COLS[0] - R}px;top:${ROWS[i] - 72}px;${tones(s.color)}`;
    head.addEventListener('click', () => onPick(i, 0));
    texts.push(() => {
      const client = showClient && s.client ? `（${esc(s.client)}）` : '';
      head.innerHTML = `<b>${i + 1}</b><span class="nm">${esc(T(s.name))}${client}</span><span class="sb">${esc(T(s.sub))}</span>`;
    });
    stage.append(head);
    lanesEl.push(head);
  });

  // ----- hai nơ-ron Marker: lớp vào (màn hình chat) và lớp ra (hiện kết quả) -----
  const mkHub = (at, cls, tag, sub, step) => {
    const n = el('button', 'd2-node d2-hub ' + cls);
    n.type = 'button';
    n.style.cssText = `left:${at.x - at.r}px;top:${at.y - at.r}px;width:${at.r * 2}px;height:${at.r * 2}px`;
    n.innerHTML = `<span class="d2-box"><span class="d2-mk">Marker</span></span>${RINGS}<span class="d2-tag">${tag}</span><span class="d2-cap"><b></b></span>`;
    n.addEventListener('click', () => onPick(-1, step));
    texts.push(() => {
      n.querySelector('b').textContent = T(sub);
      n.title = `Marker — ${T(sub)}`;
      n.setAttribute('aria-label', n.title);
    });
    stage.append(n);
    return n;
  };
  const hub = mkHub(HUB, 'trigger', 'INPUT', D2.hubSub, 1);
  const end = mkHub(END, 'end', 'OUTPUT', D2.endSub, 0);

  // ----- nơ-ron của từng bước -----
  SYSTEMS.forEach((s, i) => {
    const row = grid[i];
    wire(i, -1, HUB, row[0]);
    s.steps.forEach((st, k) => {
      const at = row[k];
      const kind = k === 0 ? 'attach' : s.stations[k - 1].kind;
      const isAI = st.role === 'ai';
      const node = el('button', `d2-node r-${st.role}${isAI ? ' ai' : ''}`);
      node.type = 'button';
      node.style.cssText = `left:${at.x - at.r}px;top:${at.y - at.r}px;width:${at.r * 2}px;height:${at.r * 2}px;${tones(s.color)}`;
      node.innerHTML =
        `<span class="d2-box"><span class="d2-ico">${svgIcon(ICON[kind])}</span></span>${RINGS}` +
        `<span class="d2-chk">${svgIcon(ICON.check)}</span>` +
        `<span class="d2-cap"><b></b>${k === 0 ? '<i class="f"></i>' : ''}</span>` +
        (isAI ? `<span class="d2-sub"><i class="t"></i><span class="c">${svgIcon(ICON.crop)}</span></span>` : '');
      node.addEventListener('click', () => onPick(i, k));
      texts.push(() => {
        node.querySelector('b').textContent = k === 0 ? T(D2.attach) : T(s.stations[k - 1].label);
        node.title = `${k + 1}. ${T(st.title)}`;
        node.setAttribute('aria-label', node.title);
        if (isAI) node.querySelector('.t').textContent = T(D2.crop);
        if (k === 0) node.querySelector('.f').textContent = T(D2.files[s.id]);
      });
      stage.append(node);
      nodes.push({ el: node, sys: i, step: k, x: at.x, y: at.y });
      wire(i, k, at, k < row.length - 1 ? row[k + 1] : END);
    });
  });

  // ----- chú giải trạng thái -----
  const legend = el('div', 'd2-legend');
  stage.append(legend);
  texts.push(() => {
    legend.innerHTML =
      `<p><em class="run"></em>${esc(T(D2.running))}</p>` +
      `<p><em class="ok">${svgIcon(ICON.check)}</em>${esc(T(D2.done))}</p>` +
      `<p><em class="sig"></em>${esc(T(D2.signal))}</p>`;
  });

  const redraw = () => texts.forEach((f) => f());
  redraw();

  // ---------- khung nhìn: tự căn theo bước, kéo để di chuyển, cuộn / chụm để phóng to ----------
  const cur = { sys: -1, step: 0 };
  const cam = { x: 0, y: 0, k: 1 };
  let region = { left: 0, top: 0, right: W, bottom: H };
  const size = () => ({ w: Math.max(120, region.right - region.left), h: Math.max(80, region.bottom - region.top) });
  const fitAll = () => {
    const { w, h } = size();
    return Math.min(w / W, h / H);
  };
  function apply(animate) {
    stage.classList.toggle('anim', !!animate);
    stage.style.transform = `translate(${cam.x.toFixed(1)}px,${cam.y.toFixed(1)}px) scale(${cam.k.toFixed(4)})`;
  }
  function focus(animate) {
    const { w, h } = size();
    let r = { x: 0, y: 0, w: W, h: H };
    let cap = Infinity;
    if (fitAll() < FOCUS_BELOW && cur.sys >= 0) {
      const n = nodes.find((o) => o.sys === cur.sys && o.step === cur.step);
      const rw = 470;
      r = { x: clamp(n.x - rw / 2, 0, W - rw), y: n.y - 100, w: rw, h: 194 };
      cap = 1.4;
    }
    cam.k = Math.min(w / r.w, h / r.h, cap);
    cam.x = region.left + (w - r.w * cam.k) / 2 - r.x * cam.k;
    cam.y = region.top + (h - r.h * cam.k) / 2 - r.y * cam.k;
    apply(animate);
  }
  function zoomAt(px, py, f, animate) {
    const base = fitAll();
    const k = clamp(cam.k * f, base * 0.5, Math.max(3, base * 4));
    cam.x = px - (px - cam.x) * (k / cam.k);
    cam.y = py - (py - cam.y) * (k / cam.k);
    cam.k = k;
    apply(animate);
  }

  const pts = new Map();
  let drag = null;
  let pinch = null;
  let moved = false;
  let swallowClick = false;
  const two = () => {
    const [a, b] = [...pts.values()];
    return { d: Math.hypot(a.x - b.x, a.y - b.y) || 1, x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
  };
  root.addEventListener('pointerdown', (e) => {
    if (e.button > 0) return;
    onTouch();
    pts.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pts.size === 1) {
      drag = { x: e.clientX, y: e.clientY, cx: cam.x, cy: cam.y };
      moved = false;
    } else if (pts.size === 2) {
      pinch = two();
      moved = true;
    }
  });
  root.addEventListener('pointermove', (e) => {
    if (!pts.has(e.pointerId)) return;
    pts.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pts.size === 2 && pinch) {
      const now = two();
      cam.x += now.x - pinch.x;
      cam.y += now.y - pinch.y;
      zoomAt(now.x, now.y, now.d / pinch.d, false);
      pinch = now;
    } else if (pts.size === 1 && drag) {
      const dx = e.clientX - drag.x;
      const dy = e.clientY - drag.y;
      if (!moved) {
        if (Math.hypot(dx, dy) < 6) return;
        moved = true;
        root.classList.add('grabbing');
        try { root.setPointerCapture(e.pointerId); } catch { /* con trỏ đã nhả */ }
      }
      cam.x = drag.cx + dx;
      cam.y = drag.cy + dy;
      apply(false);
    }
  });
  const release = (e) => {
    if (!pts.delete(e.pointerId)) return;
    pinch = null;
    if (pts.size === 1) {
      const p = [...pts.values()][0];
      drag = { x: p.x, y: p.y, cx: cam.x, cy: cam.y };
    } else if (pts.size === 0) {
      drag = null;
      root.classList.remove('grabbing');
      if (moved) {
        // vừa kéo xong: không coi là bấm vào nơ-ron
        swallowClick = true;
        setTimeout(() => { swallowClick = false; }, 0);
      }
    }
  };
  root.addEventListener('pointerup', release);
  root.addEventListener('pointercancel', release);
  root.addEventListener('click', (e) => {
    if (!swallowClick) return;
    swallowClick = false;
    e.stopPropagation();
    e.preventDefault();
  }, true);
  root.addEventListener('wheel', (e) => {
    e.preventDefault();
    onTouch();
    zoomAt(e.clientX, e.clientY, Math.exp(-e.deltaY * (e.deltaMode === 1 ? 0.05 : 0.0015)), false);
  }, { passive: false });

  return {
    redraw,
    // sys = -1: tổng quan (step 1 = nhấn mạnh nơ-ron Marker)
    update(sys, step, animate = true) {
      cur.sys = sys;
      cur.step = step;
      const last = sys >= 0 ? SYSTEMS[sys].steps.length - 1 : -1;
      const role = sys >= 0 ? SYSTEMS[sys].steps[step].role : '';
      stage.classList.toggle('one', sys >= 0); // đang xem một hệ: dây mờ lùi hẳn về sau
      layersEl.forEach((l) => l.el.classList.toggle('on', l.role === role));
      lanesEl.forEach((l, i) => {
        l.classList.toggle('on', i % SYSTEMS.length === sys);
        l.classList.toggle('dim', sys >= 0 && i % SYSTEMS.length !== sys);
      });
      nodes.forEach((n) => {
        const mine = n.sys === sys;
        n.el.classList.toggle('dim', sys >= 0 && !mine);
        n.el.classList.toggle('cur', mine && n.step === step);
        n.el.classList.toggle('done', mine && n.step < step);
      });
      wires.forEach((w) => {
        const mine = w.sys === sys;
        w.el.classList.toggle('dim', sys >= 0 && !mine);
        w.el.classList.toggle('done', mine && w.from < step);
        // tín hiệu chạy: tổng quan thì mọi dây; khi xem một hệ thì dây đi vào bước đang xem, bước cuối thêm dây về Marker
        w.el.classList.toggle('flow', sys < 0 || (mine && (w.from === step - 1 || (step === last && w.from === last))));
      });
      hub.classList.toggle('cur', sys < 0 && step === 1);
      hub.classList.toggle('done', sys >= 0);
      end.classList.toggle('hot', sys >= 0 && step === last);
      const hc = sys >= 0 ? SYSTEMS[sys].color : '#ffd84a';
      end.style.setProperty('--hc', mix(hc, 0.3));
      end.style.setProperty('--hg', rgba(hc, 0.45));
      focus(animate);
    },
    setRegion(r) {
      region = r;
      root.style.setProperty('--top', Math.max(0, Math.round(r.top)) + 'px');
      focus(false);
    },
    fit: () => focus(true),
    zoomBy(f) {
      const { w, h } = size();
      zoomAt(region.left + w / 2, region.top + h / 2, f, true);
    },
  };
}
