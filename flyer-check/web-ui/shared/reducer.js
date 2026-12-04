// Áp một sự kiện stream vào danh sách message của hội thoại.
// Dùng chung cho server (lưu hội thoại) và client (render live) để hai bên luôn khớp nhau.

export function lastAssistant(messages) {
  for (let i = messages.length - 1; i >= 0; i--) {
    if (messages[i].role === 'assistant') return messages[i];
  }
  return null;
}

export function applyEvent(conv, ev) {
  const msgs = conv.messages;
  const a = lastAssistant(msgs);
  switch (ev.type) {
    case 'message_add':
      msgs.push(ev.message);
      break;
    case 'meta':
      if (ev.title !== undefined) conv.title = ev.title;
      if (ev.sessionId !== undefined) conv.sessionId = ev.sessionId;
      if (ev.projectId !== undefined) conv.projectId = ev.projectId;
      break;
    case 'status':
      if (a) {
        a.status = ev.status;
        // Lý do còn chờ lượt (chế độ nhiều người dùng): 'own' = tài khoản đang chạy job khác; 'full' = máy đủ job.
        a.wait = ev.status === 'queued' && ev.wait ? { reason: ev.wait, running: ev.running, limit: ev.limit } : undefined;
      }
      break;
    case 'exe':
      // Chờ / đang chạy flyer-check.exe (các job dùng chung store nên exe xếp hàng toàn máy).
      if (a) a.exe = ev.state === 'wait' ? { ahead: ev.ahead } : ev.state === 'run' ? { running: true } : undefined;
      break;
    case 'text_block':
      // Mỗi khối text mới của Claude là một đoạn riêng, không nối vào đoạn trước.
      if (a && a.blocks[a.blocks.length - 1]?.text !== '') a.blocks.push({ type: 'text', text: '' });
      break;
    case 'text': {
      if (!a) break;
      const last = a.blocks[a.blocks.length - 1];
      if (last && last.type === 'text') last.text += ev.delta;
      else a.blocks.push({ type: 'text', text: ev.delta });
      break;
    }
    case 'tool_start':
      if (a) a.blocks.push({ type: 'tool', id: ev.id, name: ev.name, input: ev.input, status: 'running' });
      break;
    case 'tool_result': {
      const t = a?.blocks.find((b) => b.type === 'tool' && b.id === ev.id);
      if (t) {
        t.result = ev.text;
        t.status = ev.isError ? 'error' : 'done';
      }
      break;
    }
    case 'outputs':
      if (a) a.outputs = ev.outputs;
      break;
    case 'done':
      if (a) {
        a.status = ev.status;
        a.wait = undefined;
        a.exe = undefined;
        a.costUsd = ev.costUsd;
        a.durationMs = ev.durationMs;
        if (ev.error) a.error = ev.error;
        for (const b of a.blocks) if (b.type === 'tool' && b.status === 'running') b.status = 'stopped';
      }
      break;
  }
  return conv;
}
