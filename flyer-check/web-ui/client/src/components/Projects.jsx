import { useEffect, useRef, useState } from 'react';
import { formatSize, projectsApi } from '../api.js';
import { formatDate, useLang, useT } from '../i18n.js';
import Composer from './Composer.jsx';
import { Icon } from './icons.jsx';
import { JobCard, Modal, ReportModal } from './Outputs.jsx';
import { issueOfName, ListHistoryModal } from './ListHistory.jsx';
import { projectsHash } from './Sidebar.jsx';

// Hộp chọn thư mục kết quả cũ trên máy để chép vào project.
function FolderPicker({ project, onClose, onAdded, onError }) {
  const t = useT();
  const lang = useLang();
  const [folders, setFolders] = useState(null);
  const [busy, setBusy] = useState({});
  const [done, setDone] = useState(() => new Set((project.jobs ?? []).map((j) => j.sourceDir.toLowerCase())));
  useEffect(() => {
    projectsApi.resultFolders(project.kind).then(setFolders).catch((e) => onError(e.message));
  }, []);
  const add = async (f) => {
    setBusy((b) => ({ ...b, [f.path]: true }));
    try {
      await projectsApi.addJob(project.id, f.path);
      setDone((d) => new Set(d).add(f.path.toLowerCase()));
      onAdded();
    } catch (e) {
      onError(e.message);
    }
    setBusy((b) => ({ ...b, [f.path]: false }));
  };
  return (
    <Modal title={t('pickFolderTitle')} onClose={onClose}>
      <p className="msg-note">{t('pickFolderHint')}</p>
      {folders === null && <p className="thinking shimmer">…</p>}
      {folders?.length === 0 && <p className="empty-note">{t('noFolders')}</p>}
      <ul className="folder-list">
        {folders?.map((f) => {
          const isDone = done.has(f.path.toLowerCase());
          return (
            <li key={f.path}>
              <Icon name="folder" size={16} />
              <div className="folder-info" title={f.path}>
                <span className="folder-name">{f.name}</span>
                <span className="folder-meta">{f.source} · {formatDate(f.mtime, lang)}</span>
              </div>
              <button className={`btn ${isDone ? 'ghost' : ''}`} disabled={isDone || busy[f.path]} onClick={() => add(f)}>
                {busy[f.path] ? t('adding') : isDone ? t('added') : t('add')}
              </button>
            </li>
          );
        })}
      </ul>
    </Modal>
  );
}

// Thu gọn / mở rộng mục ở cột phải, nhớ theo trình duyệt (localStorage có thể bị chặn → mặc định mở).
function useCollapsed(key) {
  const [collapsed, setCollapsed] = useState(() => {
    try {
      return localStorage.getItem(key) === '1';
    } catch {
      return false;
    }
  });
  const toggle = () => setCollapsed((c) => {
    try {
      localStorage.setItem(key, c ? '0' : '1');
    } catch {}
    return !c;
  });
  return [collapsed, toggle];
}

// kind: màn hình của danh sách ('flyer' | 'shusei'); project tạo ở đây mang cùng kind.
export function ProjectsList({ kind = 'flyer', projects, onOpen, onCreated, onError }) {
  const t = useT();
  const lang = useLang();
  const [creating, setCreating] = useState(false);
  const [name, setName] = useState('');
  const [desc, setDesc] = useState('');

  const create = async (e) => {
    e.preventDefault();
    if (!name.trim()) return;
    try {
      const p = await projectsApi.create({ name: name.trim(), description: desc.trim(), kind });
      setCreating(false);
      setName('');
      setDesc('');
      onCreated(p);
    } catch (err) {
      onError(err.message);
    }
  };

  return (
    <div className="page">
      <div className="page-inner">
        <div className="page-head">
          <h1 className="page-title">{t(kind === 'shusei' ? 'shuseiProjects' : 'projects')}</h1>
          {!creating && (
            <button className="btn primary" onClick={() => setCreating(true)}><Icon name="plus" size={16} />{t('newProject')}</button>
          )}
        </div>

        {creating && (
          <form className="project-form" onSubmit={create}>
            <input autoFocus value={name} onChange={(e) => setName(e.target.value)} placeholder={t('projectName')} maxLength={100} />
            <textarea value={desc} onChange={(e) => setDesc(e.target.value)} placeholder={t('projectDesc')} rows={3} />
            <div className="perm-actions">
              <button type="button" className="btn ghost" onClick={() => setCreating(false)}>{t('cancel')}</button>
              <button type="submit" className="btn primary" disabled={!name.trim()}>{t('create')}</button>
            </div>
          </form>
        )}

        {projects.length === 0 && !creating && <p className="empty-note">{t(kind === 'shusei' ? 'shuseiNoProjects' : 'noProjects')}</p>}
        <div className="project-grid">
          {projects.map((p) => (
            <button key={p.id} className="project-card" onClick={() => onOpen(p.id)}>
              <span className="project-card-name"><Icon name="folder" size={17} />{p.name}</span>
              {p.description && <span className="project-card-desc">{p.description}</span>}
              <span className="project-card-meta">
                {t('jobsN', { n: p.jobCount ?? 0 })} · {t('reportsN', { n: p.reportCount })} · {t('updated', { d: formatDate(p.updatedAt, lang) })}
              </span>
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}

export function ProjectPage({ projectId, refreshKey, config, prompts, onLang, model, onModel, effort, onEffort, autoApprove, onAutoApprove, onSend, sending, onOpenChat, onChanged, onDeleted, onError }) {
  const t = useT();
  const lang = useLang();
  const [project, setProject] = useState(null);
  const [editing, setEditing] = useState(null); // 'name' | 'desc'
  const [draft, setDraft] = useState('');
  const [viewing, setViewing] = useState(null);
  const [viewJob, setViewJob] = useState(null);
  const [picking, setPicking] = useState(false);
  const [showLists, setShowLists] = useState(false);
  const [jobsCollapsed, toggleJobs] = useCollapsed('marker.project.jobsCollapsed');
  const fileRef = useRef(null);

  const load = () => projectsApi.get(projectId).then(setProject).catch((e) => onError(e.message));
  useEffect(() => {
    load();
  }, [projectId, refreshKey]);

  if (!project) return <div className="page"><p className="thinking shimmer page-inner">…</p></div>;

  const saveEdit = async () => {
    const field = editing === 'name' ? 'name' : 'description';
    setEditing(null);
    if (field === 'name' && !draft.trim()) return;
    await projectsApi.update(projectId, { [field]: draft.trim() }).catch((e) => onError(e.message));
    load();
    onChanged();
  };

  const addFiles = async (list) => {
    for (const f of Array.from(list)) await projectsApi.addReport(projectId, f).catch((e) => onError(e.message));
    load();
    onChanged();
  };

  // Lịch sử List theo 号 chỉ dành cho project tờ rơi.
  const issue = project.kind === 'shusei' ? null : issueOfName(project.name);

  // Gom báo cáo theo thư mục job cho dễ tìm.
  const groups = [];
  for (const r of project.reports) {
    const key = r.jobName || t('manual');
    let g = groups.find((x) => x.key === key);
    if (!g) groups.push((g = { key, items: [] }));
    g.items.push(r);
  }

  return (
    <div className="page">
      <div className="page-inner project-layout">
        <section className="project-main">
          <button className="link-btn back-link" onClick={() => (location.hash = projectsHash(project.kind))}>
            <Icon name="right" size={14} className="flip" />{t('allProjects')}
          </button>
          {editing === 'name' ? (
            <input className="title-edit" autoFocus value={draft} onChange={(e) => setDraft(e.target.value)} onBlur={saveEdit} onKeyDown={(e) => e.key === 'Enter' && saveEdit()} />
          ) : (
            <h1 className="page-title editable" onClick={() => { setDraft(project.name); setEditing('name'); }} title={t('rename')}>
              <Icon name="folder" size={22} />{project.name}
            </h1>
          )}
          {editing === 'desc' ? (
            <textarea className="desc-edit" autoFocus rows={3} value={draft} onChange={(e) => setDraft(e.target.value)} onBlur={saveEdit} />
          ) : (
            <p className={`project-desc ${project.description ? '' : 'placeholder'}`} onClick={() => { setDraft(project.description); setEditing('desc'); }}>
              {project.description || t('editDesc')}
            </p>
          )}

          <Composer
            key={`p-${projectId}`}
            config={config}
            prompts={prompts}
            onLang={onLang}
            model={model}
            onModel={onModel}
            effort={effort}
            onEffort={onEffort}
            autoApprove={autoApprove}
            onAutoApprove={onAutoApprove}
            onSend={(text, files, feature) => onSend(text, files, feature, projectId)}
            busy={sending}
            running={false}
            placeholder={t('projectPlaceholder')}
          />

          <h2 className="section-title">{t('projectChats')}</h2>
          {project.conversations.length === 0 && <p className="empty-note">{t('noProjectChats')}</p>}
          <ul className="chat-list">
            {project.conversations.map((c) => (
              <li key={c.id}>
                <button onClick={() => onOpenChat(c.id)}>
                  <span className="chat-list-title">{c.title}</span>
                  <span className="chat-list-date">{formatDate(c.updatedAt, lang)}</span>
                </button>
              </li>
            ))}
          </ul>

          <button
            className="link-btn danger"
            onClick={async () => {
              if (!confirm(t('confirmDeleteProject', { name: project.name }))) return;
              await projectsApi.remove(projectId).catch((e) => onError(e.message));
              onDeleted();
            }}
          >
            <Icon name="trash" size={14} />{t('deleteProject')}
          </button>
        </section>

        <aside className="project-files">
          {project.kind === 'shusei' && (
            <div className="files-head files-head-lists">
              <h2 className="section-title">{t('listHistory')}</h2>
              <button className="btn" onClick={() => (location.hash = '#/shusei/lists')}><Icon name="doc" size={15} />{t('listHistoryBtn')}</button>
            </div>
          )}
          {issue && (
            <div className="files-head files-head-lists">
              <h2 className="section-title">{t('listHistory')}</h2>
              <button className="btn" onClick={() => setShowLists(true)}><Icon name="doc" size={15} />{t('listHistoryBtn')}</button>
            </div>
          )}
          <div className={`files-head ${issue ? 'files-head-gap' : ''}`}>
            <button className="section-title section-toggle" onClick={toggleJobs} aria-expanded={!jobsCollapsed} title={jobsCollapsed ? t('expand') : t('collapse')}>
              <Icon name="chevron" size={15} className={jobsCollapsed ? 'rot-90' : ''} />
              {t('resultFolders')} <span className="count">{project.jobs.length}</span>
            </button>
            <button className="btn" onClick={() => setPicking(true)}><Icon name="plus" size={15} />{t('addOldFolders')}</button>
          </div>
          {!jobsCollapsed && project.jobs.length === 0 && <p className="empty-note">{t('noJobs')}</p>}
          {!jobsCollapsed && <div className="job-list">
            {project.jobs.map((j) => (
              <div key={j.id} className="report-item">
                <button className="report-open" onClick={() => setViewJob(j)} title={j.sourceDir}>
                  <Icon name="folder" size={16} />
                  <span className="report-name">{j.name}</span>
                  <span className="report-meta">{t('filesN', { n: j.fileCount })} · {formatSize(j.size)} · {formatDate(j.createdAt ?? j.addedAt, lang)}</span>
                </button>
                <button
                  className="icon-btn sm"
                  title={t('removeJob')}
                  onClick={async () => {
                    if (!confirm(t('confirmRemoveJob', { name: j.name }))) return;
                    await projectsApi.removeJob(projectId, j.id).catch((e) => onError(e.message));
                    load();
                    onChanged();
                  }}
                >
                  <Icon name="x" size={14} />
                </button>
              </div>
            ))}
          </div>}

          <div className="files-head files-head-gap">
            <h2 className="section-title">{t('reports')} <span className="count">{project.reports.length}</span></h2>
            <input ref={fileRef} type="file" accept=".md,.markdown,.txt" multiple hidden onChange={(e) => { addFiles(e.target.files); e.target.value = ''; }} />
            <button className="btn" onClick={() => fileRef.current.click()}><Icon name="plus" size={15} />{t('addMd')}</button>
          </div>
          {project.reports.length === 0 && <p className="empty-note">{t('noReports')}</p>}
          {groups.map((g) => (
            <div key={g.key} className="report-group">
              <div className="report-group-name" title={g.key}><Icon name="folder" size={14} />{g.key}</div>
              {g.items.map((r) => (
                <div key={r.id} className="report-item">
                  <button className="report-open" onClick={() => setViewing(r)} title={r.sourcePath || r.name}>
                    <Icon name="doc" size={16} />
                    <span className="report-name">{r.name}</span>
                    <span className="report-meta">{formatSize(r.size)} · {formatDate(r.addedAt, lang)}</span>
                  </button>
                  {!r.jobId && <button
                    className="icon-btn sm"
                    title={t('removeReport')}
                    onClick={async () => {
                      if (!confirm(t('confirmRemoveReport', { name: r.name }))) return;
                      await projectsApi.removeReport(projectId, r.id).catch((e) => onError(e.message));
                      load();
                      onChanged();
                    }}
                  >
                    <Icon name="x" size={14} />
                  </button>}
                </div>
              ))}
            </div>
          ))}
        </aside>
      </div>
      {viewing && <ReportModal path={viewing.path} title={viewing.name} onClose={() => setViewing(null)} />}
      {viewJob && (
        <Modal title={viewJob.name} onClose={() => setViewJob(null)} wide>
          <p className="msg-note" title={viewJob.storedDir}>{t('savedCopy', { src: viewJob.sourceDir })}</p>
          <JobCard job={{ dir: viewJob.storedDir, name: viewJob.name, files: viewJob.files }} />
        </Modal>
      )}
      {showLists && <ListHistoryModal issue={issue} onClose={() => setShowLists(false)} onError={onError} />}
      {picking && (
        <FolderPicker
          project={project}
          onClose={() => setPicking(false)}
          onAdded={() => { load(); onChanged(); }}
          onError={onError}
        />
      )}
    </div>
  );
}

// Ô chọn project cho hội thoại đang mở (trên thanh tiêu đề).
export function ProjectSelect({ projects, value, onChange }) {
  const t = useT();
  return (
    <label className="project-select" title={t('moveToProject')}>
      <Icon name="folder" size={14} />
      <select value={value ?? ''} onChange={(e) => onChange(e.target.value || null)}>
        <option value="">{t('noProject')}</option>
        {projects.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
      </select>
    </label>
  );
}
