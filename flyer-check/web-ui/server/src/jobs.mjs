// Lập lịch job theo tài khoản và khoá flyer-check.exe toàn máy (PLAN-web-ui-job-theo-tai-khoan.md).
// - Mỗi chủ (tài khoản) chạy tối đa 1 job; toàn máy tối đa maxParallel job; chọn theo thứ tự gửi.
// - Store `.flyer-check/store` dùng chung (chưa chia theo tài khoản) nên mọi lệnh flyer-check.exe xếp hàng
//   toàn máy: hai exe chạy chồng có thể làm hỏng catalog, trùng thư mục kết quả `_NN`, hoặc báo "đang ingest".

// maxParallel: hàm trả số job tối đa (đọc lúc chạy). Trả về { enqueue, stats }.
export function createScheduler(maxParallel = () => 1) {
  const waiting = []; // { owner, start, onWait, reason }
  const busyOwners = new Set();
  let running = 0;
  const limit = () => Math.max(1, Number(maxParallel()) || 1);

  function pump() {
    for (let i = 0; i < waiting.length && running < limit();) {
      const job = waiting[i];
      if (busyOwners.has(job.owner)) {
        i++;
        continue;
      }
      waiting.splice(i, 1);
      running++;
      busyOwners.add(job.owner);
      Promise.resolve()
        .then(job.start)
        .catch(() => {})
        .finally(() => {
          running--;
          busyOwners.delete(job.owner);
          pump();
        });
    }
    // Báo lý do còn chờ: 'own' = tài khoản này đang có job khác; 'full' = toàn máy đã đủ job.
    for (const job of waiting) {
      const reason = busyOwners.has(job.owner) ? 'own' : 'full';
      if (reason !== job.reason) {
        job.reason = reason;
        job.onWait?.({ reason, running, limit: limit() });
      }
    }
  }

  return {
    // Trả về hàm huỷ: true nếu job còn trong hàng và đã được bỏ ra.
    enqueue(owner, start, onWait) {
      const job = { owner, start, onWait, reason: null };
      waiting.push(job);
      pump();
      return () => {
        const i = waiting.indexOf(job);
        if (i < 0) return false;
        waiting.splice(i, 1);
        pump();
        return true;
      };
    },
    stats: () => ({ running, waiting: waiting.length, limit: limit() }),
  };
}

// Khoá FIFO có hết hạn (chống kẹt khi không nhận được sự kiện nhả). acquire(key, onWait) -> Promise<release>.
export function createMutex({ maxHoldMs = 60 * 60 * 1000 } = {}) {
  const queue = []; // { key, grant, onWait, signal }
  let holder = null; // { key, timer }

  function next() {
    while (!holder && queue.length) {
      const w = queue.shift();
      if (w.signal?.aborted) continue;
      const entry = { key: w.key, timer: null };
      const release = () => {
        if (holder !== entry) return;
        clearTimeout(entry.timer);
        holder = null;
        next();
      };
      entry.timer = setTimeout(release, maxHoldMs);
      entry.timer.unref?.();
      holder = entry;
      w.grant(release);
    }
    queue.forEach((w, i) => w.onWait?.(i + 1));
  }

  return {
    acquire(key, { onWait, signal } = {}) {
      return new Promise((resolve, reject) => {
        const w = { key, grant: resolve, onWait, signal };
        signal?.addEventListener('abort', () => {
          const i = queue.indexOf(w);
          if (i >= 0) {
            queue.splice(i, 1);
            reject(Object.assign(new Error('aborted'), { name: 'AbortError' }));
            next();
          }
        }, { once: true });
        queue.push(w);
        next();
      });
    },
    holderKey: () => holder?.key ?? null,
    waiting: () => queue.length,
  };
}

// Lệnh Bash/PowerShell có gọi flyer-check.exe/.cmd với một lệnh con thật (không tính `ls …/flyer-check.exe`,
// `--help`, `--version`). Cho phép các cờ chung trước lệnh con (`--store-dir DIR` …).
const SUBCOMMANDS = 'check|snapshot-ingest|snapshot-list|product-status|product-price|proof|list-db|list-alloc|list|inventory|catalog-build|prepare-template';
const EXE_RE = new RegExp(`flyer-check\\.(?:exe|cmd)["']?\\s+(?:--[\\w-]+(?:[ =](?!-)\\S+)?\\s+)*(?:${SUBCOMMANDS})\\b`, 'i');
// Hệ 修正リストチェック (`shusei-check.exe`, thư mục riêng) dùng chung Java / cache ODL: xếp chung khoá exe.
// Exe này không có lệnh con: nhận khi có cờ.
const SHUSEI_RE = /shusei-check\.exe["']?\s+--[\w-]/i;
export function isFlyerCheckRun(command) {
  const cmd = String(command ?? '');
  return (EXE_RE.test(cmd) || SHUSEI_RE.test(cmd)) && !/\s--(?:help|version)\b/.test(cmd);
}

// Git Bash (Windows): vòng lặp / nhóm lệnh của bash dẫn sang `head` (`for …; done | head -60`, `{ …; } | head`)
// treo mãi khi `head` thoát — vòng lặp ghi tiếp vào ống đã đóng, CPU 0 (job 1031 treo ~11 phút ngày 2026-10-06).
// Lệnh ngoài đơn lẻ (`sed … | head`) tự thoát, không chặn.
// Từ khoá kết thúc phải đứng sau `;` / xuống dòng / `&` (không bắt `echo done | head`); cho phép chuyển hướng
// (`2>/dev/null`, `2>&1`, `< list.txt`) giữa từ khoá và `| head`.
const REDIRECTS = String.raw`(?:\s+\d*[<>]{1,2}&?\s*[^\s|;&]+)*`;
const PIPE_HEAD_RE = [
  new RegExp(String.raw`(?:^|[;\n&]\s*)(?:done|fi|esac)\b${REDIRECTS}\s*\|\s*head\b`),
  new RegExp(String.raw`;\s*\}${REDIRECTS}\s*\|\s*head\b`),
];
export function pipeHeadHang(command) {
  const cmd = String(command ?? '');
  return PIPE_HEAD_RE.some((re) => re.test(cmd));
}
