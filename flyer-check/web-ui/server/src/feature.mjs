// 「Chọn chức năng」 (người dùng 2026-11-13): khách hàng chỉ thấy tên chức năng, không thấy file prompt hay câu
// `@…/PROMPT-….md` gửi cho AI. Client gửi `feature` (tên file prompt làm mã) kèm câu tự gõ; server ghép câu lệnh
// thật lúc chạy. Tin nhắn lưu `feature: { file, label }` và chỉ câu người dùng tự gõ.
import { autoTitle, legacyTitle } from './conv-title.mjs';
import { listPrompts } from './prompts.mjs';

// Danh sách chức năng cho client: không có đường dẫn (`rel`) hay câu lệnh (`text`).
export function publicPrompts() {
  return listPrompts().map(({ file, lang, label, screen, order }) => ({ file, lang, label, screen, order }));
}

// Chức năng theo mã (tên file prompt), kèm câu lệnh thật; không có → null.
export function findFeature(file) {
  if (typeof file !== 'string' || !file) return null;
  return listPrompts().find((p) => p.file === file) ?? null;
}

// Câu gửi cho AI: câu lệnh của chức năng, rồi câu người dùng tự gõ (như lúc chèn câu lệnh vào ô gõ trước đây).
export function featurePrompt(feature, text) {
  const own = String(text ?? '').trim();
  if (!feature) return String(text ?? '');
  return own ? `${feature.text}\n${own}` : feature.text;
}

// Nhắc tới file prompt trong câu: `@PROMPT-x.md`, `@prompts/PROMPT-x.md`, `@D:/…/PROMPT-x.md`.
const MENTION = /@(?:[^\s@]*[\\/])?(PROMPT-[^\s@\\/]+?\.md)/gi;
// Mẩu đường dẫn còn sót trong tiêu đề bị cắt 60 ký tự (vd `@D:/shusei-check/prompts/PROMPT-shu`).
const PATHISH = /@(?:[^\s@]*[\\/:][^\s@]*|PROMPT[^\s@]*)/gi;
const tidy = (s) => s.replace(/[ \t]+/g, ' ').replace(/ *\n */g, '\n').trim();

// Hội thoại cũ (trước khi có 「Chọn chức năng」): câu người dùng còn chứa câu lệnh `@…PROMPT-….md`. Chỉ đổi trong bộ
// nhớ khi đọc: tách thành `feature` + phần tự gõ, tiêu đề tự đặt lấy lại theo phần còn lại. Trả về true nếu có đổi.
export function hidePromptMentions(conv) {
  let changed = false;
  let prompts = null;
  const firstUser = conv.messages?.find((m) => m.role === 'user');
  const firstBefore = firstUser ? { text: firstUser.text, attachments: firstUser.attachments } : null;
  for (const m of conv.messages ?? []) {
    if (m.role !== 'user' || m.feature || typeof m.text !== 'string' || !/@[^\s@]*PROMPT-/i.test(m.text)) continue;
    prompts ??= listPrompts().sort((a, b) => b.text.length - a.text.length);
    let text = m.text;
    let feature = null;
    // Câu lệnh mẫu nguyên vẹn (preset) → bỏ cả câu; không thì chỉ bỏ phần `@đường dẫn`.
    const whole = prompts.find((p) => text.includes(p.text));
    if (whole) {
      feature = { file: whole.file, label: whole.label };
      text = text.replace(whole.text, '');
    }
    text = text.replace(MENTION, (_all, file) => {
      if (!feature) {
        const p = prompts.find((x) => x.file.toLowerCase() === file.toLowerCase());
        feature = { file: p?.file ?? file, label: p?.label ?? file.replace(/^PROMPT-|\.md$/gi, '') };
      }
      return '';
    });
    m.text = tidy(text);
    if (feature) m.feature = feature;
    changed = true;
  }
  if (changed && firstUser && firstBefore) {
    const label = firstUser.feature?.label ?? '';
    if (conv.title === legacyTitle(firstBefore.text, firstBefore.attachments) || conv.title === autoTitle(firstBefore.text, firstBefore.attachments, conv.kind)) {
      conv.title = autoTitle(firstUser.text || label, firstUser.attachments, conv.kind);
    }
  }
  if (typeof conv.title === 'string' && new RegExp(PATHISH.source, 'i').test(conv.title)) {
    conv.title = tidy(conv.title.replace(PATHISH, '')) || firstUser?.feature?.label || conv.title;
    changed = true;
  }
  return changed;
}
