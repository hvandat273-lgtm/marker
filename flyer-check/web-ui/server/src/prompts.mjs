// Danh sách prompt nghiệp vụ có sẵn: mọi file PROMPT-*.md trong thư mục flyer-check (bản repo)
// hoặc thư mục prompts\ (bản client), và trong `config.promptDirs` (hệ riêng dùng chung web).
// Nhãn và câu lệnh mẫu lấy từ config.json nếu có khai báo; `screen` của preset chọn màn hình chat
// hiện prompt ('flyer' mặc định, 'shusei' = màn hình 修正リストチェック).
import fs from 'node:fs';
import path from 'node:path';
import { config, extraPromptDirs, paths } from './paths.mjs';

const JA = /[぀-ヿ一-鿿]/;

function readTitle(file) {
  try {
    const head = fs.readFileSync(file, 'utf8').slice(0, 4000);
    const m = head.match(/^#\s+(.+)$/m);
    return m ? m[1].trim() : null;
  } catch {
    return null;
  }
}

function readPairs() {
  let pairs = {};
  for (const p of [path.join(paths.projectRoot, 'rust', 'flyer-check', 'packaging', 'prompt-pairs.json'), path.join(paths.projectRoot, 'prompt-pairs.json')]) {
    try {
      pairs = JSON.parse(fs.readFileSync(p, 'utf8'));
      break;
    } catch {}
  }
  // Cặp vi → ja của prompt trong `config.promptDirs` (hệ riêng không ghi vào prompt-pairs.json của flyer-check).
  pairs = { ...pairs, ...(config.promptPairs ?? {}) };
  const map = {};
  for (const [vi, ja] of Object.entries(pairs)) {
    map[vi] = ja;
    map[ja] = vi;
  }
  return map;
}

// Ngôn ngữ của câu yêu cầu (chỉ để viết ghi chú kèm theo cùng ngôn ngữ, KHÔNG quy định ngôn ngữ
// báo cáo): theo file prompt được nhắc tới, không có thì theo chữ trong câu; không rõ → null.
export function textLanguage(text) {
  const s = String(text);
  const mentioned = listPrompts()
    .map((p) => ({ p, at: s.indexOf(p.file) }))
    .filter((x) => x.at >= 0)
    .sort((a, b) => a.at - b.at);
  if (mentioned.length) return mentioned[0].p.lang;
  const ja = (s.match(/[぀-ヿ一-鿿]/g) ?? []).length;
  const latin = (s.match(/[A-Za-zÀ-ỹ]/g) ?? []).length;
  if (ja > 0 && ja >= latin) return 'ja';
  if (latin > 0 && ja === 0) return 'vi';
  return null;
}

export function listPrompts() {
  const pairs = readPairs();
  const out = [];
  for (const dir of [paths.projectRoot, path.join(paths.projectRoot, 'prompts'), ...extraPromptDirs]) {
    let names = [];
    try {
      names = fs.readdirSync(dir).filter((n) => /^PROMPT-.*\.md$/i.test(n));
    } catch {}
    for (const name of names) {
      if (out.some((p) => p.file === name)) continue;
      const full = path.join(dir, name);
      // Ngoài thư mục flyer-check (promptDirs) thì dùng đường dẫn tuyệt đối cho `@…`.
      const inside = path.resolve(full).toLowerCase().startsWith(path.resolve(paths.projectRoot).toLowerCase() + path.sep);
      const rel = (inside ? path.relative(paths.projectRoot, full) : path.resolve(full)).split(path.sep).join('/');
      const lang = JA.test(name) ? 'ja' : 'vi';
      const preset = config.presets?.find((p) => p.file === name);
      const title = readTitle(full);
      const text = (preset?.text ?? (lang === 'ja' ? '@{file} に従って実行してください' : 'thực hiện theo @{file}')).replaceAll('{file}', rel);
      out.push({ file: name, rel, lang, title, label: preset?.label ?? title ?? name, text, pair: pairs[name] ?? null, screen: preset?.screen ?? 'flyer', order: preset ? config.presets.indexOf(preset) : 999 });
    }
  }
  return out.sort((a, b) => a.order - b.order || a.file.localeCompare(b.file));
}
