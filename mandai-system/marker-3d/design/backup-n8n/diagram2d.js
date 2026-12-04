// Sơ đồ 2D kiểu canvas workflow: node vuông, nhãn dưới node, dây nối cong, sticky note làm làn.
// Dùng chung nội dung và thứ tự bước với cảnh 3D; main.js gọi update(sys, step) mỗi lần đổi bước.
import { UI, D2, SYSTEMS } from './content.js';

const W = 1280;
const H = 540;
const LANE = { x: 176, w: 960, h: 168, ys: [8, 186, 364] };
const NODE = 64;
const AI_W = 128;
const COL0 = 268;
const COL1 = 1058;
const HUB = { cx: 78, cy: 262, s: 76 };
const END = { cx: 1214, cy: 262, s: 76 };
const EDITION_COLORS = ['#4a7dff', '#19a8a0', '#9a63e6'];
const ROLE_COLOR = { user: '#ffb300', prog: '#3d7bff', ai: '#7a5cff', out: '#2eaa6a' };
const FOCUS_BELOW = 0.62; // màn hình hẹp: khi cả sơ đồ bị thu nhỏ hơn mức này thì phóng vào bước đang xem

const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
const rgba = (hex, a) => {
  const n = parseInt(hex.slice(1), 16);
  return `rgba(${n >> 16},${(n >> 8) & 255},${n & 255},${a})`;
};
const tones = (c) => `--c:${c};--c10:${rgba(c, 0.1)};--c14:${rgba(c, 0.14)};--c26:${rgba(c, 0.26)};--c34:${rgba(c, 0.34)}`;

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
  bolt: '<path d="M13.5 2.5L5 13.5h6l-1 8 8.5-11h-6z" fill="currentColor" stroke="none"/>',
  check: '<path d="M5 12.5l4.2 4.2L19 7.5" stroke-width="3.2"/>',
};

const el = (tag, cls, html) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (html != null) e.innerHTML = html;
  return e;
};
const esc = (s) => String(s).replace(/[&<>]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c]);

function curve(x1, y1, x2, y2) {
  if (Math.abs(y1 - y2) < 0.5) return `M${x1} ${y1}H${x2}`;
  const dx = Math.max(36, (x2 - x1) * 0.5);
  return `M${x1} ${y1}C${x1 + dx} ${y1} ${x2 - dx} ${y2} ${x2} ${y2}`;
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

  const lanesEl = [];
  const nodes = []; // { el, sys, step, cx }
  const wires = []; // { el, sys, from }  from = -1: Marker -> bước 0 ; from = k: bước k -> k+1 (k cuối: -> Marker)
  const texts = []; // các hàm vẽ lại chữ khi đổi ngôn ngữ

  // một dây nối: nét chính + mũi tên + lớp chấm chạy
  const wire = (sys, from, x1, y1, x2, y2) => {
    const d = curve(x1, y1, x2 - 4, y2);
    const g = svgEl('g', { class: 'd2-wire' });
    g.style.setProperty('--fc', SYSTEMS[sys].color);
    g.append(
      svgEl('path', { class: 'line', d }),
      svgEl('path', { class: 'head', d: `M${x2 - 3} ${y2}l-8 -4.6v9.2z` }),
      svgEl('path', { class: 'dots', d })
    );
    svg.append(g);
    wires.push({ el: g, sys, from });
  };

  // ----- sticky note làm làn -----
  SYSTEMS.forEach((s, i) => {
    const lane = el('div', 'd2-lane');
    lane.style.cssText = `left:${LANE.x}px;top:${LANE.ys[i]}px;width:${LANE.w}px;height:${LANE.h}px;${tones(s.color)}`;
    const head = el('button', 'd2-lane-h');
    head.type = 'button';
    head.addEventListener('click', () => onPick(i, 0));
    lane.append(head);
    texts.push(() => {
      const client = showClient && s.client ? `（${esc(s.client)}）` : '';
      head.innerHTML = `<b>${i + 1}</b><span class="nm">${esc(T(s.name))}${client}</span><span class="sb">${esc(T(s.sub))}</span>`;
    });
    stage.append(lane);
    lanesEl.push(lane);
  });

  stage.append(svg);

  // ----- hai node Marker: nơi bắt đầu (trigger) và nơi nhận kết quả -----
  const mkHub = (at, cls, sub, step) => {
    const n = el('button', 'd2-node d2-hub ' + cls);
    n.type = 'button';
    n.style.cssText = `left:${at.cx - at.s / 2}px;top:${at.cy - at.s / 2}px;width:${at.s}px;height:${at.s}px`;
    n.innerHTML = '<span class="d2-box"><span class="d2-mk">Marker</span></span><span class="d2-cap"><b>Marker</b><i class="s"></i></span>';
    n.addEventListener('click', () => onPick(-1, step));
    texts.push(() => { n.querySelector('.s').textContent = T(sub); });
    stage.append(n);
    return n;
  };
  const hub = mkHub(HUB, 'trigger', D2.hubSub, 1);
  hub.insertAdjacentHTML('afterbegin', `<span class="d2-bolt">${svgIcon(ICON.bolt)}</span>`);
  const end = mkHub(END, 'end', D2.endSub, 0);

  // ----- node của từng bước -----
  SYSTEMS.forEach((s, i) => {
    const n = s.steps.length;
    const cy = LANE.ys[i] + 44 + NODE / 2;
    const cx = (k) => COL0 + ((COL1 - COL0) * k) / (n - 1);
    const half = (k) => (s.steps[k].role === 'ai' ? AI_W : NODE) / 2;

    const hy = HUB.cy + (i - 1) * 20;
    wire(i, -1, HUB.cx + HUB.s / 2 + 5, hy, cx(0) - half(0), cy);
    const port = svgEl('circle', { class: 'port', cx: HUB.cx + HUB.s / 2, cy: hy, r: 5 });
    port.style.fill = s.color;
    svg.append(port);

    s.steps.forEach((st, k) => {
      const kind = k === 0 ? 'attach' : s.stations[k - 1].kind;
      const isAI = st.role === 'ai';
      const w = isAI ? AI_W : NODE;
      const node = el('button', `d2-node r-${st.role}${isAI ? ' wide' : ''}`);
      node.type = 'button';
      node.style.cssText = `left:${cx(k) - w / 2}px;top:${cy - NODE / 2}px;width:${w}px;height:${NODE}px;${tones(s.color)};--rc:${ROLE_COLOR[st.role]}`;
      const ico = `<span class="d2-ico">${svgIcon(ICON[kind])}</span>`;
      const chk = `<span class="d2-chk">${svgIcon(ICON.check)}</span>`;
      node.innerHTML = isAI
        ? `<span class="d2-box">${ico}<b class="in"></b></span>${chk}<span class="d2-sub"><span class="c">${svgIcon(ICON.crop)}</span><i class="t"></i></span>`
        : `<span class="d2-box">${ico}</span>${chk}<span class="d2-cap"><b></b><i class="r"><u></u><span></span></i>${k === 0 ? '<i class="f"></i>' : ''}</span>`;
      node.addEventListener('click', () => onPick(i, k));
      texts.push(() => {
        node.querySelector('b').textContent = k === 0 ? T(D2.attach) : T(s.stations[k - 1].label);
        node.title = `${k + 1}. ${T(st.title)}`;
        node.setAttribute('aria-label', node.title);
        if (isAI) node.querySelector('.t').textContent = T(D2.crop);
        else node.querySelector('.r span').textContent = T(D2.role[st.role]);
        if (k === 0) node.querySelector('.f').textContent = T(D2.files[s.id]);
      });
      stage.append(node);
      nodes.push({ el: node, sys: i, step: k, cx: cx(k) });

      if (k < n - 1) wire(i, k, cx(k) + half(k) + 5, cy, cx(k + 1) - half(k + 1), cy);
      else wire(i, k, cx(k) + half(k) + 5, cy, END.cx - END.s / 2, END.cy + (i - 1) * 20);
    });
  });

  // ----- chú giải (sticky vàng) -----
  const legend = el('div', 'd2-legend');
  stage.append(legend);
  texts.push(() => {
    legend.innerHTML =
      `<h4>${esc(T(D2.legend))}</h4>` +
      ['user', 'prog', 'ai', 'out'].map((r) => `<p><u style="background:${ROLE_COLOR[r]}"></u>${esc(T(UI.roles[r]))}</p>`).join('') +
      `<p class="st run"><em class="run"></em>${esc(T(D2.running))}</p><p class="st"><em class="ok">${svgIcon(ICON.check)}</em>${esc(T(D2.done))}</p>`;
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
      r = { x: clamp(n.cx - rw / 2, 0, W - rw), y: LANE.ys[cur.sys] - 6, w: rw, h: LANE.h + 12 };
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
        // vừa kéo xong: không coi là bấm vào node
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
    // sys = -1: tổng quan (step 1 = nhấn mạnh node Marker)
    update(sys, step, animate = true) {
      cur.sys = sys;
      cur.step = step;
      const last = sys >= 0 ? SYSTEMS[sys].steps.length - 1 : -1;
      lanesEl.forEach((l, i) => l.classList.toggle('dim', sys >= 0 && i !== sys));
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
        // chấm chạy: tổng quan thì mọi dây; khi xem một hệ thì dây đi vào bước đang xem, bước cuối thêm dây về Marker
        w.el.classList.toggle('flow', sys < 0 || (mine && (w.from === step - 1 || (step === last && w.from === last))));
      });
      hub.classList.toggle('cur', sys < 0 && step === 1);
      hub.classList.toggle('done', sys >= 0);
      end.classList.toggle('hot', sys >= 0 && step === last);
      end.style.setProperty('--c', sys >= 0 ? SYSTEMS[sys].color : '#262a4f');
      focus(animate);
    },
    setRegion(r) {
      region = r;
      focus(false);
    },
    fit: () => focus(true),
    zoomBy(f) {
      const { w, h } = size();
      zoomAt(region.left + w / 2, region.top + h / 2, f, true);
    },
  };
}
