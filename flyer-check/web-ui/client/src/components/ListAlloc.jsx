import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { formatSize, listAllocApi, storage } from '../api.js';
import { formatDate, useLang, useT } from '../i18n.js';
import { Icon, Spinner } from './icons.jsx';
import { Modal } from './Outputs.jsx';
import { saleCodeOfXlsx } from '../xlsxInfo.js';

// Trang 掲載商品リスト (PLAN-danh-sach-dang-to-roi.md) dạng ô chat (người dùng 2026-10-27: "thiết kế như ô chat kiểm tra
// tờ rơi theo nghiệp vụ"): chưa có lượt nào (hoặc bấm 「Lượt mới」, route #/list-alloc/new) thì hiện trang chào giống
// trang chủ chat (tiêu đề lớn, ô soạn ở giữa, dòng gợi ý). Mỗi lượt chạy là một lượt hội thoại — bong bóng người dùng
// (セール指定コード + file List đính kèm) rồi trả lời của chương trình (đang chờ / đang chạy / lỗi / thẻ kết quả).
// Lịch sử như chat (người dùng 2026-10-27): mỗi 「Lượt mới」 là một phiên lưu trên server, hiện ở thanh bên trái; lượt gửi
// đầu tiên tạo phiên (route #/list-alloc/s/<id>), các lượt sau trong phiên đó nối tiếp bên dưới.
// Chỉ tính trên file đính kèm (người dùng 2026-10-27: "không lấy kết quả cũ, chỉ lấy kết quả của file đã add vào"):
// mỗi lượt phải đính kèm file List, kết quả chỉ tính trên các file đó (không cộng dồn List của các lượt trước). Không chọn
// model: Claude review chạy tự động trên server sau mỗi lượt (list-alloc-review.mjs).
// Bảng hiện đúng result.json của exe, cùng nhãn mục, tên cột (tiếng Nhật) và màu dòng như file Excel.
// 差分リスト (result.json schema 2, CONTRACT-v2 §7, người dùng 2026-11-02): một bảng chung, thêm cột DPT / 分類, mục
// 枝番のみ更新 và bảng DPT・分類別まとめ. Kết quả cũ (schema 1) vẫn hiện theo bản như trước.
// v2b (người dùng 2026-11-02 "giữ lại check 【日常版（IY3店舗含む）】, 【郊外小型版】, 【毎日来店型版】 như cũ",
// CONTRACT-v2b-editions.md): kết quả có `editions` thì hiện hàng tab như kết quả cũ — 「差分リスト」 (bảng chung) + 3 bản.
// v4 chỉ dùng Excel (người dùng 2026-11-02 "file excel k có kì nên bỏ chức năng lưu kì, tắt chức năng đọc theo kì và file
// pdf đầu vào. chỉ dùng file excel", CONTRACT-v4-excel-only.md): ô soạn chỉ nhận List Excel .xlsx (bản xuất CEMGCSVXLS),
// không còn 号 (chip / ô gõ) và nút 「List đã lưu」. Lúc đính kèm, trình duyệt đọc セール指定コード trong file (`saleCodeOfXlsx`)
// để hiện trên chip và gửi làm nhãn của lượt; các file thuộc nhiều mã thì không gửi được (exe báo lỗi cả lượt). Lượt cũ
// (PDF / theo 号) vẫn hiện như trước.
// 'reviewing': chương trình đã chia xong, Claude đang review (server list-alloc-review.mjs).
const ACTIVE = ['queued', 'running', 'reviewing'];
const KIND_CLASS = { 追加: 'la-add', 変更: 'la-change', 削除: 'la-del', 対象外: 'la-del' };
// Cột cuối 「リスト（ファイル・ページ）」 (result.json `list`): file List + trang của số hiện trên dòng, như Excel.
const LIST_COL = 'リスト（ファイル・ページ）';
const COLS = ['リスト番号', '追加/変更', '商品名', '金額', '変更内容', LIST_COL];
const DEL_COLS = ['リスト番号', '商品名', '金額', '元の掲載日', LIST_COL];
// Trường của result.json ứng với từng cột (cùng thứ tự COLS / DEL_COLS).
const ROW_FIELDS = ['no', 'kind', 'name', 'price', 'change', 'list'];
const DEL_FIELDS = ['no', 'name', 'price', 'orig_day', 'list'];
// 差分リスト (schema 2): 8 cột như sheet 「出力_{セール指定コード}」, dùng chung cho mục ngày, 削除 và 枝番のみ更新.
// 部門テーマ / メーカー／ブランド／産地 trước 商品名 (người dùng 2026-11-09; kết quả cũ không có → ô trống).
const DIFF_COLS = ['リスト番号', 'DPT', '分類', '追加/変更', '部門テーマ', 'メーカー／ブランド／産地', '商品名', '金額', '変更内容', LIST_COL];
const DIFF_FIELDS = ['no', 'dpt', 'cls', 'kind', 'theme', 'maker', 'name', 'price', 'change', 'list'];
// リスト分析 (result.json `format` 「analysis」): 状態 của file thay 追加/変更, 変更箇所 thay 変更内容; dòng 対象外 của file ở
// mục 削除 (kết quả trước 2026-11-06 ghi loại / khoá đếm 「対象外」: đọc như 削除).
const ANALYSIS_COLS = ['リスト番号', 'DPT', '分類', '状態', '部門テーマ', 'メーカー／ブランド／産地', '商品名', '金額', '変更箇所', LIST_COL];
export const ANALYSIS = 'analysis';
// Route của trang theo mục: 振り分け #/list-alloc, リスト分析 #/list-analysis; kèm phiên → …/s/<id>.
export const laHash = (mode, sessionId = null) => `#/${mode === ANALYSIS ? 'list-analysis' : 'list-alloc'}${sessionId ? `/s/${sessionId}` : ''}`;
// Kiểu ô theo trường: 変更内容 / リスト có thể nhiều dòng (nối \n) → giữ xuống dòng.
const DIFF_CELL = { no: 'no', dpt: 'dpt', cls: 'cls', kind: 'kind', change: 'pre', list: 'src pre' };
// Nhãn mục 枝番のみ (CONTRACT-v5 §4: bỏ 「×印・」 vì app chỉ còn Excel; result.json chỉ ghi khoá `branch_only` nên kết quả cũ hiện
// cùng nhãn mới).
const BRANCH_ONLY_LABEL = '枝番のみ更新（内容変更なし／参考）';
// Kết quả có 3 bản (v2b `editions`): tab đầu = bảng chung, rồi mỗi bản một tab như kết quả cũ; tab đang chọn nhớ theo trình
// duyệt (khoá riêng của v2, khác 'listAllocTab' của kết quả cũ).
const COMMON_TAB = '差分リスト';
const DIFF_TAB_KEY = 'listAllocDiffTab';
// Tạm ẩn tab bảng chung 「差分リスト」 (người dùng 2026-11-04: "tạm thời tắt 差分リスト trên ui"): kết quả có bản chỉ hiện
// tab các bản, mở tab bản đầu (日常版); kết quả không có bản vẫn hiện bảng chung. Excel không đổi. Bật lại: true.
const SHOW_COMMON_TAB = false;
// Giới hạn tải lên, giống server (server/src/list-alloc.mjs `limits`): mỗi file, số file và tổng một lần tải lên.
const MAX_FILE = 300 << 20;
const MAX_FILES = 40;
const MAX_TOTAL = 1 << 30;
const POLL_MS = 1200;
const POLL_RETRY_MS = 5000;
let seq = 0;

// Mã lượt tải lên (server nhận ^[A-Za-z0-9_-]{6,64}$): mỗi lần gửi một lượt mới.
const newBatch = () => `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;
// File List nhận được (như server): chỉ Excel .xlsx; PDF, .xls / .xlsm / .csv… không nhận.
const isXlsxName = (name) => /\.xlsx$/i.test(name);
// Hộp chọn file / kéo thả: đuôi + kiểu MIME của Excel .xlsx.
const LIST_ACCEPT = '.xlsx,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet';
// Ô chữ trên chip file (như chip của chat): 「XLSX」 cho Excel (màu riêng, features.css); 「PDF」 chỉ còn ở bong bóng của
// lượt cũ.
function FileKindIcon({ name }) {
  const xlsx = isXlsxName(name);
  return <span className={`file-chip-icon${xlsx ? ' la-xlsx' : ''}`}>{xlsx ? 'XLSX' : 'PDF'}</span>;
}
// Mục file mới của ô soạn: đọc セール指定コード trong file (`reading` tới khi đọc xong; không đọc được → `code` null, vẫn
// gửi được).
function attachEntries(list, setFiles) {
  const entries = list.map((file) => ({ key: ++seq, file, progress: null, reading: true, code: null }));
  for (const e of entries) {
    saleCodeOfXlsx(e.file).then((code) => setFiles((fs) => fs.map((x) => (x.key === e.key ? { ...x, code, reading: false } : x))));
  }
  return entries;
}
// Nhãn của một lượt (bong bóng người dùng, dòng 「đang chạy」): セール指定コード (`label`, lượt Excel) → 号 của lượt cũ →
// 「N file Excel」 (lượt chưa biết mã).
const runLabel = (run, t) => run.label || (run.issue ? `${run.issue}号` : t('laExcelFilesN', { n: run.files?.length ?? 0 }));

// sessionId: phiên đang mở (route #/list-alloc/s/<id>); null = 「Lượt mới」 (trang chào). onSessions: báo App tải lại
// danh sách lịch sử ở thanh bên (sau khi gửi lượt mới).
// mode: ANALYSIS = 「リスト分析システム」 (đúng một file Excel, không so sánh, không Claude review; lịch sử riêng).
export default function ListAllocPage({ onError, sessionId = null, onNavigate, onSessions, mode = '' }) {
  const t = useT();
  const analysis = mode === ANALYSIS;
  // Như ô chat: ô soạn bắt đầu trống.
  const [files, setFiles] = useState([]); // { key, file, progress, reading, code }
  const [rejected, setRejected] = useState([]);
  const [tooBig, setTooBig] = useState([]);
  const [uploading, setUploading] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [turns, setTurns] = useState(null); // lượt chạy của phiên đang mở, cũ → mới; lượt xong có `result` khi đã tải
  const [cancelling, setCancelling] = useState(false);
  const scrollRef = useRef(null);
  const stick = useRef(true);
  const shownTop = useRef(null); // lượt đã cuộn tới đầu thẻ kết quả
  const requested = useRef(new Set()); // lượt đã hỏi kết quả
  const sizes = useRef(new Map()); // tên file → dung lượng, cho file gửi trong phiên này
  const pollFails = useRef(0); // số lần hỏi trạng thái lỗi liên tiếp (server tắt…): chỉ báo lần đầu
  const uploadingRef = useRef(false);
  uploadingRef.current = uploading;
  const created = useRef(null); // phiên vừa tạo bằng lượt gửi đầu: đã có lượt trong bộ nhớ, không tải lại khi đổi route
  // Cửa hàng đọc (người dùng 2026-11-27: chọn theo kì, chia theo bản): GET /api/list-alloc/stores — bảng theo bản + lựa chọn
  // đang lưu (chung mọi tài khoản, cả hai trang). Gửi lượt kèm lựa chọn đang thấy; người khác vừa đổi → server báo 409, tải lại.
  const [stores, setStores] = useState(null);
  const [storesError, setStoresError] = useState('');
  const [picking, setPicking] = useState(false);
  // Lựa chọn mới nhất cho send() (lưu trong hộp chọn khi đang tải file lên: lượt gửi lựa chọn vừa lưu, không bản cũ → 409).
  const storesRef = useRef(null);
  storesRef.current = stores;
  const loadStores = useCallback(
    () =>
      listAllocApi.stores()
        .then((s) => {
          setStores(s);
          setStoresError('');
          return s;
        })
        .catch((e) => {
          setStoresError(e.message);
          return null;
        }),
    [],
  );
  useEffect(() => {
    loadStores();
  }, [loadStores]);

  const active = turns?.find((x) => ACTIVE.includes(x.status)) ?? null;
  const totalSize = files.reduce((n, f) => n + f.file.size, 0);
  const overLimit = files.length > MAX_FILES || totalSize > MAX_TOTAL;
  // Các セール指定コード đọc được trong file đính kèm. Một mã → nhãn của lượt; nhiều mã → exe báo lỗi cả lượt, nên không
  // cho gửi tới khi bỏ bớt file. Đang đọc mã trong file vừa đính kèm: chưa gửi được (mã có thể còn đổi).
  const codes = [...new Set(files.map((f) => f.code).filter(Boolean))].sort();
  const reading = files.some((f) => f.reading);
  const mixed = codes.length > 1;
  const saleCode = codes.length === 1 ? codes[0] : null;
  const canSend = files.length > 0 && !mixed && !reading && !uploading && !active && !overLimit && (!analysis || files.length === 1);

  const replaceTurn = useCallback((id, next) => {
    setTurns((ts) => ts?.map((x) => (x.id === id ? (typeof next === 'function' ? next(x) : next) : x)) ?? ts);
  }, []);

  const resetComposer = () => {
    setFiles([]);
    setRejected([]);
    setTooBig([]);
  };

  // Mở phiên (bấm một dòng lịch sử) hoặc 「Lượt mới」 (trang chào, ô soạn trống) như hội thoại của chat. Phiên vừa tạo
  // bằng lượt gửi đầu thì giữ các lượt đang có (đang chờ / chạy), không tải lại.
  useEffect(() => {
    let alive = true;
    pollFails.current = 0;
    if (sessionId && created.current === sessionId) return undefined;
    created.current = null;
    requested.current = new Set();
    shownTop.current = null;
    stick.current = true;
    if (!uploadingRef.current) resetComposer();
    if (!sessionId) {
      setTurns([]);
      return undefined;
    }
    setTurns(null);
    listAllocApi.session(sessionId)
      .then((s) => alive && setTurns(s.runs ?? []))
      .catch((e) => {
        if (!alive) return;
        onError(t('laSessionMissing', { e: e.message }));
        onNavigate?.(laHash(mode));
      });
    return () => {
      alive = false;
    };
  }, [sessionId]);

  // Kết quả của lượt đã xong: chỉ tải khi thẻ của lượt sắp hiện trên màn hình (AssistantTurn), mỗi lượt một lần.
  const loadResult = useCallback((id, force = false) => {
    if (requested.current.has(id) && !force) return;
    requested.current.add(id);
    replaceTurn(id, (x) => ({ ...x, loadError: null }));
    listAllocApi.get(id)
      .then((r) => replaceTurn(id, r))
      .catch((e) => replaceTurn(id, (x) => ({ ...x, loadError: e.status === 404 ? 'gone' : e.message })));
  }, [replaceTurn]);

  // Hỏi trạng thái lượt đang chờ / chạy cho tới khi xong. Lỗi liên tiếp (server tắt, mất mạng) chỉ báo một lần và
  // hỏi lại thưa hơn.
  useEffect(() => {
    if (!active) return undefined;
    let alive = true;
    const timer = setTimeout(() => {
      listAllocApi.get(active.id)
        .then((r) => {
          if (!alive) return;
          pollFails.current = 0;
          replaceTurn(r.id, r);
          if (r.status === 'done') requested.current.add(r.id);
        })
        .catch((e) => {
          if (!alive) return;
          if (e.status === 404) {
            onError(e.message);
            replaceTurn(active.id, (x) => ({ ...x, status: 'error', error: e.message }));
            return;
          }
          if (pollFails.current++ === 0) onError(e.message);
          replaceTurn(active.id, (x) => ({ ...x })); // thử lại sau
        });
    }, pollFails.current ? POLL_RETRY_MS : POLL_MS);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, [active, onError, replaceTurn]);

  // Cuộn như ô chat: đang ở cuối thì giữ ở cuối. Riêng lần đầu thẻ kết quả của lượt mới nhất hiện ra mà cao hơn màn
  // hình: cuộn tới đầu thẻ (không phải cuối bảng) để thấy ngay tiêu đề, nút Tải Excel và các tab.
  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (!el || !stick.current) return;
    const lastRun = turns?.[turns.length - 1];
    const last = el.querySelector('.chat')?.lastElementChild;
    if (lastRun?.result && last && shownTop.current !== lastRun.id && last.offsetHeight > el.clientHeight - 24) {
      shownTop.current = lastRun.id;
      stick.current = false;
      el.scrollTop += last.getBoundingClientRect().top - el.getBoundingClientRect().top - 8;
      return;
    }
    el.scrollTop = el.scrollHeight;
  });

  // Chép FileList thành mảng ngay (FileList bị xoá khi đặt lại value của <input> / sau sự kiện drop).
  // Bỏ ngay file không phải Excel .xlsx (cả List PDF) và file quá giới hạn của server (khỏi tải lên rồi mới bị từ chối).
  // File cùng tên thì thay file cũ. セール指定コード tự tính lại từ các file đang đính kèm (xem `codes` ở trên).
  const addFiles = (list) => {
    const all = Array.from(list ?? []);
    const ok = all.filter((f) => isXlsxName(f.name) && f.size <= MAX_FILE);
    setRejected(all.filter((f) => !isXlsxName(f.name)).map((f) => f.name));
    setTooBig(all.filter((f) => isXlsxName(f.name) && f.size > MAX_FILE).map((f) => f.name));
    if (!ok.length) return;
    // リスト分析: chỉ một file — file chọn sau thay file đang đính kèm.
    const picked = analysis ? ok.slice(-1) : ok;
    const names = new Set(picked.map((f) => f.name));
    const entries = attachEntries(picked, setFiles);
    setFiles((cur) => (analysis ? entries : [...cur.filter((x) => !names.has(x.file.name)), ...entries]));
  };

  // Kéo thả file vào bất cứ đâu trên trang như ô chat (không để trình duyệt mở / tải file thay trang); đang tải lên thì
  // bỏ qua.
  const addRef = useRef(addFiles);
  addRef.current = uploading ? null : addFiles;
  useEffect(() => {
    let depth = 0;
    const hasFiles = (e) => [...(e.dataTransfer?.types ?? [])].includes('Files');
    const enter = (e) => {
      if (!hasFiles(e)) return;
      depth++;
      setDragging(true);
    };
    const leave = (e) => {
      if (hasFiles(e) && --depth <= 0) {
        depth = 0;
        setDragging(false);
      }
    };
    const over = (e) => hasFiles(e) && e.preventDefault();
    const drop = (e) => {
      if (!hasFiles(e)) return;
      e.preventDefault();
      depth = 0;
      setDragging(false);
      addRef.current?.(e.dataTransfer.files);
    };
    window.addEventListener('dragenter', enter);
    window.addEventListener('dragleave', leave);
    window.addEventListener('dragover', over);
    window.addEventListener('drop', drop);
    return () => {
      window.removeEventListener('dragenter', enter);
      window.removeEventListener('dragleave', leave);
      window.removeEventListener('dragover', over);
      window.removeEventListener('drop', drop);
    };
  }, []);

  const send = async () => {
    if (!canSend) return;
    onError('');
    setUploading(true);
    try {
      // Mỗi lần gửi một lượt tải lên mới: kết quả chỉ tính trên đúng các file này; セール指定コード đọc được gửi làm nhãn.
      const batch = newBatch();
      for (const f of files) {
        const setProgress = (p) => setFiles((fs) => fs.map((x) => (x.key === f.key ? { ...x, progress: p } : x)));
        setProgress(0);
        await listAllocApi.upload(batch, f.file, setProgress);
        setProgress(1);
      }
      const cur = storesRef.current;
      const r = await listAllocApi.run(batch, sessionId, saleCode, mode, cur ? { excluded: cur.excluded, version: cur.version } : null);
      for (const f of files) sizes.current.set(f.file.name, f.file.size);
      pollFails.current = 0;
      stick.current = true;
      // Như ô chat sau khi gửi: ô soạn trống lại; từ trang chào (lượt đầu) thì server tạo phiên mới → mở phiên đó.
      resetComposer();
      if (!sessionId && r.session?.id) {
        created.current = r.session.id;
        setTurns([r]);
        onNavigate?.(laHash(mode, r.session.id));
      } else {
        setTurns((ts) => [...(ts ?? []), r]);
      }
      onSessions?.();
    } catch (e) {
      onError(e.message);
      // Danh sách cửa hàng đọc vừa bị người khác đổi: tải lại để thấy lựa chọn mới trước khi gửi lại.
      if (e.status === 409) loadStores();
      setFiles((fs) => fs.map((x) => ({ ...x, progress: null })));
    } finally {
      setUploading(false);
    }
  };

  // Mở hộp chọn cửa hàng: tải lại lựa chọn đang lưu (người khác có thể vừa đổi).
  const openStores = () => {
    setPicking(true);
    loadStores();
  };

  // Huỷ lượt đang chờ (lượt đã bắt đầu chạy thì không huỷ được: exe đang đọc file / ghi kết quả).
  const cancel = async () => {
    if (active?.status !== 'queued' || cancelling) return;
    setCancelling(true);
    try {
      const r = await listAllocApi.cancel(active.id);
      replaceTurn(r.id, r);
    } catch (e) {
      onError(e.message);
    } finally {
      setCancelling(false);
    }
  };

  const composer = (
    <ListComposer
      analysis={analysis}
      codes={codes}
      files={files}
      onAdd={addFiles}
      onRemove={(key) => setFiles((fs) => fs.filter((x) => x.key !== key))}
      rejected={rejected}
      tooBig={tooBig}
      overLimit={overLimit}
      uploading={uploading}
      active={active}
      cancelling={cancelling}
      canSend={canSend}
      onSend={send}
      onCancel={cancel}
      stores={stores}
      storesError={storesError}
      onPickStores={openStores}
    />
  );
  const picker = picking && (
    <StorePicker
      stores={stores}
      error={storesError}
      onClose={() => setPicking(false)}
      onSaved={(s) => {
        setStores(s);
        setPicking(false);
      }}
      onConflict={loadStores}
    />
  );
  const overlay = dragging && !uploading && (
    <div className="drop-overlay">
      <div className="drop-card"><Icon name="clip" size={28} />{t('laDropHere')}</div>
    </div>
  );

  if (turns === null) {
    return (
      <div className="chat-scroll">
        <div className="chat la-chat"><div className="thinking"><Spinner /> {t('laLoadingHistory')}</div></div>
      </div>
    );
  }

  // Trang chào giống trang chủ chat: biểu tượng + tiêu đề lớn, ô soạn ở giữa, dòng gợi ý.
  if (!sessionId || !turns.length) {
    return (
      <div className="welcome">
        {overlay}
        {picker}
        <h1 className="welcome-title">
          <span className="welcome-mark"><Icon name="check" /></span>
          {t(analysis ? 'lanWelcomeTitle' : 'laWelcomeTitle')}
        </h1>
        {composer}
      </div>
    );
  }

  return (
    <>
      {overlay}
      {picker}
      <div
        className="chat-scroll"
        ref={scrollRef}
        onScroll={(e) => {
          const el = e.currentTarget;
          stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 80;
        }}
      >
        <div className="chat la-chat">
          {turns.flatMap((run) => [
            <UserTurn key={`u-${run.id}`} run={run} sizes={sizes.current} />,
            <AssistantTurn key={`a-${run.id}`} run={run} onNeed={loadResult} />,
          ])}
        </div>
      </div>
      <div className="composer-dock">
        {composer}
        <p className="disclaimer">{t(analysis ? 'lanDisclaimer' : 'laDisclaimer')}</p>
      </div>
    </>
  );
}

// Ô soạn giống ô chat: file List Excel đính kèm (chip, kèm セール指定コード đọc được trong file), dòng trạng thái ở chỗ ô gõ
// chữ của chat, thanh nút (đính kèm, gửi / huỷ). Chưa đính kèm file, đang đọc mã hoặc các file thuộc nhiều mã (`codes`) thì
// không gửi được.
function ListComposer({ analysis = false, codes, files, onAdd, onRemove, rejected, tooBig, overLimit, uploading, active, cancelling, canSend, onSend, onCancel, stores = null, storesError = '', onPickStores }) {
  const t = useT();
  const inputRef = useRef(null);
  const mixed = codes.length > 1;
  const reading = files.some((f) => f.reading);
  // Bấm vào dòng trạng thái khi chưa có file: mở hộp chọn file (như bấm vào ô gõ chữ của chat).
  const onLine = () => {
    if (!uploading && !files.length) inputRef.current?.click();
  };

  // Dòng trạng thái: nói rõ bấm gửi sẽ tính trên những gì.
  let line;
  let tone = '';
  if (uploading) line = t('laUploadingFiles');
  else if (active) line = t('laBusyLine', { label: runLabel(active, t) });
  else if (!files.length) {
    line = t(analysis ? 'lanPlaceholder' : 'laPlaceholder');
    tone = 'placeholder';
  } else if (reading) {
    line = t('laReadingCode');
    tone = 'placeholder';
  } else if (mixed) {
    line = t('laLineMixed');
    tone = 'warn';
  } else if (analysis) line = t('lanLineFile', { code: codes[0] ?? '' });
  else line = codes.length ? t('laLineFiles', { n: files.length, code: codes[0] }) : t('laLineFilesNoCode', { n: files.length });

  return (
    <form className="composer la-composer" onSubmit={(e) => { e.preventDefault(); onSend(); }}>
      {(rejected.length > 0 || tooBig.length > 0 || overLimit || mixed) && (
        <div className="la-notes">
          {rejected.length > 0 && <p className="la-hint warn">{t('laOnlyXlsx', { names: rejected.join(', ') })}</p>}
          {tooBig.length > 0 && <p className="la-hint warn">{t('laTooBig', { mb: MAX_FILE >> 20, names: tooBig.join(', ') })}</p>}
          {overLimit && <p className="la-hint warn">{t('laTooMany', { n: MAX_FILES, gb: MAX_TOTAL / (1 << 30) })}</p>}
          {mixed && <p className="la-hint warn">{t('laMixedCodes', { list: codes.join('、') })}</p>}
        </div>
      )}
      {files.length > 0 && (
        <div className="file-chips">
          {files.map((f) => (
            <div key={f.key} className="file-chip">
              <FileKindIcon name={f.file.name} />
              <span className="file-chip-body">
                <span className="file-chip-name" title={f.file.name}>{f.file.name}</span>
                <span className="file-chip-meta">
                  {f.progress != null && f.progress < 1 ? t('uploading', { p: Math.round(f.progress * 100) }) : formatSize(f.file.size)}
                  {f.reading && ` · ${t('laReadingChip')}`}
                  {!f.reading && f.code && ` · ${f.code}`}
                </span>
              </span>
              {!uploading && (
                <button type="button" className="icon-btn sm" title={t('removeFile')} onClick={() => onRemove(f.key)}>
                  <Icon name="x" size={14} />
                </button>
              )}
            </div>
          ))}
        </div>
      )}
      <div className={`la-composer-line ${tone} ${files.length ? '' : 'clickable'}`} onClick={onLine}>{line}</div>
      <div className="composer-bar">
        <input
          ref={inputRef}
          type="file"
          accept={LIST_ACCEPT}
          multiple={!analysis}
          hidden
          onChange={(e) => {
            onAdd(e.target.files);
            e.target.value = '';
          }}
        />
        <button type="button" className="icon-btn outline" title={t('laAttach')} onClick={() => inputRef.current?.click()} disabled={uploading}>
          <Icon name="clip" />
        </button>
        <StoresButton stores={stores} error={storesError} onClick={onPickStores} />
        <div className="spacer" />
        {active?.status === 'queued' ? (
          <button type="button" className="send-btn stop" onClick={onCancel} disabled={cancelling} title={t('laCancel')}>
            <Icon name="stop" size={16} />
          </button>
        ) : (
          <button type="submit" className="send-btn" disabled={!canSend} title={active ? t('laRunningNoCancel') : t('laSend')}>
            {uploading || active ? <Spinner /> : <Icon name="up" />}
          </button>
        )}
      </div>
    </form>
  );
}

// Bong bóng người dùng: các file List đính kèm (như tin nhắn có file trong ô chat; chip 「XLSX」 cho Excel, 「PDF」 ở lượt
// cũ) và nhãn của lượt (`runLabel`: セール指定コード, 号 của lượt cũ, hoặc 「N file Excel」).
function UserTurn({ run, sizes }) {
  const t = useT();
  return (
    <div className="msg user">
      <div className="user-bubble">
        {run.files?.length > 0 && (
          <div className="file-chips in-msg">
            {run.files.map((name) => (
              <div key={name} className="file-chip">
                <FileKindIcon name={name} />
                <span className="file-chip-body">
                  <span className="file-chip-name" title={name}>{name}</span>
                  <span className="file-chip-meta">{sizes.has(name) ? formatSize(sizes.get(name)) : t('laListFile')}</span>
                </span>
              </div>
            ))}
          </div>
        )}
        <div className="user-text">{runLabel(run, t)}</div>
        <RunStores stores={run.stores} />
      </div>
    </div>
  );
}

// Cửa hàng đọc của một lượt (run.stores, chụp lúc gửi): 「Không đọc N cửa hàng: …」 hoặc 「Đọc tất cả N cửa hàng」. Lượt
// trước chức năng chọn cửa hàng (không có run.stores): không hiện.
function RunStores({ stores }) {
  const t = useT();
  if (!stores || typeof stores !== 'object') return null;
  const off = Array.isArray(stores.excluded) ? stores.excluded : [];
  const text = off.length
    ? t('laRunStoresOff', { n: off.length, list: off.map((s) => `${s?.code ?? ''} ${s?.name ?? ''}`.trim()).join('・') })
    : t('laRunStoresAll', { n: stores.total ?? 0 });
  return <div className="la-run-stores"><Icon name="store" size={13} /> {text}</div>;
}

// Nút 「Cửa hàng đọc 98/101」 ở thanh nút của ô soạn: mở hộp chọn cửa hàng (StorePicker).
function StoresButton({ stores, error, onClick }) {
  const t = useT();
  const off = stores?.excluded ?? [];
  const label = stores ? t('laStoresBtn', { read: stores.total - off.length, total: stores.total }) : error ? t('laStoresBtnError') : t('laStoresBtnLoading');
  const names = stores ? storeNames(stores) : null;
  const title = stores && off.length ? t('laStoresOff', { n: off.length, list: off.map((c) => `${c} ${names.get(c) ?? ''}`.trim()).join('、') }) : t('laStoresTitle');
  return (
    <button type="button" className={`btn la-stores-btn ${off.length ? 'has-off' : ''} ${error && !stores ? 'warn' : ''}`} title={title} onClick={onClick}>
      <Icon name="store" size={15} />
      <span>{label}</span>
    </button>
  );
}

const storeNames = (stores) => new Map((stores?.groups ?? []).flatMap((g) => (g.stores ?? []).map((s) => [s.code, s.name])));

// Hộp chọn cửa hàng đọc (người dùng 2026-11-27): mỗi bản (日常型版 / 毎日来店型版 / 郊外小型版, theo bảng cửa hàng) một
// khung, ô tích cả bản + ô tích từng cửa hàng; nhóm IY3店舗 (thuộc 日常版 của exe) nằm trong khung 日常型版. Lưu → lựa chọn
// chung (PUT /api/list-alloc/stores, kèm version đang thấy; người khác vừa đổi → 409, tải lại lựa chọn mới).
function StorePicker({ stores, error, onClose, onSaved, onConflict }) {
  const t = useT();
  const lang = useLang();
  const [off, setOff] = useState(() => new Set(stores?.excluded ?? []));
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState('');
  // Lựa chọn đang lưu đổi (mở hộp thì tải lại; người khác vừa lưu): bắt đầu lại từ lựa chọn mới.
  const version = stores ? `${stores.version}|${(stores.excluded ?? []).join(',')}` : null;
  useEffect(() => {
    if (stores) setOff(new Set(stores.excluded ?? []));
  }, [version]);

  const groups = Array.isArray(stores?.groups) ? stores.groups : [];
  const tops = groups.filter((g) => !g.parent);
  const childrenOf = (key) => groups.filter((g) => g.parent === key);
  const codesOf = (g) => [g, ...childrenOf(g.key)].flatMap((x) => (x.stores ?? []).map((s) => s.code));
  const names = storeNames(stores);
  const total = stores?.total ?? 0;
  const offList = [...off].sort();
  const emptyEditions = tops.filter((g) => {
    const codes = codesOf(g);
    return codes.length > 0 && codes.every((c) => off.has(c));
  });

  const setMany = (codes, read) =>
    setOff((cur) => {
      const next = new Set(cur);
      for (const c of codes) (read ? next.delete(c) : next.add(c));
      return next;
    });
  const save = async () => {
    setSaving(true);
    setSaveError('');
    try {
      onSaved(await listAllocApi.saveStores(offList, stores.version));
    } catch (e) {
      setSaveError(e.message);
      if (e.status === 409) onConflict?.();
    } finally {
      setSaving(false);
    }
  };

  const groupCheck = (codes, label, sub = false) => {
    const read = codes.filter((c) => !off.has(c)).length;
    return (
      <label className={`la-store-group-head ${sub ? 'sub' : ''}`}>
        <TriCheck all={read === codes.length && codes.length > 0} some={read > 0 && read < codes.length} onChange={(v) => setMany(codes, v)} />
        <span className="la-store-group-name">{label}</span>
        <span className="la-store-group-count">{read}/{codes.length}</span>
      </label>
    );
  };
  const storeGrid = (list) => (
    <div className="la-store-grid">
      {list.map((s) => (
        <label key={s.code} className={`la-store ${off.has(s.code) ? 'off' : ''}`} title={`${s.code} ${s.name}`}>
          <input type="checkbox" checked={!off.has(s.code)} onChange={(e) => setMany([s.code], e.target.checked)} />
          <span className="la-store-code">{s.code}</span>
          <span className="la-store-name">{s.name}</span>
        </label>
      ))}
    </div>
  );

  return (
    // Đang lưu: không đóng hộp (Esc / nút X / bấm ra ngoài), để lỗi lưu (409, lỗi ghi file…) vẫn hiện trong hộp.
    <Modal title={t('laStoresTitle')} onClose={saving ? () => {} : onClose} wide>
      <div className="la-stores">
        <p className="la-hint">{t('laStoresIntro')}</p>
        {stores && (
          <p className="la-hint">{stores.isDefault ? t('laStoresDefault') : t('laStoresSavedAt', { by: stores.updatedBy || '—', at: stores.updatedAt ? formatDate(stores.updatedAt, lang) : '—' })}</p>
        )}
        {!stores && error && <p className="la-hint warn">{t('laStoresLoadFailed', { e: error })}</p>}
        {!stores && !error && <div className="thinking"><Spinner /> {t('laStoresLoading')}</div>}
        {tops.map((g) => (
          <section key={g.key} className="la-store-group">
            {groupCheck(codesOf(g), g.title || g.key)}
            {storeGrid(g.stores ?? [])}
            {childrenOf(g.key).map((c) => (
              <div key={c.key} className="la-store-sub">
                {groupCheck((c.stores ?? []).map((s) => s.code), `${c.title || c.key}（${t('laStoresIy3')}）`, true)}
                {storeGrid(c.stores ?? [])}
              </div>
            ))}
          </section>
        ))}
        {stores && (
          <div className="la-stores-foot">
            <div className="la-stores-summary">
              <strong>{t('laStoresSummary', { read: total - off.size, total })}</strong>
              {offList.length > 0 && <span>{t('laStoresOff', { n: offList.length, list: offList.map((c) => `${c} ${names.get(c) ?? ''}`.trim()).join('、') })}</span>}
              {emptyEditions.map((g) => <span key={g.key} className="warn">{t('laStoresEmptyEdition', { edition: g.title || g.key })}</span>)}
              {saveError && <span className="warn">{saveError}</span>}
            </div>
            <div className="la-stores-actions">
              <button type="button" className="btn ghost" onClick={() => setOff(new Set())} disabled={saving}>{t('laStoresAll')}</button>
              <button type="button" className="btn ghost" onClick={() => setOff(new Set(stores.defaults ?? []))} disabled={saving}>{t('laStoresDefaultBtn')}</button>
              <div className="spacer" />
              <button type="button" className="btn" onClick={onClose} disabled={saving}>{t('laStoresCancel')}</button>
              <button type="button" className="btn primary" onClick={save} disabled={saving}>{saving ? t('laStoresSaving') : t('laStoresSave')}</button>
            </div>
          </div>
        )}
      </div>
    </Modal>
  );
}

// Ô tích có trạng thái 「một phần」 (indeterminate) cho ô tích cả bản / cả nhóm.
function TriCheck({ all, some, onChange }) {
  const ref = useRef(null);
  useEffect(() => {
    if (ref.current) ref.current.indeterminate = some;
  }, [some]);
  return <input ref={ref} type="checkbox" checked={all} onChange={(e) => onChange(e.target.checked)} />;
}

// Trả lời của chương trình: trạng thái chờ / chạy / lỗi / huỷ, hoặc thẻ kết quả (tải khi sắp hiện trên màn hình).
function AssistantTurn({ run, onNeed }) {
  const t = useT();
  const lang = useLang();
  const ref = useRef(null);
  const needs = run.status === 'done' && !run.result && !run.loadError;
  useEffect(() => {
    if (!needs) return undefined;
    const el = ref.current;
    if (!el || typeof IntersectionObserver === 'undefined') {
      onNeed(run.id);
      return undefined;
    }
    const io = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) {
        io.disconnect();
        onNeed(run.id);
      }
    }, { rootMargin: '800px 0px' });
    io.observe(el);
    return () => io.disconnect();
  }, [needs, run.id, onNeed]);

  const activeRun = ACTIVE.includes(run.status);
  const secs = run.startedAt && run.finishedAt ? (Date.parse(run.finishedAt) - Date.parse(run.startedAt)) / 1000 : null;
  return (
    <div className="msg assistant" ref={ref}>
      <div className="avatar"><Icon name="table" size={14} /></div>
      <div className="msg-body">
        {run.status === 'queued' && <div className="thinking">{run.position > 0 ? t('laQueued', { n: run.position }) : t('laStarting')}</div>}
        {run.status === 'running' && <div className="thinking shimmer">{t('laRunningExe')}</div>}
        {run.status === 'reviewing' && <div className="thinking shimmer">{t('laReviewing', { done: run.review?.done ?? 0, total: run.review?.total || '…' })}</div>}
        {needs && <div className="thinking">{t('laLoadingResult')}</div>}
        {run.status === 'done' && run.loadError === 'gone' && <div className="msg-note">{t('laResultGone')}</div>}
        {run.status === 'done' && run.loadError && run.loadError !== 'gone' && (
          <div className="msg-error">
            <Icon name="alert" size={16} />
            <span>{t('laLoadFailed', { e: run.loadError })}</span>
            <button type="button" className="btn la-retry" onClick={() => onNeed(run.id, true)}>{t('laRetry')}</button>
          </div>
        )}
        {run.status === 'done' && run.result && <ResultCard run={run} />}
        {run.status === 'error' && (
          <div className="msg-error"><Icon name="alert" size={16} /><span>{t('laError', { e: run.error || t('errorDefault') })}</span></div>
        )}
        {run.status === 'cancelled' && <div className="msg-note">{t('laCancelled')}</div>}
        {run.status === 'gone' && <div className="msg-note">{t('laResultGone')}</div>}
        {!activeRun && run.status !== 'gone' && (
          <div className="msg-meta">
            {run.createdAt && <span>{formatDate(run.createdAt, lang)}</span>}
            {secs != null && secs >= 0 && <span>{t('seconds', { n: secs.toFixed(0) })}</span>}
          </div>
        )}
      </div>
    </div>
  );
}

// Thẻ kết quả: 差分リスト (schema 2) hoặc kết quả cũ chia theo bản (schema 1, lịch sử trước 2026-11-02).
function ResultCard({ run }) {
  return run.result.schema >= 2 ? <DiffResultCard run={run} /> : <PatternResultCard run={run} />;
}

// Dòng đầu thẻ: セール指定コード (kết quả từ Excel, v4) hoặc 号 (kết quả cũ), kỳ, giờ xuất, nút Tải Excel.
function ResultMeta({ run }) {
  const t = useT();
  const r = run.result;
  const head = r.sale_code || (r.issue ? `${r.issue}号` : '');
  return (
    <div className="la-meta">
      {head && <strong>{head}</strong>}
      {r.period && <span>{r.period}</span>}
      <span>{t('laGeneratedAt', { at: r.generated_at })}</span>
      <a className="btn primary la-download" href={listAllocApi.xlsxUrl(run.id)} download={r.xlsx || ''}>
        <Icon name="download" size={15} /> {t('laDownload')}
      </a>
    </div>
  );
}

// Thẻ 差分リスト (result.json schema 2, CONTRACT-v2 §7): một bảng chung như sheet 「出力_{セール指定コード}」 (kết quả cũ:
// 「出力_{号}号」) — file đã dùng, cảnh báo, tiêu đề, chú thích màu + số đếm, các mục ngày → 削除 (luôn có) → 枝番のみ更新
// (khi có) → bảng DPT・分類別まとめ như sheet thứ hai.
// v2b: kết quả có `editions` (3 bản như sheet 「出力_日常版」…) thì thêm hàng tab trước bảng như kết quả cũ: tab
// 「差分リスト」 (bảng chung, kèm bảng DPT) + mỗi bản một tab (bảng của bản, không bảng DPT — Excel chỉ tính DPT trên bảng
// chung). Kết quả v2 chưa có bản: không tab, như trước.
function DiffResultCard({ run }) {
  const t = useT();
  const r = run.result;
  const analysis = r.format === ANALYSIS;
  const unread = r.unread_grid ?? [];
  const deleted = r.deleted ?? [];
  const inputs = r.inputs && typeof r.inputs === 'object' ? r.inputs : { used: [], skipped: [], page_warnings: [] };
  const editions = (Array.isArray(r.editions) ? r.editions : [])
    .filter((e) => e && typeof e === 'object' && typeof e.key === 'string' && e.key && e.key !== COMMON_TAB);
  const [tab, setTab] = useState(() => storage.get(DIFF_TAB_KEY, COMMON_TAB));
  // Tab đã nhớ không có trong kết quả này (kết quả không có bản…) → bảng chung (đang ẩn bảng chung: bản đầu).
  const cur = editions.find((e) => e.key === tab) ?? (SHOW_COMMON_TAB ? null : editions[0] ?? null);
  const pick = (key) => {
    setTab(key);
    storage.set(DIFF_TAB_KEY, key);
  };

  return (
    <section className="la-card">
      <ResultMeta run={run} />
      <Inputs inputs={inputs} issue={r.issue} latest={r.lists?.latest} />

      <ReviewNote review={run.review} />

      {unread.length > 0 && (
        <p className="la-hint warn">{t('laUnreadGridDiff', { n: unread.length, list: unread.map((u) => `${u.no} ${u.name}`.trim()).join('、') })}</p>
      )}

      {editions.length > 0 && (
        <div className="seg-tabs la-tabs" role="tablist">
          {SHOW_COMMON_TAB && (
            <>
              <DiffTab name={COMMON_TAB} counts={r.counts} analysis={analysis} active={!cur} title={t('laTabCommon', { sheet: r.sheet ?? '' })} onPick={() => pick(COMMON_TAB)} />
              <span className="la-tab-sep" aria-hidden="true" />
            </>
          )}
          {editions.map((e) => (
            <DiffTab
              key={e.key}
              name={e.key}
              counts={e.counts}
              analysis={analysis}
              active={e === cur}
              title={Array.isArray(e.stores) && e.stores.length ? t('laTabEdition', { title: e.title || e.key, n: e.stores.length }) : e.title || e.key}
              onPick={() => pick(e.key)}
            />
          ))}
        </div>
      )}

      {cur ? (
        <DiffTable key={cur.key} tabbed analysis={analysis} title={cur.title || cur.key} counts={cur.counts} sections={cur.sections} deleted={cur.deleted} branchOnly={cur.branch_only} fieldColumns={r.field_columns} />
      ) : (
        <DiffTable tabbed={editions.length > 0} analysis={analysis} title={r.title} counts={r.counts} sections={r.sections} deleted={deleted} branchOnly={r.branch_only} fieldColumns={r.field_columns}>
          <DptSummary summary={r.dpt_summary} analysis={analysis} withDeleted={deleted.length > 0 || (r.dpt_summary?.total?.['削除'] ?? 0) > 0} />
        </DiffTable>
      )}
    </section>
  );
}

// Số đếm của một bảng 差分リスト: 「追加 9 · 変更 46 · 削除 0 · 枝番のみ 2」; リスト分析: 「追加 7 · 変更 2 · なし 145 · 削除 52」.
const DIFF_COUNT_KEYS = ['追加', '変更', '削除', '枝番のみ'];
const ANALYSIS_COUNT_KEYS = ['追加', '変更', 'なし', '削除'];
// Số của khoá `k`; 削除 của kết quả リスト分析 cũ nằm ở khoá 対象外.
const countOf = (c, k) => c?.[k] ?? (k === '削除' ? c?.['対象外'] : undefined) ?? 0;
const diffCounts = (c, analysis = false) => (analysis ? ANALYSIS_COUNT_KEYS : DIFF_COUNT_KEYS).map((k) => `${k} ${countOf(c, k)}`).join(' · ');

// Một tab của hàng tab 差分リスト / 3 bản: tên (nhãn tiếng Nhật như tên sheet) + số đếm, như tab theo bản của kết quả cũ.
function DiffTab({ name, counts, analysis = false, active, title, onPick }) {
  return (
    <button type="button" role="tab" aria-selected={active} className={active ? 'active' : ''} title={title} onClick={onPick}>
      <span className="la-tab-name">{name}</span>
      <span className="la-tab-counts">{diffCounts(counts, analysis)}</span>
    </button>
  );
}

// Một bảng 差分リスト như một sheet của Excel — bảng chung (「出力_{セール指定コード}」) hoặc một bản (「出力_日常版」…):
// tiêu đề, chú thích màu + số đếm, các mục ngày → 削除 (luôn có) → 枝番のみ更新 (khi có), rồi `children` (bảng DPT của
// bảng chung). `tabbed`: bảng nằm dưới hàng tab (vai trò tabpanel).
// `analysis`: bảng リスト分析 (cột 状態 / 変更箇所).
function DiffTable({ title, counts, sections, deleted, branchOnly, fieldColumns, tabbed = false, analysis = false, children = null }) {
  const t = useT();
  const root = useRef(null);
  const { lead, extra } = useMemo(() => splitLead(shownFields(fieldColumns)), [fieldColumns]);
  const del = Array.isArray(deleted) ? deleted : [];
  const branch = Array.isArray(branchOnly) ? branchOnly : [];
  const cols = analysis ? ANALYSIS_COLS : DIFF_COLS;
  const wide = lead.length + extra.length > 0;
  // Bảng có cột B–AL (cuộn ngang): các mục (1日目, 2日目, 削除…) cuộn ngang cùng nhau — cuộn một mục thì các mục khác theo.
  // Sự kiện cuộn do chính đoạn này đặt (`echo`: vị trí đã đặt cho mục đó) bỏ qua, để không giật ngược mục đang cuộn.
  useEffect(() => {
    const el = root.current;
    if (!el || !wide) return undefined;
    const echo = new WeakMap();
    const onScroll = (e) => {
      const src = e.target;
      if (!(src instanceof Element) || !src.matches('.la-section .la-wrap')) return;
      if (echo.get(src) === src.scrollLeft) {
        echo.delete(src);
        return;
      }
      for (const w of el.querySelectorAll('.la-section .la-wrap')) {
        if (w === src || w.scrollLeft === src.scrollLeft) continue;
        w.scrollLeft = src.scrollLeft;
        echo.set(w, w.scrollLeft);
      }
    };
    el.addEventListener('scroll', onScroll, true);
    return () => el.removeEventListener('scroll', onScroll, true);
  }, [wide]);
  // Nút điều hướng (người dùng 2026-11-11): cuộn mục đầu, các mục khác đi theo nhờ đồng bộ ở trên. Bấm ‹ / › liên tiếp khi
  // đang cuộn mượt: tính bước từ đích của lần bấm trước (`navTarget`), không từ vị trí đang cuộn dở.
  const navTarget = useRef(null);
  const scrollTo = (target) => {
    const w = root.current?.querySelector('.la-section .la-wrap');
    if (!w) return;
    const sticky = w.querySelector('thead th')?.offsetWidth ?? 0;
    const step = Math.max(200, w.clientWidth - sticky - 40);
    const fields = w.querySelector('thead th.la-xcol:not(.la-lead)');
    const base = navTarget.current ?? w.scrollLeft;
    const wanted = {
      start: 0,
      left: base - step,
      right: base + step,
      fields: fields ? fields.offsetLeft - sticky : 0,
      end: w.scrollWidth,
    }[target];
    const left = Math.min(Math.max(0, wanted), Math.max(0, w.scrollWidth - w.clientWidth));
    if (Math.abs(left - w.scrollLeft) < 1) {
      navTarget.current = null;
      return;
    }
    navTarget.current = left;
    const done = () => {
      if (navTarget.current === left) navTarget.current = null;
    };
    w.addEventListener('scrollend', done, { once: true });
    setTimeout(done, 1000);
    w.scrollTo({ left, behavior: 'smooth' });
  };
  return (
    <div className="la-pattern" role={tabbed ? 'tabpanel' : undefined} ref={root}>
      {title && <h2 className="la-title">{title}</h2>}
      <div className="la-legend">
        <span>{t('laLegend')}</span>
        <span className="la-chip la-add">追加</span>
        <span className="la-chip la-change">変更</span>
        <span className="la-chip la-del">削除</span>
        <span className="la-legend-counts">{diffCounts(counts, analysis)}</span>
      </div>
      {wide && (
        <div className="la-nav" role="toolbar" aria-label={t('laNavLabel')}>
          <button type="button" onClick={() => scrollTo('start')} title={t('laNavStart')} aria-label={t('laNavStart')}>«</button>
          <button type="button" onClick={() => scrollTo('left')} title={t('laNavLeft')} aria-label={t('laNavLeft')}>‹</button>
          <button type="button" onClick={() => scrollTo('right')} title={t('laNavRight')} aria-label={t('laNavRight')}>›</button>
          <button type="button" className="la-nav-fields" onClick={() => scrollTo('fields')} title={t('laNavFields')}>B〜AL</button>
          <button type="button" onClick={() => scrollTo('end')} title={t('laNavEnd')} aria-label={t('laNavEnd')}>»</button>
        </div>
      )}
      {(Array.isArray(sections) ? sections : []).map((s) => (
        <Section key={s.label} label={s.label} cols={cols} fields={DIFF_FIELDS} cellClass={DIFF_CELL} tableClass="diff" empty="該当なし" extra={extra} lead={lead} rows={s.rows ?? []} rowClass={(x) => KIND_CLASS[x.kind] ?? ''} />
      ))}
      <Section label="削除" cols={cols} fields={DIFF_FIELDS} cellClass={DIFF_CELL} tableClass="diff" empty="該当なし" extra={extra} lead={lead} rows={del} rowClass={() => 'la-del'} />
      {/* Chỉ để tham khảo (×印: chỉ đổi 枝番, nội dung không đổi): dòng để trắng như Excel. */}
      {branch.length > 0 && (
        <Section label={BRANCH_ONLY_LABEL} cols={cols} fields={DIFF_FIELDS} cellClass={DIFF_CELL} tableClass="diff" empty="該当なし" extra={extra} lead={lead} rows={branch} rowClass={() => 'la-ref'} />
      )}
      {children}
    </div>
  );
}

// Bảng 「DPT・分類別まとめ」 như sheet thứ hai của Excel: mỗi DPT một dòng + dòng 合計; cột 削除 chỉ khi kết quả có dòng 削除.
// リスト分析: cột 追加 / 変更 / なし / 削除. Gói được, mở sẵn.
function DptSummary({ summary, withDeleted, analysis = false }) {
  const rows = Array.isArray(summary?.rows) ? summary.rows : [];
  if (!rows.length) return null;
  const total = summary.total ?? {};
  const nums = analysis ? [...ANALYSIS_COUNT_KEYS, '合計'] : ['追加', '変更', '枝番のみ', ...(withDeleted ? ['削除'] : []), '合計'];
  return (
    <details className="la-dpt" open>
      <summary>DPT・分類別まとめ</summary>
      <div className="la-wrap">
        <table className="la-dpt-table">
          <thead>
            <tr>
              <th>DPT</th>
              <th>分類</th>
              <th>部門</th>
              {nums.map((k) => <th key={k} className="num">{k}</th>)}
            </tr>
          </thead>
          <tbody>
            {rows.map((x, i) => (
              <tr key={`${x.dpt}-${i}`}>
                <td className="no">{x.dpt ?? ''}</td>
                <td>{x.cls ?? ''}</td>
                <td>{x.dept ?? ''}</td>
                {nums.map((k) => <td key={k} className="num">{countOf(x, k)}</td>)}
              </tr>
            ))}
          </tbody>
          <tfoot>
            <tr>
              <td colSpan={3}>合計</td>
              {nums.map((k) => <td key={k} className="num">{countOf(total, k)}</td>)}
            </tr>
          </tfoot>
        </table>
      </div>
    </details>
  );
}

// Thẻ kết quả cũ (schema 1): tiêu đề (号, kỳ, giờ xuất) + Tải Excel, các file đính kèm đã dùng (kèm file không dùng / có
// thể thiếu trang), cảnh báo, tab theo bản, bảng.
function PatternResultCard({ run }) {
  const t = useT();
  const r = run.result;
  const patterns = r.patterns ?? [];
  const unread = r.unread_grid ?? [];
  // Mã từng thuộc một bản nhưng số mới nhất không còn cửa hàng nào của 3 bản: không hiện ở bảng nào (server lấy từ
  // result.json `vanished`, hoặc từ dòng 「Lưu ý: … không hiện ở đâu」 của exe).
  const vanished = run.vanished ?? [];
  const listFiles = r.lists?.files ?? [];
  const [tab, setTab] = useState(() => storage.get('listAllocTab', patterns[0]?.key ?? ''));
  const cur = patterns.find((p) => p.key === tab) ?? patterns[0];
  const pick = (key) => {
    setTab(key);
    storage.set('listAllocTab', key);
  };
  const latest = t('laLatestList', { latest: r.lists?.latest || '—', n: r.lists?.sources ?? 0 });
  const legacy = !(r.inputs && typeof r.inputs === 'object');

  return (
    <section className="la-card">
      <ResultMeta run={run} />
      {!legacy ? (
        <Inputs inputs={r.inputs} issue={r.issue} latest={r.lists?.latest} />
      ) : (
        // Kết quả cũ (trước 2026-10-27: tính trên toàn bộ List đã lưu của 号, có `saved`, chưa có `inputs`): nói rõ là
        // cách cũ — bong bóng bên trên chỉ có file đính kèm của lượt, còn kết quả tính trên mọi file đã lưu — rồi giữ
        // dòng 「List mới nhất」 + danh sách file như trước.
        <>
          <p className="la-hint warn">{t('laLegacyResult', { issue: r.issue, n: r.lists?.sources ?? listFiles.length })}</p>
          {listFiles.length > 0 ? (
            <details className="la-files">
              <summary>{latest}</summary>
              <ul>{listFiles.map((n) => <li key={n}>{n}</li>)}</ul>
            </details>
          ) : (
            <p className="la-hint">{latest}</p>
          )}
        </>
      )}

      <ReviewNote review={run.review} />

      {unread.length > 0 && (
        <p className="la-hint warn">{t('laUnreadGrid', { n: unread.length, list: unread.map((u) => `${u.no} ${u.name}`.trim()).join('、') })}</p>
      )}
      {vanished.length > 0 && <p className="la-hint warn">{t('laVanished', { n: vanished.length, list: vanished.join('、') })}</p>}

      <div className="seg-tabs la-tabs" role="tablist">
        {patterns.map((p) => (
          <button key={p.key} type="button" role="tab" aria-selected={p === cur} className={p === cur ? 'active' : ''} onClick={() => pick(p.key)}>
            <span className="la-tab-name">{p.key}</span>
            <span className="la-tab-counts">追加 {p.counts?.['追加'] ?? 0} · 変更 {p.counts?.['変更'] ?? 0} · 削除 {p.counts?.['削除'] ?? 0}</span>
          </button>
        ))}
      </div>

      {cur && (
        <div className="la-pattern" role="tabpanel">
          <h2 className="la-title">{cur.title}</h2>
          <div className="la-legend">
            <span>{t('laLegend')}</span>
            <span className="la-chip la-add">追加</span>
            <span className="la-chip la-change">変更</span>
            <span className="la-chip la-del">削除</span>
          </div>
          {(cur.sections ?? []).map((s) => (
            <Section key={s.label} label={s.label} cols={COLS} fields={ROW_FIELDS} rows={s.rows ?? []} rowClass={(x) => KIND_CLASS[x.kind] ?? ''} />
          ))}
          <Section label="削除" del cols={DEL_COLS} fields={DEL_FIELDS} rows={cur.deleted ?? []} rowClass={() => 'la-del'} />
        </div>
      )}
    </section>
  );
}

// Claude review của lượt (run.review): chỉ báo khi có vấn đề (lỗi, mã chưa review được, 変更内容 trống, Excel lỗi). Kết quả
// review không đánh dấu trên giao diện (người dùng chốt 2026-10-29).
function ReviewNote({ review }) {
  const t = useT();
  if (!review) return null;
  const failed = review.failedCodes ?? [];
  return (
    <div className="la-review">
      {review.status === 'error' && <p className="la-hint warn">{t('laReviewFailed', { e: review.error || '' })}</p>}
      {review.status !== 'error' && failed.length > 0 && <p className="la-hint warn">{t('laReviewPartial', { n: failed.length, list: failed.join('、') })}</p>}
      {(review.emptyChange ?? []).length > 0 && <p className="la-hint warn">{t('laReviewEmptyChange', { n: review.emptyChange.length, list: review.emptyChange.join('、') })}</p>}
      {review.xlsxError && <p className="la-hint warn">{t('laReviewXlsxFailed', { e: review.xlsxError })}</p>}
    </div>
  );
}

// Một mục 「■ 1日目」…「■ 削除」: thanh tiêu đề + hàng tên cột + các dòng, như trong Excel. Kết quả cũ: `del` = mục 削除
// (cột riêng). 差分リスト: `tableClass` 'diff' (8 cột), `cellClass` = kiểu ô theo trường, `empty` = chữ khi mục rỗng
// (「該当なし」 như Excel). `extra` = cột B–AL của List Excel cần hiện ({label, at}: tên cột + vị trí trong `fields` của dòng;
// `shownFields` — người dùng 2026-11-11: hiện sau các cột của bảng, kể cả cột trống; 2026-11-12: bỏ cột trùng cột của bảng);
// bảng rộng theo tổng độ rộng cột (`fieldWidths`), cuộn ngang, cột đầu (リスト番号) đứng yên, chữ trong ô xuống dòng.
function Section({ label, del = false, cols, fields, rows, rowClass, tableClass = '', cellClass = null, empty = null, extra = [], lead = [] }) {
  const t = useT();
  const cls = (f, j) => (cellClass ? cellClass[f] : j === 0 ? 'no' : j === fields.length - 1 ? 'src' : undefined);
  // Thứ tự cột: cột của bảng đến DPT, cột B–AL đưa lên (`lead`, 日替), các cột còn lại của bảng, rồi các cột B–AL khác.
  const allCols = [
    ...cols.slice(0, LEAD_AT).map((c, k) => ({ k, label: c })),
    ...lead.map((c) => ({ field: c, label: c.label, lead: true })),
    ...cols.slice(LEAD_AT).map((c, i) => ({ k: i + LEAD_AT, label: c })),
    ...extra.map((c) => ({ field: c, label: c.label })),
  ];
  const widths = lead.length + extra.length ? fieldWidths(allCols) : null;
  return (
    <div className="la-section">
      <div className={`la-bar ${del ? 'del' : ''}`}>
        <span>■ {label}</span>
        <span className="la-bar-count">{rows.length}</span>
      </div>
      <div className="la-wrap">
        <table className={`la-table ${del ? 'del' : ''} ${tableClass} ${widths ? 'with-fields' : ''}`} style={widths ? { width: widths.total, minWidth: widths.total } : undefined}>
          <colgroup>{allCols.map((c, k) => <col key={k} style={widths ? { width: widths.cols[k] } : undefined} />)}</colgroup>
          <thead>
            <tr>{allCols.map((c, k) => <th key={k} className={c.field ? (c.lead ? 'la-xcol la-lead' : 'la-xcol') : undefined}>{c.label}</th>)}</tr>
          </thead>
          <tbody>
            {rows.map((x, i) => (
              <tr key={`${x.no}-${i}`} className={rowClass(x)}>
                {allCols.map((c) =>
                  c.field ? (
                    <td key={`f${c.field.at}`} className="la-xcol">{Array.isArray(x.fields) ? x.fields[c.field.at] ?? '' : ''}</td>
                  ) : (
                    <td key={fields[c.k]} className={cls(fields[c.k], c.k)}>{x[fields[c.k]] ?? ''}</td>
                  ),
                )}
              </tr>
            ))}
            {rows.length === 0 && (
              <tr className="la-empty"><td colSpan={allCols.length}><span className="la-empty-text">{empty ?? t('laEmptySection')}</span></td></tr>
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
}

// Độ rộng (px) khi bảng có cột B–AL: các cột của bảng (差分リスト / リスト分析, 10 cột) cố định thay cho % / auto, cột B–AL
// theo tên cột (cột chữ dài rộng hơn), còn lại `FIELD_WIDTH`.
const BASE_WIDTHS = [84, 52, 84, 84, 110, 150, 180, 130, 260, 200];
const FIELD_WIDTH = 76;
const FIELD_WIDTHS = {
  'ネガ№': 110,
  '部門テーマ': 90,
  '日替': 110,
  '日替差替': 100,
  '本体価格不要区分': 90,
  'メーカー／ブランド／産地': 130,
  'チラシ商品名': 180,
  '商品説明': 150,
  '素材/サイズ容量/色': 120,
  '前値（本体価格）': 90,
  '割引差替': 90,
  '販売売価（本体価格）': 96,
  '売価差替': 90,
  '売価差替（本体価格）': 96,
  'ユニット単価（本体価格）': 106,
  '商品機能': 220,
  '添付資料商品機能': 160,
};
function fieldWidths(allCols) {
  const widths = allCols.map((c) => (c.field ? FIELD_WIDTHS[c.label] ?? FIELD_WIDTH : BASE_WIDTHS[c.k] ?? 120));
  return { cols: widths, total: widths.reduce((a, b) => a + b, 0) };
}

// Cột B–AL đưa lên ngay sau cột DPT (người dùng 2026-11-27: 「日替」 lên vị trí thứ 3, sau DPT); không có thì giữ chỗ cũ.
const LEAD_FIELDS = ['日替'];
const LEAD_AT = 2;
function splitLead(all) {
  return { lead: all.filter((c) => LEAD_FIELDS.includes(c.label)), extra: all.filter((c) => !LEAD_FIELDS.includes(c.label)) };
}

// Cột B–AL trùng dữ liệu với cột của bảng (người dùng 2026-11-12: "nếu lặp lại cột thì nên ẩn đi") → không hiện:
// 商提リストNo. + 枝番 = リスト番号, DPT, 部門テーマ, メーカー／ブランド／産地 (cùng tên), チラシ商品名 = 商品名,
// 販売売価（本体価格） + 売価差替（本体価格） = 金額. Các cột khác (kể cả cột trống) giữ nguyên.
const DUPLICATE_FIELDS = new Set([
  '商提リストNo.',
  '枝番',
  'DPT',
  '部門テーマ',
  'メーカー／ブランド／産地',
  'チラシ商品名',
  '販売売価（本体価格）',
  '売価差替（本体価格）',
]);
function shownFields(fieldColumns) {
  if (!Array.isArray(fieldColumns)) return [];
  return fieldColumns.map((label, at) => ({ label, at })).filter((c) => !DUPLICATE_FIELDS.has(c.label));
}

// Lý do không dùng một file đính kèm → câu theo ngôn ngữ giao diện. exe ghi `code` + `params` (other_issue {named} /
// page_issue {printed} / no_issue / duplicate_in_batch {same} / no_pages / unreadable / same_created {same, created}) kèm
// `reason` tiếng Việt; mã lạ thì giữ nguyên `reason`. Các mã theo 号 / trang PDF chỉ còn ở kết quả cũ (lượt PDF, lượt Excel
// có 号 trước v4).
const SKIP_KEYS = {
  other_issue: 'laSkipOtherIssue',
  page_issue: 'laSkipPageIssue',
  no_issue: 'laSkipNoIssue',
  duplicate_in_batch: 'laSkipDuplicateInBatch',
  no_pages: 'laSkipNoPages',
  unreadable: 'laSkipUnreadable',
};
// File Excel: exe đọc dòng chứ không đọc trang; `page_issue` (ngày 日替 sớm nhất lệch 号) chỉ có ở lượt Excel có 号 (v3).
const SKIP_KEYS_XLSX = {
  page_issue: 'laSkipPageIssueXlsx',
  no_pages: 'laSkipNoRowsXlsx',
  unreadable: 'laSkipUnreadableXlsx',
  // v5: file Excel cùng 実施店パターン + 作成日時 với file đính kèm trước (cùng một lần xuất) → chỉ dùng file trước.
  same_created: 'laSkipSameCreatedXlsx',
};

function skipReason(x, issue, t) {
  const xlsx = isXlsxName(String(x?.name ?? ''));
  const key = (xlsx && SKIP_KEYS_XLSX[x?.code]) || SKIP_KEYS[x?.code];
  if (!key) return String(x?.reason ?? '').trim() || '—';
  const params = x.params && typeof x.params === 'object' ? x.params : {};
  const printed = Array.isArray(params.printed) ? params.printed.join('・') : params.printed;
  // Excel lệch 号 mà exe không ghi ngày (`printed`): giữ câu exe ghi thay vì câu thiếu ngày.
  if (key === 'laSkipPageIssueXlsx' && !printed) return String(x?.reason ?? '').trim() || '—';
  return t(key, { ...params, issue, named: params.named ?? '?', printed: printed ?? '', same: params.same ?? '?' });
}

// Số file đã dùng tối đa hiện sẵn; nhiều hơn (cả 12 file của 号…) thì gói lại để bảng không bị đẩy xuống.
const INPUTS_OPEN = 3;

// Các file của lượt (result.json `inputs`: file đính kèm): file đã dùng + bản in mới nhất, file không dùng kèm lý do,
// file có vẻ thiếu trang (vẫn dùng, chỉ nhắc kiểm tra).
function Inputs({ inputs, issue, latest }) {
  const t = useT();
  const used = Array.isArray(inputs.used) ? inputs.used : [];
  const skipped = Array.isArray(inputs.skipped) ? inputs.skipped : [];
  const warnings = Array.isArray(inputs.page_warnings) ? inputs.page_warnings : [];
  const usedList = <ul>{used.map((n, i) => <li key={`${n}-${i}`}>{n}</li>)}</ul>;
  const head = (
    <span className="la-inputs-head">
      <strong className={used.length ? '' : 'warn'}>{used.length ? t('laInputsUsed', { n: used.length }) : t('laInputsNone')}</strong>
      {latest && <span className="la-inputs-latest">{t('laInputsLatest', { latest })}</span>}
    </span>
  );
  return (
    <div className="la-inputs">
      {used.length > INPUTS_OPEN ? (
        <details className="la-inputs-more">
          <summary>{head}</summary>
          {usedList}
        </details>
      ) : (
        <div>
          {head}
          {used.length > 0 && usedList}
        </div>
      )}
      {skipped.length > 0 && (
        <div>
          <span className="la-inputs-label warn">{t('laInputsSkipped', { n: skipped.length })}</span>
          <ul>{skipped.map((x, i) => <li key={`${x?.name}-${i}`}>{x?.name} — {skipReason(x, issue, t)}</li>)}</ul>
        </div>
      )}
      {warnings.length > 0 && (
        <div>
          <span className="la-inputs-label warn">{t('laInputsPageWarn', { n: warnings.length })}</span>
          <ul>{warnings.map((x, i) => <li key={`${x?.file}-${i}`}>{x?.file}{x?.detail ? ` — ${x.detail}` : ''}</li>)}</ul>
        </div>
      )}
    </div>
  );
}
