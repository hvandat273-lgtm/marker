// Phiên hết hạn / bị xoá (401) hoặc phải đổi mật khẩu (403 code 'password'): báo App hiện màn hình tương ứng.
function checkAuth(status, data) {
  if (status === 401) window.dispatchEvent(new Event('auth-required'));
  if (status === 403 && data?.code === 'password') window.dispatchEvent(new Event('password-required'));
}

async function request(method, url, body) {
  const res = await fetch(url, {
    method,
    headers: body !== undefined ? { 'Content-Type': 'application/json' } : undefined,
    body: body !== undefined ? JSON.stringify(body) : undefined,
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) {
    if (!url.startsWith('/api/auth/')) checkAuth(res.status, data);
    throw Object.assign(new Error(data.error || `HTTP ${res.status}`), { status: res.status });
  }
  return data;
}

export const authApi = {
  // { enabled, user } — enabled = false: ứng dụng desktop, không dùng đăng nhập.
  async me() {
    const res = await fetch('/api/auth/me');
    const data = await res.json().catch(() => ({}));
    if (res.status === 401) return { enabled: true, user: null };
    if (!res.ok) throw new Error(data.error || `HTTP ${res.status}`);
    return data;
  },
  login: (username, password) => request('POST', '/api/auth/login', { username, password }),
  logout: () => request('POST', '/api/auth/logout', {}),
  changePassword: (current, next) => request('POST', '/api/auth/password', { current, next }),
};

const range = (from, to) => `?${new URLSearchParams({ ...(from ? { from } : {}), ...(to ? { to } : {}) })}`;
export const adminApi = {
  users: () => request('GET', '/api/admin/users'),
  createUser: (body) => request('POST', '/api/admin/users', body),
  resetPassword: (id) => request('POST', `/api/admin/users/${id}/reset-password`, {}),
  deleteUser: (id) => request('DELETE', `/api/admin/users/${id}`),
  usage: (from, to) => request('GET', `/api/admin/usage${range(from, to)}`),
  userUsage: (id, from, to) => request('GET', `/api/admin/usage/${id}${range(from, to)}`),
};

export const api = {
  config: () => request('GET', '/api/config'),
  list: () => request('GET', '/api/conversations'),
  // kind: màn hình chat của hội thoại ('flyer' mặc định, 'shusei' = 修正リストチェック), không đổi sau khi tạo.
  create: (projectId = null, kind = 'flyer') => request('POST', '/api/conversations', kind === 'flyer' ? { projectId } : { projectId, kind }),
  prompts: () => request('GET', '/api/prompts'),
  setProject: (id, projectId) => request('PATCH', `/api/conversations/${id}`, { projectId }),
  rename: (id, title) => request('PATCH', `/api/conversations/${id}`, { title }),
  remove: (id) => request('DELETE', `/api/conversations/${id}`),
  send: (id, body) => request('POST', `/api/conversations/${id}/messages`, body),
  stop: (id) => request('POST', `/api/conversations/${id}/stop`, {}),
  autoApprove: (id, on) => request('POST', `/api/conversations/${id}/auto-approve`, { on }),
  answer: (id, reqId, body) => request('POST', `/api/conversations/${id}/permissions/${reqId}`, body),
  openFolder: (path) => request('POST', '/api/open-folder', { path }),
  async upload(id, file, onProgress) {
    const body = await base64Of(file);
    return new Promise((resolve, reject) => {
      const xhr = new XMLHttpRequest();
      xhr.open('PUT', `/api/conversations/${id}/uploads?name=${encodeURIComponent(file.name)}&enc=b64`);
      xhr.upload.onprogress = (e) => e.lengthComputable && onProgress?.(e.loaded / e.total);
      xhr.onload = () => {
        if (xhr.status < 300) return resolve(JSON.parse(xhr.responseText));
        let data = null;
        try {
          data = JSON.parse(xhr.responseText);
        } catch {}
        checkAuth(xhr.status, data);
        reject(new Error(data?.error || xhr.responseText));
      };
      xhr.onerror = () => reject(new Error('Upload lỗi'));
      xhr.send(body);
    });
  },
};

// File → chuỗi base64 (bỏ phần "data:…;base64,"). Gửi base64 thay cho file thô: tường lửa của zrok đôi khi
// chặn nhầm (403) dữ liệu PDF thô, còn base64 chỉ gồm chữ và số nên không bị chặn.
function base64Of(file) {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => {
      const i = r.result.indexOf(',');
      resolve(i < 0 ? '' : r.result.slice(i + 1));
    };
    r.onerror = () => reject(r.error ?? new Error('Không đọc được file'));
    r.readAsDataURL(file);
  });
}

// Trang 掲載商品リスト (list-alloc): mọi tài khoản dùng được. Mỗi lượt chỉ tính trên các file List Excel đính kèm (batch,
// bắt buộc); không còn 号 / List đã lưu theo kỳ / dự án theo 号 (người dùng 2026-11-02: "chỉ dùng file excel").
export const listAllocApi = {
  // batch: lượt tải lên chứa các file đính kèm. session: mã phiên đang mở (lịch sử); null = 「Lượt mới」, server tạo phiên
  // mới. label: セール指定コード đọc được trong file (nhãn của lượt; null = chưa biết, server lấy từ kết quả). Trả lượt kèm
  // `session`. mode: 'analysis' = lượt リスト分析 (một file, không so sánh); '' = 振り分け.
  // stores: cửa hàng đọc của lượt ({ excluded: [mã bỏ tích], version } như GET /stores); null = server dùng lựa chọn đang lưu.
  run: (batch, session = null, label = null, mode = '', stores = null) =>
    request('POST', '/api/list-alloc/runs', { batch, ...(session ? { session } : {}), ...(label ? { label } : {}), ...(mode ? { mode } : {}), ...(stores ? { stores } : {}) }),
  // Cửa hàng đọc (chung mọi tài khoản, cả hai trang): bảng theo bản + lựa chọn đang lưu; lưu lựa chọn (version = lựa chọn
  // đang thấy, người khác vừa đổi → lỗi 409).
  stores: () => request('GET', '/api/list-alloc/stores'),
  saveStores: (excluded, version) => request('PUT', '/api/list-alloc/stores', { excluded, version }),
  // Lịch sử dạng chat ở thanh bên: các phiên của chính mình (mới cập nhật trước); một phiên kèm các lượt của nó.
  sessions: (mode = '') => request('GET', `/api/list-alloc/sessions${mode ? `?mode=${encodeURIComponent(mode)}` : ''}`),
  session: (id) => request('GET', `/api/list-alloc/sessions/${id}`),
  renameSession: (id, title) => request('PATCH', `/api/list-alloc/sessions/${id}`, { title }),
  removeSession: (id) => request('DELETE', `/api/list-alloc/sessions/${id}`),
  get: (id) => request('GET', `/api/list-alloc/runs/${id}`),
  // Huỷ lượt đang chờ của chính mình.
  cancel: (id) => request('POST', `/api/list-alloc/runs/${id}/cancel`, {}),
  xlsxUrl: (id) => `/api/list-alloc/runs/${id}/xlsx`,
  // Tải một file List Excel .xlsx (server kiểm đuôi + đầu file) vào lượt tải lên `batch`, gửi base64.
  async upload(batch, file, onProgress) {
    const body = await base64Of(file);
    return new Promise((resolve, reject) => {
      const xhr = new XMLHttpRequest();
      xhr.open('PUT', `/api/list-alloc/uploads?batch=${encodeURIComponent(batch)}&name=${encodeURIComponent(file.name)}&enc=b64`);
      xhr.upload.onprogress = (e) => e.lengthComputable && onProgress?.(e.loaded / e.total);
      xhr.onload = () => {
        if (xhr.status < 300) return resolve(JSON.parse(xhr.responseText));
        let data = null;
        try {
          data = JSON.parse(xhr.responseText);
        } catch {}
        checkAuth(xhr.status, data);
        reject(new Error(data?.error || xhr.responseText || `HTTP ${xhr.status}`));
      };
      xhr.onerror = () => reject(new Error('Upload lỗi'));
      xhr.send(body);
    });
  },
};

export const fileUrl = (path, download = false) => `/api/files?path=${encodeURIComponent(path)}${download ? '&download=1' : ''}`;

export function formatSize(n) {
  if (n == null) return '';
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(0)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

export const storage = {
  get(key, fallback) {
    try {
      const v = localStorage.getItem(key);
      return v === null ? fallback : v;
    } catch {
      return fallback;
    }
  },
  set(key, value) {
    try {
      localStorage.setItem(key, value);
    } catch {}
  },
};

export const projectsApi = {
  list: () => request('GET', '/api/projects'),
  get: (id) => request('GET', `/api/projects/${id}`),
  create: (body) => request('POST', '/api/projects', body),
  update: (id, body) => request('PATCH', `/api/projects/${id}`, body),
  remove: (id) => request('DELETE', `/api/projects/${id}`),
  removeReport: (id, rid) => request('DELETE', `/api/projects/${id}/reports/${rid}`),
  addJob: (id, path) => request('POST', `/api/projects/${id}/jobs`, { path }),
  removeJob: (id, jid) => request('DELETE', `/api/projects/${id}/jobs/${jid}`),
  resultFolders: (kind = 'flyer') => request('GET', kind === 'shusei' ? '/api/result-folders?kind=shusei' : '/api/result-folders'),
  async addReport(id, file) {
    const res = await fetch(`/api/projects/${id}/reports?name=${encodeURIComponent(file.name)}`, { method: 'PUT', body: file });
    const data = await res.json().catch(() => ({}));
    if (!res.ok) {
      checkAuth(res.status, data);
      throw new Error(data.error || `HTTP ${res.status}`);
    }
    return data;
  },
};

// Lịch sử List đã nạp (list-db, kho chung mọi tài khoản): danh sách kỳ, và các file List của một kỳ.
export const listsApi = {
  issues: () => request('GET', '/api/list-history'),
  history: (issue) => request('GET', `/api/list-history/${issue}`),
};

// Lịch sử List của hệ 万代 (shusei-check): kho chia theo tuần (2026-36w…), chung mọi tài khoản.
export const shuseiListsApi = {
  weeks: () => request('GET', '/api/shusei/list-history'),
  history: (key) => request('GET', `/api/shusei/list-history/${key}`),
};
