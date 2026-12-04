// Chặn dạng lệnh treo Git Bash: vòng lặp / nhóm lệnh dẫn sang `| head` (job 1031 treo ~11 phút ngày 2026-10-06).
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { pipeHeadHang } from '../src/jobs.mjs';

test('chặn vòng lặp / nhóm lệnh bash dẫn sang head', () => {
  const hang = [
    // Đúng lệnh đã treo.
    `cd "/c/Users/Admin/OneDrive/Desktop/チラシ点検結果/"; for d in 1031号_AB面_毎日来店型版_2026100*; do echo "== $d"; ls "$d"; ls "$d/レポート"; done 2>/dev/null | head -60`,
    'for f in *.md; do cat "$f"; done | head',
    'while read l; do echo "$l"; done < list.txt 2>&1 | head -5',
    '{ ls a; ls b; } | head -20',
    'if true; then ls; fi | head',
  ];
  for (const cmd of hang) assert.ok(pipeHeadHang(cmd), cmd);
});

test('không chặn lệnh ngoài đơn lẻ dẫn sang head (job vẫn dùng)', () => {
  const ok = [
    "sed -n '/^## Manifest/,$p' /tmp/run1.out | head -400",
    'grep -n foo file.txt | head',
    "awk '{print $1}' data.txt | head -3",
    'for d in a b; do ls "$d"; done > /tmp/x.txt; head -60 /tmp/x.txt',
    'ls $(pwd) | head',
    'cat ${F} | head',
    'echo done | head',
  ];
  for (const cmd of ok) assert.ok(!pipeHeadHang(cmd), cmd);
});
