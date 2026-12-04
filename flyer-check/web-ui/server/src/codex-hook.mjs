// Hook của Codex CLI (PreToolUse / PostToolUse) cho các lượt chạy bằng GPT (người dùng chốt 2026-10-06).
// Codex gọi file này như một lệnh ngoài, JSON của lượt gọi tool đi vào stdin. File chỉ chuyển JSON đó về
// server Marker (localhost, kèm token bí mật của tiến trình server) để server áp đúng các luật như với Claude:
// chặn dữ liệu của người khác và xếp hàng lệnh flyer-check.exe toàn máy. Câu trả lời của server in ra stdout
// đúng định dạng hook của Codex. Không liên lạc được server: chặn lệnh (PreToolUse), không bao giờ cho qua mù.
const url = process.env.MARKER_HOOK_URL;
const token = process.env.MARKER_HOOK_TOKEN;
const conv = process.env.MARKER_HOOK_CONV;

let raw = '';
process.stdin.setEncoding('utf8');
process.stdin.on('data', (d) => (raw += d));
process.stdin.on('end', async () => {
  let input = {};
  try {
    input = JSON.parse(raw || '{}');
  } catch {}
  const pre = input.hook_event_name === 'PreToolUse';
  const deny = (reason) => {
    if (pre) process.stdout.write(JSON.stringify({ hookSpecificOutput: { hookEventName: 'PreToolUse', permissionDecision: 'deny', permissionDecisionReason: reason } }));
  };
  if (!url || !token || !conv) return deny('Thiếu cấu hình hook của Marker.');
  try {
    const res = await fetch(url, {
      method: 'POST',
      headers: { 'content-type': 'application/json', 'x-marker-hook-token': token },
      body: JSON.stringify({ conv, input }),
    });
    if (!res.ok) return deny(`Server Marker từ chối hook (${res.status}).`);
    const out = await res.json();
    if (out && Object.keys(out).length) process.stdout.write(JSON.stringify(out));
  } catch (err) {
    deny(`Không liên lạc được server Marker: ${err?.message || err}`);
  }
});
