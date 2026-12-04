// Hình vẽ bằng canvas cho giấy tờ, tờ rơi, màn hình. Không dùng ảnh ngoài, không dùng dữ liệu thật.
import * as THREE from 'three';

export const FONT = '"Segoe UI","Yu Gothic UI","Meiryo","Hiragino Sans","Noto Sans JP",sans-serif';

export function canvasTex(w, h, draw) {
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  const ctx = c.getContext('2d');
  draw(ctx, w, h);
  const t = new THREE.CanvasTexture(c);
  t.colorSpace = THREE.SRGBColorSpace;
  t.anisotropy = 8;
  return t;
}

export function rr(ctx, x, y, w, h, r) {
  const q = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + q, y);
  ctx.arcTo(x + w, y, x + w, y + h, q);
  ctx.arcTo(x + w, y + h, x, y + h, q);
  ctx.arcTo(x, y + h, x, y, q);
  ctx.arcTo(x, y, x + w, y, q);
  ctx.closePath();
}

const W = 256;
const H = 352;

function paper(ctx, bg = '#ffffff') {
  ctx.fillStyle = bg;
  ctx.fillRect(0, 0, W, H);
  ctx.strokeStyle = 'rgba(30,40,80,0.18)';
  ctx.lineWidth = 4;
  ctx.strokeRect(2, 2, W - 4, H - 4);
}

function bars(ctx, x, y, widths, h = 12, color = '#c3c9da') {
  ctx.fillStyle = color;
  let cx = x;
  for (const w of widths) {
    rr(ctx, cx, y, w, h, 4);
    ctx.fill();
    cx += w + 8;
  }
}

function listSheet(header) {
  return (ctx) => {
    paper(ctx);
    ctx.fillStyle = header;
    ctx.fillRect(4, 4, W - 8, 52);
    ctx.fillStyle = '#fff';
    rr(ctx, 18, 20, 110, 18, 5);
    ctx.fill();
    for (let r = 0; r < 8; r++) {
      const y = 74 + r * 33;
      ctx.fillStyle = r % 2 ? '#f4f6fb' : '#ffffff';
      ctx.fillRect(6, y - 6, W - 12, 33);
      bars(ctx, 16, y + 3, [26, 58 + ((r * 17) % 26)], 13, '#8e98b6');
      for (let c = 0; c < 6; c++) {
        ctx.fillStyle = (r * 5 + c * 3) % 7 === 0 ? '#b7bdcc' : '#e4e8f2';
        ctx.fillRect(146 + c * 17, y, 13, 19);
      }
    }
  };
}

function markRow(ctx, x, y, kind, size = 26) {
  const cx = x + size / 2;
  const cy = y + size / 2;
  ctx.lineWidth = 5;
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  if (kind === 'o') {
    ctx.strokeStyle = '#2eaa6a';
    ctx.beginPath();
    ctx.arc(cx, cy, size / 2 - 3, 0, Math.PI * 2);
    ctx.stroke();
  } else if (kind === 't') {
    ctx.strokeStyle = '#e2a300';
    ctx.beginPath();
    ctx.moveTo(cx, y + 3);
    ctx.lineTo(x + size - 2, y + size - 3);
    ctx.lineTo(x + 2, y + size - 3);
    ctx.closePath();
    ctx.stroke();
  } else {
    ctx.strokeStyle = '#e5484d';
    ctx.beginPath();
    ctx.moveTo(x + 4, y + 4);
    ctx.lineTo(x + size - 4, y + size - 4);
    ctx.moveTo(x + size - 4, y + 4);
    ctx.lineTo(x + 4, y + size - 4);
    ctx.stroke();
  }
}

function diffSheet(ctx) {
  paper(ctx);
  ctx.fillStyle = '#ee5f33';
  ctx.fillRect(4, 4, W - 8, 52);
  ctx.fillStyle = '#fff';
  rr(ctx, 18, 20, 130, 18, 5);
  ctx.fill();
  const kinds = ['o', 't', 'x', 't', 'o', 'x', 't'];
  kinds.forEach((k, r) => {
    const y = 72 + r * 38;
    ctx.fillStyle = r % 2 ? '#fdf3ee' : '#ffffff';
    ctx.fillRect(6, y - 5, W - 12, 38);
    markRow(ctx, 16, y, k, 28);
    bars(ctx, 58, y + 7, [70 + ((r * 23) % 40), 54], 14, '#9aa2bd');
  });
}

function chip(kind) {
  return (ctx) => {
    const bg = { o: '#e3f6ea', t: '#fff3cf', x: '#fde3e3' }[kind];
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, W, H);
    ctx.strokeStyle = 'rgba(30,40,80,0.2)';
    ctx.lineWidth = 6;
    ctx.strokeRect(3, 3, W - 6, H - 6);
    ctx.save();
    ctx.translate(W / 2 - 70, 60);
    ctx.scale(5, 5);
    markRow(ctx, 0, 0, kind, 28);
    ctx.restore();
    bars(ctx, 40, 250, [176], 22, 'rgba(30,40,80,0.25)');
    bars(ctx, 40, 290, [120], 22, 'rgba(30,40,80,0.18)');
  };
}

function needSheet(ctx) {
  paper(ctx);
  ctx.fillStyle = '#262a4f';
  ctx.fillRect(4, 4, W - 8, 52);
  ctx.fillStyle = '#ffd84a';
  rr(ctx, 18, 19, 96, 20, 5);
  ctx.fill();
  for (let r = 0; r < 8; r++) {
    const y = 74 + r * 33;
    ctx.strokeStyle = '#9aa2bd';
    ctx.lineWidth = 3;
    ctx.strokeRect(18, y, 20, 20);
    bars(ctx, 52, y + 4, [84 + ((r * 29) % 50), 44], 13, '#8e98b6');
  }
}

const FRUIT = ['#e5484d', '#f28c28', '#2eaa6a', '#7a5cff', '#e2b007', '#2f6fed', '#d6457f', '#19a8a0', '#8a5a2b'];

function flyerSheet(head, cols, rows, outline) {
  return (ctx) => {
    paper(ctx, '#fff3bf');
    ctx.fillStyle = head;
    ctx.fillRect(4, 4, W - 8, 62);
    ctx.fillStyle = '#fff';
    ctx.font = `900 40px ${FONT}`;
    ctx.textBaseline = 'middle';
    ctx.fillText('特売', 18, 37);
    ctx.fillStyle = '#ffd84a';
    rr(ctx, 124, 20, 112, 30, 15);
    ctx.fill();
    const gx = 12;
    const gy = 76;
    const cw = (W - gx * 2 - (cols - 1) * 8) / cols;
    const ch = (H - gy - 12 - (rows - 1) * 8) / rows;
    let i = 0;
    for (let r = 0; r < rows; r++) {
      for (let c = 0; c < cols; c++) {
        const x = gx + c * (cw + 8);
        const y = gy + r * (ch + 8);
        ctx.fillStyle = '#ffffff';
        rr(ctx, x, y, cw, ch, 8);
        ctx.fill();
        ctx.fillStyle = FRUIT[(i * 2 + cols) % FRUIT.length];
        ctx.beginPath();
        ctx.arc(x + cw / 2, y + ch * 0.36, Math.min(cw, ch) * 0.24, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = '#c9cfdf';
        rr(ctx, x + cw * 0.14, y + ch * 0.64, cw * 0.72, 7, 3);
        ctx.fill();
        ctx.fillStyle = '#e5484d';
        rr(ctx, x + cw * 0.22, y + ch * 0.76, cw * 0.56, ch * 0.16, 4);
        ctx.fill();
        if (outline) {
          ctx.strokeStyle = '#2f6fed';
          ctx.lineWidth = 5;
          ctx.setLineDash([12, 7]);
          rr(ctx, x - 2, y - 2, cw + 4, ch + 4, 9);
          ctx.stroke();
          ctx.setLineDash([]);
          ctx.fillStyle = '#2f6fed';
          ctx.beginPath();
          ctx.arc(x + 4, y + 4, 9, 0, Math.PI * 2);
          ctx.fill();
        }
        i++;
      }
    }
  };
}

function rowsSheet(marks) {
  return (ctx) => {
    paper(ctx);
    ctx.fillStyle = '#eef1f8';
    ctx.fillRect(4, 4, W - 8, 44);
    bars(ctx, 18, 18, [120], 14, '#8e98b6');
    marks.forEach((m, r) => {
      const y = 62 + r * 40;
      const col = { v: '#2eaa6a', q: '#e2b007', x: '#e5484d', m: '#f28c28' }[m];
      ctx.fillStyle = { v: '#f1faf5', q: '#fff7dc', x: '#fdecec', m: '#fff1e2' }[m];
      ctx.fillRect(6, y - 4, W - 12, 38);
      ctx.fillStyle = col;
      ctx.beginPath();
      ctx.arc(32, y + 15, 15, 0, Math.PI * 2);
      ctx.fill();
      ctx.strokeStyle = '#fff';
      ctx.fillStyle = '#fff';
      ctx.lineWidth = 4.5;
      ctx.lineCap = 'round';
      ctx.lineJoin = 'round';
      ctx.beginPath();
      if (m === 'v') {
        ctx.moveTo(24, y + 15);
        ctx.lineTo(30, y + 21);
        ctx.lineTo(40, y + 9);
        ctx.stroke();
      } else if (m === 'q') {
        ctx.font = `900 24px ${FONT}`;
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText('?', 32, y + 16);
        ctx.textAlign = 'left';
      } else if (m === 'x') {
        ctx.moveTo(25, y + 8);
        ctx.lineTo(39, y + 22);
        ctx.moveTo(39, y + 8);
        ctx.lineTo(25, y + 22);
        ctx.stroke();
      } else {
        ctx.moveTo(32, y + 6);
        ctx.lineTo(32, y + 17);
        ctx.stroke();
        ctx.beginPath();
        ctx.arc(32, y + 23, 2.6, 0, Math.PI * 2);
        ctx.fill();
      }
      bars(ctx, 60, y + 8, [78 + ((r * 31) % 44), 46], 14, '#9aa2bd');
    });
  };
}

function editionSheet(color) {
  return (ctx) => {
    paper(ctx);
    ctx.fillStyle = color;
    ctx.fillRect(4, 4, W - 8, 70);
    ctx.fillStyle = 'rgba(255,255,255,0.9)';
    rr(ctx, 18, 26, 120, 22, 6);
    ctx.fill();
    for (let r = 0; r < 7; r++) {
      const y = 92 + r * 35;
      bars(ctx, 18, y, [34, 96 + ((r * 19) % 50), 40], 14, '#aab1c8');
    }
  };
}

function excelSheet(ctx) {
  paper(ctx);
  ctx.fillStyle = '#1d9d5c';
  ctx.fillRect(4, 4, W - 8, 48);
  ctx.fillStyle = '#fff';
  ctx.font = `900 30px ${FONT}`;
  ctx.textBaseline = 'middle';
  ctx.fillText('X', 16, 29);
  rr(ctx, 50, 20, 110, 16, 5);
  ctx.fill();
  const tint = ['#e2efda', '#ffffff', '#fff2cc', '#e2efda', '#ffffff', '#fff2cc', '#f2f2f2', '#f2f2f2'];
  tint.forEach((t, r) => {
    const y = 60 + r * 35;
    ctx.fillStyle = t;
    ctx.fillRect(6, y, W - 12, 33);
    ctx.strokeStyle = '#c9d2c9';
    ctx.lineWidth = 2;
    ctx.strokeRect(6, y, W - 12, 33);
    [56, 150, 200].forEach((x) => {
      ctx.beginPath();
      ctx.moveTo(x, y);
      ctx.lineTo(x, y + 33);
      ctx.stroke();
    });
    bars(ctx, 66, y + 10, [60 + ((r * 13) % 18)], 12, '#8e98b6');
  });
}

function cropTex(ctx) {
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, W, H);
  ctx.fillStyle = '#f28c28';
  ctx.beginPath();
  ctx.arc(W / 2, 120, 70, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = '#c9cfdf';
  rr(ctx, 40, 216, 176, 18, 6);
  ctx.fill();
  ctx.fillStyle = '#e5484d';
  rr(ctx, 56, 252, 144, 56, 10);
  ctx.fill();
  ctx.strokeStyle = '#e5484d';
  ctx.lineWidth = 12;
  ctx.strokeRect(6, 6, W - 12, H - 12);
  ctx.beginPath();
  ctx.ellipse(W / 2, 280, 104, 50, 0, 0, Math.PI * 2);
  ctx.lineWidth = 8;
  ctx.stroke();
}

function xlsxIcon(ctx) {
  ctx.fillStyle = '#1d9d5c';
  ctx.fillRect(0, 0, W, H);
  ctx.fillStyle = 'rgba(255,255,255,0.16)';
  ctx.fillRect(0, 0, W, 92);
  ctx.fillStyle = '#fff';
  ctx.font = `900 190px ${FONT}`;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText('X', W / 2, 190);
  ctx.font = `800 40px ${FONT}`;
  ctx.fillText('Excel', W / 2, 48);
}

const DRAW = {
  list: listSheet('#2f6fed'),
  list2: listSheet('#5a86e8'),
  listO: listSheet('#ee5f33'),
  diff: diffSheet,
  chipO: chip('o'),
  chipT: chip('t'),
  chipX: chip('x'),
  need: needSheet,
  flyer: flyerSheet('#e5484d', 2, 3, false),
  flyerB: flyerSheet('#2f6fed', 3, 3, false),
  cells: flyerSheet('#e5484d', 2, 3, true),
  rowsQ: rowsSheet(['v', 'q', 'v', 'm', 'q', 'v', 'q']),
  rowsOK: rowsSheet(['v', 'v', 'v', 'm', 'x', 'v', 'v']),
  edA: editionSheet('#4a7dff'),
  edB: editionSheet('#19a8a0'),
  edC: editionSheet('#9a63e6'),
  xl: excelSheet,
  crop: cropTex,
  xlsx: xlsxIcon,
};

const cache = {};
export function tex(key) {
  if (!cache[key]) cache[key] = canvasTex(W, H, DRAW[key]);
  return cache[key];
}

export const EDITION_COLORS = ['#4a7dff', '#19a8a0', '#9a63e6'];

// Màn hình Marker ở trạm trung tâm
export function hubScreenTex(sysColors) {
  return canvasTex(1024, 600, (ctx, w, h) => {
    ctx.fillStyle = '#f5f6fb';
    ctx.fillRect(0, 0, w, h);
    // sidebar
    ctx.fillStyle = '#23264a';
    ctx.fillRect(0, 0, 270, h);
    ctx.fillStyle = '#ffd84a';
    rr(ctx, 26, 34, 214, 66, 10);
    ctx.fill();
    ctx.fillStyle = '#23264a';
    ctx.font = `italic 900 52px ${FONT}`;
    ctx.textBaseline = 'middle';
    ctx.fillText('Marker', 40, 69);
    sysColors.forEach((c, i) => {
      const y = 150 + i * 84;
      ctx.fillStyle = i === 0 ? 'rgba(255,255,255,0.14)' : 'rgba(255,255,255,0.05)';
      rr(ctx, 20, y, 230, 66, 14);
      ctx.fill();
      ctx.fillStyle = c;
      rr(ctx, 34, y + 14, 38, 38, 11);
      ctx.fill();
      ctx.fillStyle = '#fff';
      ctx.font = `800 26px ${FONT}`;
      ctx.textAlign = 'center';
      ctx.fillText(String(i + 1), 53, y + 34);
      ctx.textAlign = 'left';
      ctx.fillStyle = 'rgba(255,255,255,0.75)';
      rr(ctx, 86, y + 18, 136, 12, 6);
      ctx.fill();
      ctx.fillStyle = 'rgba(255,255,255,0.35)';
      rr(ctx, 86, y + 38, 96, 10, 5);
      ctx.fill();
    });
    // chat: user bubble with attached files
    ctx.fillStyle = '#3b4285';
    rr(ctx, 560, 44, 420, 150, 26);
    ctx.fill();
    ['PDF', 'PDF', 'PDF'].forEach((tx, i) => {
      const x = 584 + i * 126;
      ctx.fillStyle = '#fff';
      rr(ctx, x, 66, 112, 62, 12);
      ctx.fill();
      ctx.fillStyle = '#e5484d';
      rr(ctx, x + 10, 78, 44, 38, 8);
      ctx.fill();
      ctx.fillStyle = '#fff';
      ctx.font = `800 16px ${FONT}`;
      ctx.fillText(tx, x + 16, 98);
      ctx.fillStyle = '#c3c9da';
      rr(ctx, x + 62, 86, 40, 9, 4);
      ctx.fill();
      rr(ctx, x + 62, 102, 28, 9, 4);
      ctx.fill();
    });
    ctx.fillStyle = 'rgba(255,255,255,0.8)';
    rr(ctx, 584, 148, 250, 14, 7);
    ctx.fill();
    // assistant bubble
    ctx.fillStyle = '#ffffff';
    rr(ctx, 310, 226, 500, 220, 26);
    ctx.fill();
    ctx.strokeStyle = 'rgba(30,40,80,0.1)';
    ctx.lineWidth = 2;
    ctx.stroke();
    ctx.fillStyle = '#7a5cff';
    ctx.beginPath();
    ctx.arc(352, 268, 20, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = '#c3c9da';
    rr(ctx, 386, 258, 300, 14, 7);
    ctx.fill();
    const cols = ['#f28c28', '#e2b007', '#7d89a6', '#e5484d', '#2eaa6a'];
    const len = [90, 140, 50, 70, 330];
    cols.forEach((c, i) => {
      const y = 306 + i * 26;
      ctx.fillStyle = c;
      ctx.beginPath();
      ctx.arc(346, y + 8, 9, 0, Math.PI * 2);
      ctx.fill();
      rr(ctx, 368, y, len[i], 16, 8);
      ctx.fill();
    });
    // composer
    ctx.fillStyle = '#fff';
    rr(ctx, 310, 492, 670, 76, 38);
    ctx.fill();
    ctx.strokeStyle = 'rgba(30,40,80,0.16)';
    ctx.lineWidth = 3;
    ctx.stroke();
    ctx.fillStyle = '#e4e8f2';
    ctx.beginPath();
    ctx.arc(352, 530, 22, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = '#c3c9da';
    rr(ctx, 392, 522, 300, 16, 8);
    ctx.fill();
    ctx.fillStyle = '#ffd84a';
    ctx.beginPath();
    ctx.arc(938, 530, 26, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = '#23264a';
    ctx.beginPath();
    ctx.moveTo(928, 530);
    ctx.lineTo(948, 530);
    ctx.moveTo(940, 521);
    ctx.lineTo(949, 530);
    ctx.lineTo(940, 539);
    ctx.strokeStyle = '#23264a';
    ctx.lineWidth = 5;
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    ctx.stroke();
  });
}

export function beltTex() {
  const t = canvasTex(64, 64, (ctx) => {
    ctx.fillStyle = '#2c3150';
    ctx.fillRect(0, 0, 64, 64);
    ctx.strokeStyle = '#4a5078';
    ctx.lineWidth = 6;
    ctx.lineJoin = 'round';
    ctx.beginPath();
    ctx.moveTo(18, 10);
    ctx.lineTo(40, 32);
    ctx.lineTo(18, 54);
    ctx.stroke();
  });
  t.wrapS = THREE.RepeatWrapping;
  t.wrapT = THREE.RepeatWrapping;
  return t;
}

export function skyTex() {
  return canvasTex(8, 512, (ctx, w, h) => {
    const g = ctx.createLinearGradient(0, 0, 0, h);
    g.addColorStop(0, '#d5e2fa');
    g.addColorStop(0.55, '#e9eef8');
    g.addColorStop(1, '#f5f1ea');
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, w, h);
  });
}
