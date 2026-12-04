// Danh sách model cho giao diện: model khai báo trong config.json, mỗi model kèm các mức effort
// (config.efforts) mà Claude CLI báo là model đó hỗ trợ. Hỏi CLI một lần rồi nhớ kết quả.
import { query } from '@anthropic-ai/claude-agent-sdk';
import { claudePath, config } from './paths.mjs';
import { codexPath } from './codex-runner.mjs';
import { agyPath } from './agy-runner.mjs';

let cached = null;

async function probeCli() {
  // Không gửi prompt nào: chỉ khởi động CLI để đọc danh sách model rồi đóng.
  const idle = (async function* () {
    await new Promise(() => {});
  })();
  const q = query({ prompt: idle, options: { pathToClaudeCodeExecutable: claudePath, settingSources: ['user'] } });
  try {
    return await Promise.race([q.supportedModels(), new Promise((_, reject) => setTimeout(() => reject(new Error('timeout')), 20000))]);
  } finally {
    q.close();
  }
}

export function getModels() {
  if (!cached) {
    cached = probeCli()
      .then((cli) => build(cli))
      .catch((err) => {
        console.error('Không hỏi được danh sách model từ Claude CLI:', err?.message || err);
        cached = null; // lần sau thử lại
        return build(null);
      });
  }
  return cached;
}

function build(cli) {
  const wanted = config.efforts ?? ['medium', 'high', 'xhigh'];
  return config.models.map((m) => {
    // Model GPT chạy qua Codex CLI (codex-runner.mjs), không có trong danh sách của Claude CLI.
    if (m.provider === 'codex') {
      const efforts = (m.efforts ?? wanted).filter((e) => wanted.includes(e));
      const defaultEffort = efforts.includes(config.defaultEffort) ? config.defaultEffort : efforts[efforts.length - 1] ?? null;
      return { ...m, efforts, defaultEffort, available: !!codexPath() };
    }
    // Model Gemini chạy qua Antigravity CLI (agy-runner.mjs): mức suy nghĩ nằm sẵn trong tên model
    // (vd gemini-3.8-flash-high) nên không có lựa chọn effort.
    if (m.provider === 'agy') return { ...m, efforts: [], defaultEffort: null, available: !!agyPath() };
    const info = cli?.find((x) => x.value === m.id || x.resolvedModel === m.id);
    const efforts = cli ? (info?.supportedEffortLevels ?? []).filter((e) => wanted.includes(e)) : wanted;
    const defaultEffort = efforts.includes(config.defaultEffort) ? config.defaultEffort : efforts[efforts.length - 1] ?? null;
    return { ...m, efforts, defaultEffort, available: cli ? !!info : true };
  });
}
