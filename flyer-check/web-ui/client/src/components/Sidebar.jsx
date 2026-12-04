import { useRef, useState } from 'react';
import { formatDate, useLang, useT } from '../i18n.js';
import { Icon } from './icons.jsx';
import { laHash } from './ListAlloc.jsx';

function groupKey(iso) {
  const d = new Date(iso).getTime();
  const now = new Date();
  const startToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  if (d >= startToday) return 'today';
  if (d >= startToday - 86400000) return 'yesterday';
  if (d >= startToday - 7 * 86400000) return 'week';
  return 'older';
}

// Nhóm theo ngày (Hôm nay / Hôm qua / 7 ngày / Cũ hơn); `items` đã xếp mới cập nhật trước.
function byDate(items) {
  const groups = [];
  for (const c of items) {
    const g = groupKey(c.updatedAt);
    if (!groups.length || groups[groups.length - 1].key !== g) groups.push({ key: g, items: [] });
    groups[groups.length - 1].items.push(c);
  }
  return groups;
}

// Route của một hội thoại theo loại (màn hình): 'shusei' = 修正リストチェック, còn lại = chat nghiệp vụ tờ rơi.
export const convHash = (kind, id) => (kind === 'shusei' ? `#/shusei/c/${id}` : `#/c/${id}`);
// Project theo màn hình (kind của project, như hội thoại): 修正リスト có danh sách project riêng.
export const projectsHash = (kind) => (kind === 'shusei' ? '#/shusei/projects' : '#/projects');
export const projectHash = (kind, id) => (kind === 'shusei' ? `#/shusei/p/${id}` : `#/p/${id}`);

// Một nhóm của cây menu: dòng tên hệ (một dòng, tên đầy đủ trong title) + mục con hiện khi rê chuột.
function NavGroup({ icon, label, title, active, open, onEnter, onClick, children }) {
  return (
    <div className={`nav-tree ${active ? 'current' : ''} ${open ? 'open' : ''}`} onMouseEnter={onEnter}>
      <button className={`nav-item nav-group ${active ? 'active' : ''}`} onClick={onClick} title={title ?? label}>
        <span className="nav-icon"><Icon name={icon} size={17} /></span>
        <span className="nav-label">{label}</span>
        <Icon name="right" size={13} className="nav-caret" />
      </button>
      <div className="nav-subs">
        <div className="nav-subs-inner">{children}</div>
      </div>
    </div>
  );
}

function NavSub({ icon, label, active, onClick }) {
  return (
    <button className={`nav-item nav-sub ${active ? 'active' : ''}`} onClick={onClick} title={label}>
      <span className="nav-icon"><Icon name={icon} size={15} /></span>
      <span className="nav-label">{label}</span>
    </button>
  );
}

const THEMES = [
  ['system', 'monitor', 'themeSystem'],
  ['light', 'sun', 'themeLight'],
  ['dark', 'moon', 'themeDark'],
];

// Trang 掲載商品リスト (route list-alloc): vùng danh sách dưới các mục điều hướng hiện lịch sử của trang đó (mỗi
// 「Lượt mới」 một dòng, giống hội thoại của chat: mở, đổi tên, xoá) thay cho danh sách hội thoại; trang khác hiện hội
// thoại như cũ. Màn hình 「修正リストチェック」 (route.screen 'shusei') chỉ hiện hội thoại kind 'shusei'; các trang khác
// chỉ hiện hội thoại của chat nghiệp vụ tờ rơi (kind 'flyer').
export default function Sidebar({ open, route, conversations, projects, me, onLogout, onChangePassword, auth, projectRoot, theme, onTheme, onNavigate, onClose, onRename, onDelete, laSessions = [], onLaRename, onLaDelete }) {
  const t = useT();
  const lang = useLang();
  const [editing, setEditing] = useState(null);
  // Nhóm của cây menu đang mở do rê chuột: giữ mở tới khi chuột rời cả vùng menu (đóng trễ 250ms), để nhóm phía trên
  // không đóng lại làm menu dồn lên dưới con trỏ.
  const [openGroups, setOpenGroups] = useState(() => new Set());
  const closeTimer = useRef(null);
  const enterGroup = (key) => {
    clearTimeout(closeTimer.current);
    setOpenGroups((g) => (g.has(key) ? g : new Set(g).add(key)));
  };
  const navEnter = () => clearTimeout(closeTimer.current);
  const navLeave = () => {
    clearTimeout(closeTimer.current);
    closeTimer.current = setTimeout(() => setOpenGroups(new Set()), 250);
  };
  const group = (key) => ({ open: openGroups.has(key), onEnter: () => enterGroup(key) });
  const [draft, setDraft] = useState('');
  const projectName = (id) => projects.find((p) => p.id === id)?.name;
  const laView = route.view === 'list-alloc';
  const laMode = laView ? route.mode ?? '' : '';
  const shuseiView = (route.screen ?? 'flyer') === 'shusei';
  // Nhóm York sáng khi đang ở màn hình chat tờ rơi (hội thoại, project, lịch sử List).
  const yorkView = !shuseiView && ['new', 'chat', 'projects', 'project', 'lists'].includes(route.view);
  const groups = byDate(laView ? laSessions : conversations.filter((c) => (c.kind ?? 'flyer') === (shuseiView ? 'shusei' : 'flyer')));

  const commit = (id) => {
    if (draft.trim()) (laView ? onLaRename : onRename)(id, draft.trim());
    setEditing(null);
  };

  // Thông tin một dòng: hội thoại (project, giờ tạo) hoặc phiên 掲載商品リスト (số lượt, nhãn các lượt, giờ cập nhật). Nhãn:
  // セール指定コード (`labels`, khi server gửi) hoặc 号 của lượt cũ; lượt Excel chưa có 号 (rỗng) thì bỏ.
  const rowInfo = (c) => {
    if (laView) {
      const labels = Array.isArray(c.labels) && c.labels.length ? c.labels : (c.issues ?? []).filter(Boolean).map((x) => `${x}号`);
      const runs = [t('laSessionMeta', { n: c.runs }), ...(labels.length ? [labels.join('、')] : [])].join(' · ');
      return {
        active: route.sessionId === c.id,
        href: laHash(laMode, c.id),
        title: `${c.title}\n${runs}`,
        meta: `${runs} · ${formatDate(c.updatedAt, lang)}`,
        icon: null,
        confirmText: t('laConfirmDelete', { title: c.title }),
        remove: onLaDelete,
      };
    }
    return {
      active: route.view === 'chat' && route.id === c.id,
      href: convHash(c.kind, c.id),
      title: `${c.projectId ? `${projectName(c.projectId) ?? ''} / ` : ''}${c.title}\n${formatDate(c.createdAt, lang)}`,
      meta: formatDate(c.createdAt, lang),
      icon: c.projectId ? <Icon name="folder" size={13} className="conv-proj" /> : null,
      confirmText: t('confirmDelete', { title: c.title }),
      remove: onDelete,
    };
  };

  return (
    <>
      <div className="sidebar-scrim" onClick={onClose} />
      <aside className="sidebar" aria-hidden={!open}>
        <div className="sidebar-head">
          <div className="brand">
            <span className="brand-mark"><Icon name="check" size={14} /></span>
            {t('appName')}
          </div>
          <button className="icon-btn" onClick={onClose} title={t('closeSidebar')}><Icon name="sidebar" /></button>
        </div>
        <nav className="side-nav" onMouseEnter={navEnter} onMouseLeave={navLeave}>
          {/* Mỗi hệ một nhóm; mục con ẩn, hiện khi rê chuột vào nhóm (hoặc khi dùng phím Tab tới) — người dùng 2026-11-13.
              Thiết bị cảm ứng (không có rê chuột) luôn hiện mục con (features.css). */}
          <NavGroup {...group('york')} icon="search" label={t('yorkNav')} active={yorkView} onClick={() => onNavigate('#/')}>
            <NavSub icon="plus" label={t('newChat')} active={route.view === 'new' && !shuseiView} onClick={() => onNavigate('#/')} />
            <NavSub icon="folder" label={t('projects')} active={(route.view === 'projects' || route.view === 'project') && !shuseiView} onClick={() => onNavigate('#/projects')} />
            <NavSub icon="doc" label={t('listHistoryNav')} active={route.view === 'lists'} onClick={() => onNavigate('#/lists')} />
          </NavGroup>
          <NavGroup {...group('mandai')} icon="search" label={t('shuseiNavShort')} title={t('shuseiNav')} active={shuseiView} onClick={() => onNavigate('#/shusei')}>
            <NavSub icon="plus" label={t('shuseiNewChat')} active={shuseiView && route.view === 'new'} onClick={() => onNavigate('#/shusei')} />
            <NavSub icon="folder" label={t('shuseiProjects')} active={shuseiView && (route.view === 'projects' || route.view === 'project')} onClick={() => onNavigate(projectsHash('shusei'))} />
            <NavSub icon="doc" label={t('listHistoryNav')} active={route.view === 'shusei-lists'} onClick={() => onNavigate('#/shusei/lists')} />
          </NavGroup>
          {/* 掲載商品リスト: 「リスト差分出力システム」 (đổi tên 2026-11-09) và 「リスト分析システム」 (2026-11-06). Icon xám, không
              dùng vòng cam + (người dùng 2026-11-04). */}
          <NavGroup {...group('la')} icon="table" label={t('listAlloc')} active={laView} onClick={() => onNavigate('#/list-alloc')}>
            <NavSub icon="up" label={t('laNewRun')} active={laView && !laMode} onClick={() => onNavigate(laHash(''))} />
            <NavSub icon="doc" label={t('laAnalysis')} active={laView && !!laMode} onClick={() => onNavigate(laHash('analysis'))} />
          </NavGroup>
        </nav>

        <nav className="conv-list" aria-label={laView ? t('laSessions') : shuseiView ? t('shuseiHistory') : t('yorkHistory')}>
          {laView && <h3 className="conv-group la-sessions-head">{t(laMode ? 'lanSessions' : 'laSessions')}</h3>}
          {shuseiView && <h3 className="conv-group la-sessions-head">{t('shuseiHistory')}</h3>}
          {!laView && !shuseiView && <h3 className="conv-group la-sessions-head">{t('yorkHistory')}</h3>}
          {groups.length === 0 && <p className="conv-empty">{t(laView ? 'laNoSessions' : shuseiView ? 'shuseiNoConvs' : 'noConvs')}</p>}
          {groups.map((g) => (
            <section key={g.key}>
              <h3 className="conv-group">{t(g.key)}</h3>
              {g.items.map((c) => {
                const info = rowInfo(c);
                return (
                  <div key={c.id} className={`conv-item ${info.active ? 'active' : ''}`}>
                    {editing === c.id ? (
                      <input
                        className="conv-edit"
                        autoFocus
                        value={draft}
                        onChange={(e) => setDraft(e.target.value)}
                        onBlur={() => commit(c.id)}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') commit(c.id);
                          if (e.key === 'Escape') setEditing(null);
                        }}
                      />
                    ) : (
                      <button className="conv-link" onClick={() => onNavigate(info.href)} title={info.title}>
                        {info.icon}
                        <span className="conv-text">
                          <span className="conv-title">{c.title}</span>
                          <span className="conv-date">{info.meta}</span>
                        </span>
                      </button>
                    )}
                    <div className="conv-actions">
                      <button className="icon-btn sm" title={t('rename')} onClick={() => { setDraft(c.title); setEditing(c.id); }}><Icon name="pencil" size={15} /></button>
                      <button className="icon-btn sm" title={t('delete')} onClick={() => confirm(info.confirmText) && info.remove(c.id)}><Icon name="trash" size={15} /></button>
                    </div>
                  </div>
                );
              })}
            </section>
          ))}
        </nav>

        {me && (
          <div className="account">
            <div className="account-name" title={me.username}>
              <span className="account-avatar">{(me.displayName || me.username).slice(0, 1).toUpperCase()}</span>
              <span className="account-label">{me.displayName || me.username}</span>
            </div>
            <div className="account-actions">
              {me.role === 'admin' && (
                <button className={`link-btn ${route.view === 'admin' ? 'active' : ''}`} onClick={() => onNavigate('#/admin')}><Icon name="shield" size={14} /> {t('admin')}</button>
              )}
              <button className="link-btn" onClick={onChangePassword}>{t('changePassword')}</button>
              <button className="link-btn" onClick={onLogout}>{t('logout')}</button>
            </div>
          </div>
        )}
        {projectRoot && (
          <div className="project-row" title={projectRoot}>
            <Icon name="terminal" size={15} />
            <span className="project-name">{projectRoot.split(/[\\/]/).filter(Boolean).pop()}</span>
            {window.flyerDesktop && (
              <button className="link-btn" onClick={() => window.flyerDesktop.changeProject()} title={t('changeFolderTitle')}>{t('change')}</button>
            )}
          </div>
        )}
        <div className="sidebar-foot">
          <div className={`auth ${auth?.ok ? 'ok' : 'bad'}`}>
            <span className="dot" />
            {auth ? (auth.ok ? t('authOk') : t('authBad')) : t('connecting')}
          </div>
          <div className="theme-switch" role="group">
            {THEMES.map(([id, icon, label]) => (
              <button key={id} className={theme === id ? 'active' : ''} onClick={() => onTheme(id)} title={t(label)}><Icon name={icon} size={15} /></button>
            ))}
          </div>
        </div>
      </aside>
    </>
  );
}
