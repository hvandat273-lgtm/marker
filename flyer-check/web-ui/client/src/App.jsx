import { useCallback, useEffect, useRef, useState } from 'react';
import { applyEvent, lastAssistant } from '../../shared/reducer.js';
import { api, authApi, listAllocApi, projectsApi, storage } from './api.js';
import AdminPage from './components/Admin.jsx';
import ChatView from './components/ChatView.jsx';
import { LoginPage, PasswordForm } from './components/Login.jsx';
import Composer, { LangToggle, japaneseFirst } from './components/Composer.jsx';
import ListAllocPage, { laHash } from './components/ListAlloc.jsx';
import { ListHistoryPage } from './components/ListHistory.jsx';
import { ShuseiListHistoryPage } from './components/ShuseiListHistory.jsx';
import PermissionPanel from './components/PermissionPanel.jsx';
import { ProjectPage, ProjectSelect, ProjectsList } from './components/Projects.jsx';
import Sidebar, { convHash, projectHash, projectsHash } from './components/Sidebar.jsx';
import { Icon } from './components/icons.jsx';
import { LangContext, translate } from './i18n.js';

function parseRoute() {
  const h = location.hash;
  let m;
  if ((m = h.match(/^#\/c\/([\w-]+)/))) return { view: 'chat', id: m[1] };
  // Màn hình chat riêng 「修正リストチェック」 (hệ 修正リスト, lịch sử riêng, không dùng chung với chat nghiệp vụ tờ rơi):
  // #/shusei = hội thoại mới, #/shusei/c/<id> = một hội thoại. Route khác không có `screen` = màn hình 'flyer'.
  if ((m = h.match(/^#\/shusei\/c\/([\w-]+)/))) return { view: 'chat', id: m[1], screen: 'shusei' };
  // Project của màn hình 修正リスト (người dùng 2026-11-13): #/shusei/projects, #/shusei/p/<id>.
  if ((m = h.match(/^#\/shusei\/p\/([\w-]+)/))) return { view: 'project', id: m[1], screen: 'shusei' };
  if (h.startsWith('#/shusei/projects')) return { view: 'projects', screen: 'shusei' };
  // Lịch sử List 万代 theo tuần (người dùng 2026-11-17): #/shusei/lists, #/shusei/lists/<năm>-<tuần>w.
  if ((m = h.match(/^#\/shusei\/lists\/(\d{4}-\d{1,2}w)(?:$|[/?])/))) return { view: 'shusei-lists', week: m[1], screen: 'shusei' };
  if (h.startsWith('#/shusei/lists')) return { view: 'shusei-lists', week: null, screen: 'shusei' };
  if (h.startsWith('#/shusei')) return { view: 'new', screen: 'shusei' };
  if ((m = h.match(/^#\/p\/([\w-]+)/))) return { view: 'project', id: m[1] };
  if (h.startsWith('#/projects')) return { view: 'projects' };
  // Lịch sử List đã nạp (kho chung): #/lists = mọi kỳ, #/lists/<号> = các file List của kỳ đó.
  if ((m = h.match(/^#\/lists\/(\d{3,5})(?:$|[/?])/))) return { view: 'lists', issue: m[1] };
  if (h.startsWith('#/lists')) return { view: 'lists', issue: null };
  if (h.startsWith('#/admin')) return { view: 'admin' };
  // #/list-alloc (hoặc #/list-alloc/new) = 「Lượt mới」: trang chào như hội thoại mới của chat; #/list-alloc/s/<id> = một
  // phiên trong lịch sử (thanh bên trái).
  if ((m = h.match(/^#\/list-alloc\/s\/([\w-]+)/))) return { view: 'list-alloc', mode: '', sessionId: m[1] };
  // 「リスト分析システム」 (người dùng 2026-11-06): cùng trang, một file Excel, không so sánh — #/list-analysis (trang chào),
  // #/list-analysis/s/<id> (một phiên của lịch sử riêng).
  if ((m = h.match(/^#\/list-analysis\/s\/([\w-]+)/))) return { view: 'list-alloc', mode: 'analysis', sessionId: m[1] };
  if (h.startsWith('#/list-analysis')) return { view: 'list-alloc', mode: 'analysis', sessionId: null };
  // Route cũ của dự án theo 号 / List đã lưu (#/list-alloc/projects, #/list-alloc/p/<号>, #/list-alloc/lists…; đã bỏ
  // 2026-11-02 khi chỉ dùng Excel) rơi về 「Lượt mới」 như #/list-alloc.
  if (h.startsWith('#/list-alloc')) return { view: 'list-alloc', mode: '', sessionId: null };
  return { view: 'new' };
}

// Chế độ trình duyệt nhiều người dùng: kiểm tra phiên trước, chưa đăng nhập thì hiện trang đăng nhập,
// tài khoản phải đổi mật khẩu thì hiện form đổi. Ứng dụng desktop (enabled = false) vào thẳng như cũ.
export default function App() {
  const [lang, setLang] = useState(() => (storage.get('lang', 'vi') === 'ja' ? 'ja' : 'vi'));
  const [session, setSession] = useState(null); // null = đang kiểm tra; { enabled, user }

  useEffect(() => {
    document.documentElement.lang = lang;
    storage.set('lang', lang);
  }, [lang]);

  useEffect(() => {
    const theme = storage.get('theme', 'system');
    if (theme !== 'system') document.documentElement.setAttribute('data-theme', theme);
    authApi.me().then(setSession).catch(() => setSession({ enabled: false, user: null }));
    const onAuth = () => setSession((s) => (s?.enabled ? { ...s, user: null } : s));
    const onPassword = () => setSession((s) => (s?.user ? { ...s, user: { ...s.user, mustChangePassword: true } } : s));
    window.addEventListener('auth-required', onAuth);
    window.addEventListener('password-required', onPassword);
    return () => {
      window.removeEventListener('auth-required', onAuth);
      window.removeEventListener('password-required', onPassword);
    };
  }, []);

  const setUser = (user) => setSession({ enabled: true, user });
  let content = null;
  if (!session) content = null;
  else if (session.enabled && !session.user) content = <LoginPage lang={lang} onLang={setLang} onLoggedIn={setUser} />;
  else if (session.user?.mustChangePassword) content = <div className="auth-page"><PasswordForm forced onDone={setUser} /></div>;
  else {
    content = (
      <Workspace
        key={session.user?.id ?? 'local'}
        me={session.user}
        lang={lang}
        setLang={setLang}
        onMe={setUser}
        onLogout={async () => {
          await authApi.logout().catch(() => {});
          location.hash = '#/';
          setUser(null);
        }}
      />
    );
  }
  return <LangContext.Provider value={lang}>{content}</LangContext.Provider>;
}

function Workspace({ me, lang, setLang, onMe, onLogout }) {
  const [config, setConfig] = useState(null);
  const [prompts, setPrompts] = useState([]);
  const [conversations, setConversations] = useState([]);
  const [projects, setProjects] = useState([]);
  const [route, setRoute] = useState(parseRoute);
  const convRef = useRef(null);
  const [, setTick] = useState(0);
  const [permission, setPermission] = useState(null);
  const [model, setModel] = useState(() => storage.get('model', ''));
  const [effort, setEffort] = useState(() => storage.get('effort', ''));
  // Mặc định tự động cho phép (bypass): không hiện hộp thoại xin quyền.
  const [autoApprove, setAutoApprove] = useState(() => storage.get('autoApprove', '1') === '1');
  const [sidebarOpen, setSidebarOpen] = useState(() => window.innerWidth > 860);
  const [showPassword, setShowPassword] = useState(false);
  const [theme, setTheme] = useState(() => storage.get('theme', 'system'));
  const [error, setError] = useState('');
  const [sending, setSending] = useState(false);
  const [projectTick, setProjectTick] = useState(0);
  const [laSessions, setLaSessions] = useState([]); // lịch sử 掲載商品リスト của mình (thanh bên trái, mới cập nhật trước)
  const t = (k, v) => translate(lang, k, v);

  const chatId = route.view === 'chat' ? route.id : null;
  const screen = route.screen ?? 'flyer';
  const conv = convRef.current && convRef.current.id === chatId ? convRef.current : null;
  const rerender = () => setTick((x) => x + 1);

  const refreshList = useCallback(() => api.list().then(setConversations).catch(() => {}), []);
  const refreshProjects = useCallback(() => projectsApi.list().then(setProjects).catch(() => {}), []);
  const laMode = route.view === 'list-alloc' ? route.mode ?? '' : '';
  const refreshLaSessions = useCallback(() => listAllocApi.sessions(laMode).then(setLaSessions).catch(() => {}), [laMode]);

  useEffect(() => {
    api.config().then((c) => {
      setConfig(c);
      const m = c.models.find((x) => x.id === storage.get('model', '')) ?? c.models.find((x) => x.id === c.defaultModel) ?? c.models[0];
      setModel(m?.id ?? '');
      setEffort((e) => (m?.efforts.includes(e) ? e : m?.defaultEffort ?? ''));
    }).catch((e) => setError(translate(lang, 'serverError', { e: e.message })));
    api.prompts().then(setPrompts).catch(() => {});
    refreshList();
    refreshProjects();
    const onHash = () => setRoute(parseRoute());
    window.addEventListener('hashchange', onHash);
    return () => window.removeEventListener('hashchange', onHash);
  }, [refreshList, refreshProjects]);

  useEffect(() => {
    if (theme === 'system') document.documentElement.removeAttribute('data-theme');
    else document.documentElement.setAttribute('data-theme', theme);
    storage.set('theme', theme);
  }, [theme]);

  useEffect(() => {
    if (route.view === 'projects' || route.view === 'project') refreshProjects();
  }, [route.view, route.id, refreshProjects]);

  useEffect(() => {
    if (route.view !== 'list-alloc') return;
    setLaSessions([]); // đổi trang (振り分け ↔ リスト分析): không hiện lịch sử của trang kia trong lúc tải
    refreshLaSessions();
  }, [route.view, refreshLaSessions]);

  // Nghe sự kiện của hội thoại đang mở. Server gửi 'state' đầy đủ trước, rồi các sự kiện live.
  useEffect(() => {
    setPermission(null);
    if (!chatId) {
      convRef.current = null;
      rerender();
      return;
    }
    const es = new EventSource(`/api/conversations/${chatId}/events`);
    es.onmessage = (msg) => {
      const ev = JSON.parse(msg.data);
      if (ev.type === 'state') {
        // Hội thoại của màn hình kia (link #/c/ cũ, trang project…) → chuyển sang route đúng loại của nó.
        if ((parseRoute().screen ?? 'flyer') !== (ev.conversation.kind ?? 'flyer')) location.replace(convHash(ev.conversation.kind, chatId));
        convRef.current = ev.conversation;
        setPermission(ev.run?.permission ?? null);
      } else if (ev.type === 'permission') {
        setPermission(ev);
      } else if (ev.type === 'permission_resolved') {
        setPermission((p) => (p?.reqId === ev.reqId ? null : p));
      } else if (convRef.current?.id === chatId) {
        applyEvent(convRef.current, ev);
        if (ev.type === 'meta' || ev.type === 'done') refreshList();
        if (ev.type === 'done') refreshProjects();
      }
      rerender();
    };
    es.onerror = () => {
      if (es.readyState === EventSource.CLOSED) setError(translate(lang, 'lostConn'));
    };
    return () => es.close();
  }, [chatId, refreshList, refreshProjects]);

  const navigate = (hash) => {
    location.hash = hash;
    if (window.innerWidth <= 860) setSidebarOpen(false);
  };

  async function doSend(id, text, files, feature = null) {
    try {
      const attachments = [];
      for (const f of files) {
        f.onProgress?.(0);
        attachments.push(await api.upload(id, f.file, f.onProgress));
      }
      await api.send(id, { text, attachments, model, effort, autoApprove, ...(feature ? { feature } : {}) });
    } catch (e) {
      setError(e.message);
    }
  }

  // feature: mã chức năng đã chọn (「Chọn chức năng」). projectId: gửi từ trang project → tạo hội thoại mới trong project đó.
  const handleSend = async (text, files, feature = null, projectId = null) => {
    setError('');
    setSending(true);
    let id = chatId;
    if (!id) {
      // SSE gửi 'state' đầy đủ khi kết nối, nên gửi tin trước hay sau lúc SSE nối đều không mất sự kiện.
      try {
        id = (await api.create(projectId, screen)).id;
        navigate(convHash(screen, id));
      } catch (e) {
        setError(e.message);
        setSending(false);
        return;
      }
    }
    await doSend(id, text, files, feature);
    setSending(false);
    refreshList();
  };

  const handleModel = (id) => {
    setModel(id);
    storage.set('model', id);
    // Model mới không hỗ trợ mức effort đang chọn → về mức mặc định của model đó.
    const m = config?.models.find((x) => x.id === id);
    if (m && !m.efforts.includes(effort)) setEffort(m.defaultEffort ?? '');
  };
  const handleEffort = (e) => {
    setEffort(e);
    storage.set('effort', e);
  };
  // Đổi công tắc cũng áp ngay cho job đang chạy của hội thoại đang mở.
  const handleAutoApprove = (on) => {
    setAutoApprove(on);
    storage.set('autoApprove', on ? '1' : '0');
    if (chatId && running) api.autoApprove(chatId, on).catch((e) => setError(e.message));
  };

  const running = !!conv && ['queued', 'running'].includes(lastAssistant(conv.messages)?.status);
  const laSession = route.view === 'list-alloc' && route.sessionId ? laSessions.find((s) => s.id === route.sessionId) ?? null : null;
  const convProject = conv?.projectId ? projects.find((p) => p.id === conv.projectId) : null;
  // Project của màn hình đang mở (kind 'flyer' | 'shusei'); hội thoại chỉ chuyển được vào project cùng loại.
  const screenProjects = projects.filter((p) => (p.kind ?? 'flyer') === screen);
  const convProjects = conv ? projects.filter((p) => (p.kind ?? 'flyer') === (conv.kind ?? 'flyer')) : [];
  // Mỗi màn hình chat chỉ đưa ra prompt của nó (preset `screen` trong config.json, mặc định 'flyer').
  const screenPrompts = prompts.filter((p) => (p.screen ?? 'flyer') === screen);
  const screenNav = screen === 'shusei' ? 'shuseiNav' : ['new', 'chat', 'projects', 'project'].includes(route.view) ? 'yorkNav' : null;
  const composerProps = { config, prompts: screenPrompts, onLang: setLang, model, onModel: handleModel, effort, onEffort: handleEffort, autoApprove, onAutoApprove: handleAutoApprove };

  let body;
  if (route.view === 'admin') {
    body = <AdminPage me={me} onError={setError} />;
  } else if (route.view === 'list-alloc') {
    body = <ListAllocPage key={laMode} mode={laMode} onError={setError} sessionId={route.sessionId} onNavigate={navigate} onSessions={refreshLaSessions} />;
  } else if (route.view === 'shusei-lists') {
    body = <ShuseiListHistoryPage key={route.week ?? ''} weekKey={route.week} onNavigate={navigate} onError={setError} />;
  } else if (route.view === 'lists') {
    body = <ListHistoryPage key={route.issue ?? ''} issue={route.issue} onNavigate={navigate} onError={setError} />;
  } else if (route.view === 'projects') {
    body = (
      <ProjectsList
        key={screen}
        kind={screen}
        projects={screenProjects}
        onOpen={(id) => navigate(projectHash(screen, id))}
        onCreated={(p) => { refreshProjects(); navigate(projectHash(screen, p.id)); }}
        onError={setError}
      />
    );
  } else if (route.view === 'project') {
    body = (
      <ProjectPage
        projectId={route.id}
        refreshKey={projectTick}
        {...composerProps}
        onSend={handleSend}
        sending={sending}
        onOpenChat={(id) => navigate(convHash(screen, id))}
        onChanged={refreshProjects}
        onDeleted={() => { refreshProjects(); refreshList(); navigate(projectsHash(screen)); }}
        onError={setError}
      />
    );
  } else if (!conv || conv.messages.length === 0) {
    const chips = japaneseFirst(screenPrompts);
    body = (
      <div className="welcome">
        <h1 className="welcome-title">
          <span className="welcome-mark"><Icon name="check" /></span>
          {t(screen === 'shusei' ? 'shuseiWelcomeTitle' : 'welcomeTitle')}
        </h1>
        <Composer key={`welcome-${screen}`} {...composerProps} onSend={handleSend} busy={sending} running={false} autoFocus />
        {chips.length > 0 && (
          <div className="presets">
            {chips.map((p) => (
              <button key={p.file} className="preset" title={p.label} onClick={() => window.dispatchEvent(new CustomEvent('preset', { detail: p }))}>
                <Icon name="doc" />
                {p.label}
              </button>
            ))}
          </div>
        )}
        <p className="welcome-hint">{t(screen === 'shusei' ? 'shuseiWelcomeHint' : 'welcomeHint')}</p>
      </div>
    );
  } else {
    body = (
      <>
        <ChatView conv={conv} config={config} />
        <div className="composer-dock">
          {permission && (
            <PermissionPanel
              key={permission.reqId}
              permission={permission}
              onAnswer={(b) => api.answer(chatId, permission.reqId, b).catch((e) => setError(e.message))}
              onAllowAll={() => handleAutoApprove(true)}
            />
          )}
          <Composer
            key={`c-${chatId}`}
            {...composerProps}
            onSend={handleSend}
            onStop={() => api.stop(chatId).catch((e) => setError(e.message))}
            busy={sending}
            running={running}
          />
          <p className="disclaimer">{t('disclaimer')}</p>
        </div>
      </>
    );
  }

  return (
    <>
      <div className={`app ${sidebarOpen ? 'sidebar-open' : ''}`}>
        <Sidebar
          open={sidebarOpen}
          route={route}
          conversations={conversations}
          projects={projects}
          me={me}
          onLogout={onLogout}
          onChangePassword={() => setShowPassword(true)}
          auth={config?.auth}
          projectRoot={config?.projectRoot}
          theme={theme}
          onTheme={setTheme}
          onNavigate={navigate}
          onClose={() => setSidebarOpen(false)}
          onRename={async (id, title) => {
            await api.rename(id, title);
            if (convRef.current?.id === id) convRef.current.title = title;
            refreshList();
          }}
          onDelete={async (id) => {
            await api.remove(id);
            if (id === chatId) navigate(screen === 'shusei' ? '#/shusei' : '#/');
            refreshList();
            setProjectTick((x) => x + 1);
          }}
          laSessions={laSessions}
          onLaRename={async (id, title) => {
            await listAllocApi.renameSession(id, title).catch((e) => setError(e.message));
            refreshLaSessions();
          }}
          onLaDelete={async (id) => {
            try {
              await listAllocApi.removeSession(id);
              if (route.view === 'list-alloc' && route.sessionId === id) navigate(laHash(laMode));
            } catch (e) {
              setError(e.message);
            }
            refreshLaSessions();
          }}
        />
        <main className="main">
          <header className="topbar">
            {!sidebarOpen && (
              <button className="icon-btn" onClick={() => setSidebarOpen(true)} title={t('openSidebar')}>
                <Icon name="sidebar" />
              </button>
            )}
            <div className="topbar-title">
              {route.view === 'list-alloc' && (laSession ? (
                <>
                  <button className="crumb" onClick={() => navigate(laHash(laMode))}>{t(laMode ? 'laAnalysis' : 'listAlloc')}</button>
                  <span className="crumb-sep">/</span>
                  <span className="crumb-title">{laSession.title}</span>
                </>
              ) : (
                <span className="crumb-title">{t(laMode ? 'laAnalysis' : 'listAlloc')}</span>
              ))}
              {/* Tên hệ trên thanh trên: 万代 (mọi trang của màn hình shusei) / York (hội thoại, project của chat tờ rơi). */}
              {screenNav && (conv && conv.messages.length > 0 ? (
                <>
                  <button className="crumb" onClick={() => navigate(screen === 'shusei' ? '#/shusei' : '#/')}>{t(screenNav)}</button>
                  <span className="crumb-sep">/</span>
                </>
              ) : (
                <span className="crumb-title">{t(screenNav)}</span>
              ))}
              {conv && conv.messages.length > 0 && (
                <>
                  {convProject && (
                    <>
                      <button className="crumb" onClick={() => navigate(projectHash(convProject.kind, convProject.id))}>{convProject.name}</button>
                      <span className="crumb-sep">/</span>
                    </>
                  )}
                  <span className="crumb-title">{conv.title}</span>
                </>
              )}
            </div>
            {route.view === 'list-alloc' && route.sessionId && (
              <button type="button" className="chip-btn la-top-btn" onClick={() => navigate(laHash(laMode))} title={t('laNew')} aria-label={t('laNew')}>
                <Icon name="plus" size={15} />
                <span>{t('laNew')}</span>
              </button>
            )}
            {conv && conv.messages.length > 0 && convProjects.length > 0 && (
              <ProjectSelect
                projects={convProjects}
                value={conv.projectId}
                onChange={async (pid) => {
                  await api.setProject(conv.id, pid).catch((e) => setError(e.message));
                  conv.projectId = pid;
                  rerender();
                  refreshList();
                  refreshProjects();
                }}
              />
            )}
            <LangToggle lang={lang} onLang={setLang} />
          </header>

          {error && (
            <div className="banner banner-error" role="alert">
              <span>{error}</span>
              <button className="icon-btn" onClick={() => setError('')} title={t('close')}><Icon name="x" /></button>
            </div>
          )}
          {config && !config.auth?.ok && <div className="banner banner-warn">{t('notLoggedIn')}</div>}

          {body}
        </main>
      </div>
      {showPassword && (
        <div className="modal-scrim" onClick={() => setShowPassword(false)}>
          <div onClick={(e) => e.stopPropagation()}>
            <PasswordForm
              onCancel={() => setShowPassword(false)}
              onDone={(user) => {
                setShowPassword(false);
                onMe(user);
              }}
            />
          </div>
        </div>
      )}
    </>
  );
}
