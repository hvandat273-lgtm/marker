// Hook của Antigravity CLI (agy) cho các lượt chạy bằng Gemini (người dùng chốt 2026-10-07). agy gọi file này
// (qua agy-hook.cmd, khai báo trong `<gốc dự án>/.agents/hooks.json`) với đối số là sự kiện: `invocation`
// (PreInvocation), `pre` (PreToolUse), `post` (PostToolUse); JSON của lượt gọi vào stdin. File chỉ chuyển JSON đó
// về server Marker (localhost, kèm token bí mật của tiến trình server) để server áp đúng các luật như với Claude:
// chặn dữ liệu của người khác và xếp hàng lệnh flyer-check.exe toàn máy. Câu trả lời của server in ra stdout.
//
// - Không có biến MARKER_AGY_*: không phải job của Marker (người dùng mở agy / Antigravity thủ công trong thư mục
//   dự án) → không ý kiến (`{}`), agy làm như bình thường.
// - Là job của Marker mà không liên lạc được server: chặn lệnh (pre), không bao giờ cho qua mù.
// - agy coi hook in rỗng là "cho qua" → luôn in một JSON rõ ràng.
const event = process.argv[2] ?? '';
const url = process.env.MARKER_AGY_HOOK_URL;
const token = process.env.MARKER_AGY_HOOK_TOKEN;
const conv = process.env.MARKER_AGY_HOOK_CONV;

let raw = '';
process.stdin.setEncoding('utf8');
process.stdin.on('data', (d) => (raw += d));
process.stdin.on('end', async () => {
  const pre = event === 'pre';
  const reply = (obj) => process.stdout.write(JSON.stringify(obj));
  const deny = (reason) => reply(pre ? { decision: 'deny', reason } : {});
  if (!url && !token && !conv) return reply({});
  if (!url || !token || !conv) return deny('Thiếu cấu hình hook của Marker.');
  let input = {};
  try {
    input = JSON.parse(raw || '{}');
  } catch {}
  try {
    const res = await fetch(url, {
      method: 'POST',
      headers: { 'content-type': 'application/json', 'x-marker-hook-token': token },
      body: JSON.stringify({ conv, event, input }),
    });
    if (!res.ok) return deny(`Server Marker từ chối hook (${res.status}).`);
    reply((await res.json()) ?? {});
  } catch (err) {
    deny(`Không liên lạc được server Marker: ${err?.message || err}`);
  }
});
