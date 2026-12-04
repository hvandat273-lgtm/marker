// Lưu kết quả kiểm tra vào project theo kỳ: hội thoại chưa thuộc project nào mà có thư mục kết quả
// thì được gắn vào project "<kỳ>号" (tạo nếu chưa có) và thư mục kết quả được chép vào project.
// Màn hình 修正リストチェック (kind 'shusei', người dùng 2026-11-13: có project như hệ kiểm tờ rơi): project
// "<折込>折込" riêng của màn hình đó, theo 折込 trong tên thư mục kết quả shusei-check.
import { config } from './paths.mjs';
import { addReportsFromOutputs, issueOf, issueProject, orikomiOf } from './projects.mjs';
import { getConversation, listConversations, saveConversation } from './store.mjs';

// Trả về projectId đã gắn (hoặc null). Không đổi project mà người dùng đã chọn.
export function autoAssignProject(conv, outputs) {
  if (!outputs?.length) return conv.projectId ?? null;
  if (!conv.projectId && config.autoProject !== false) {
    const kind = conv.kind === 'shusei' ? 'shusei' : 'flyer';
    const issue = outputs.map((o) => (kind === 'shusei' ? orikomiOf(o.name) : issueOf(o.name))).find(Boolean);
    if (issue) conv.projectId = issueProject(issue, conv.ownerId ?? null, kind).id;
  }
  if (conv.projectId) addReportsFromOutputs(conv.projectId, conv.id, outputs);
  return conv.projectId ?? null;
}

// Chạy một lần khi khởi động: đưa các lần kiểm tra cũ (chưa thuộc project) vào project theo kỳ.
export function backfillProjects() {
  if (config.autoProject === false) return 0;
  let n = 0;
  for (const c of listConversations()) {
    if (c.projectId) continue;
    const conv = getConversation(c.id);
    const outputs = conv.messages.flatMap((m) => m.outputs ?? []);
    if (!outputs.length) continue;
    try {
      if (autoAssignProject(conv, outputs)) {
        saveConversation(conv);
        n++;
      }
    } catch (err) {
      console.error('Không gắn được project cho hội thoại', c.id, err?.message || err);
    }
  }
  return n;
}
