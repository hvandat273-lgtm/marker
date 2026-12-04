// Tên hội thoại hiển thị ở lịch sử.
// Lượt đầu có PDF tờ rơi (NNNN_A_..., NNNN_B_...) → tên là tên file tờ rơi bỏ ký hiệu mặt A/B,
// vd. 1024_A_日常型版_色校_キレイ.pdf + 1024_B_日常型版_色校_キレイ.pdf → 1024_日常型版_色校_キレイ.pdf.
// Tên tờ rơi không có ký hiệu mặt (NNNN_...pdf, vd. 1123_郊外小型版_再校01_2.pdf) → giữ nguyên tên file.
// List (NNNN号YO...pdf) không phải tờ rơi. Không có tờ rơi → giữ cách cũ (60 ký tự đầu của câu yêu cầu).

const FLYER = /^(\d+)_(?:[A-Z]_)?(.+\.pdf)$/i;

// 万代 (修正リスト, kind 'shusei', người dùng 2026-11-17): tờ rơi = PDF không phải 修正リスト (tên có ラフリスト / 修正リスト);
// bỏ ký hiệu mặt 表 / ウラ ở cuối tên (`_o` / `_u`, hoặc 表 / ウラ / 裏) rồi gộp, vd A_36w_AB_AA_o.pdf + A_36w_AB_AA_u.pdf
// → A_36w_AB_AA.pdf. Hai tờ rơi khác nhau nối bằng +.
const MANDAI_LIST = /ラフリスト|修正リスト/;
function mandaiFlyerName(name) {
  if (!/\.pdf$/i.test(name) || MANDAI_LIST.test(name)) return null;
  return name
    .replace(/[_-](?:o|u)(\.pdf)$/i, '$1')
    .replace(/[_-]?(?:表|ウラ|裏)(?=[_.-])/g, '')
    .replace(/__+/g, '_')
    .replace(/_(\.pdf)$/i, '$1');
}

export function legacyTitle(text, attachments = []) {
  return (text || attachments[0]?.name || 'Hội thoại mới').replace(/\s+/g, ' ').slice(0, 60);
}

export function autoTitle(text, attachments = [], kind = 'flyer') {
  const names = [];
  for (const a of attachments) {
    if (kind === 'shusei') {
      const n = mandaiFlyerName(a?.name ?? '');
      if (n && !names.includes(n)) names.push(n);
      continue;
    }
    const m = FLYER.exec(a?.name ?? '');
    if (m && !names.includes(`${m[1]}_${m[2]}`)) names.push(`${m[1]}_${m[2]}`);
  }
  return names.length ? names.join(' + ').slice(0, 100) : legacyTitle(text, attachments);
}

// Hội thoại cũ còn giữ tên tự đặt theo cách cũ (người dùng chưa đổi tên) → đổi sang tên mới. Tên tự đặt = 60 ký tự
// đầu câu yêu cầu (cách cũ), hoặc tên chức năng đã chọn (「Chọn chức năng」 khi lượt đầu không có tờ rơi nhận ra được).
export function upgradeTitle(conv) {
  const first = conv.messages?.find((m) => m.role === 'user');
  if (!first) return false;
  const auto = conv.title === legacyTitle(first.text, first.attachments) || (first.feature?.label && conv.title === first.feature.label);
  if (!auto) return false;
  const next = autoTitle(String(first.text ?? '').trim() || first.feature?.label || '', first.attachments, conv.kind);
  if (next === conv.title) return false;
  conv.title = next;
  return true;
}
