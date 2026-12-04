import { Fragment, useCallback, useEffect, useMemo, useState } from 'react';
import { adminApi } from '../api.js';
import { formatDate, useLang, useT } from '../i18n.js';
import { Icon } from './icons.jsx';

// Trang quản trị: cấp tài khoản / cấp lại mật khẩu / xoá người dùng, và đo token tiêu tốn.
export default function AdminPage({ me, onError }) {
  const t = useT();
  const [tab, setTab] = useState('users');
  if (me?.role !== 'admin') return <div className="page"><div className="page-inner"><p className="empty-note">{t('adminOnly')}</p></div></div>;
  return (
    <div className="page">
      <div className="page-inner">
        <div className="page-head">
          <h1 className="page-title"><Icon name="shield" size={26} />{t('adminTitle')}</h1>
        </div>
        <div className="seg-tabs" role="tablist">
          <button role="tab" aria-selected={tab === 'users'} className={tab === 'users' ? 'active' : ''} onClick={() => setTab('users')}>{t('tabUsers')}</button>
          <button role="tab" aria-selected={tab === 'usage'} className={tab === 'usage' ? 'active' : ''} onClick={() => setTab('usage')}>{t('tabUsage')}</button>
        </div>
        {tab === 'users' ? <UsersTab me={me} onError={onError} /> : <UsageTab onError={onError} />}
      </div>
    </div>
  );
}

function CopyButton({ text }) {
  const t = useT();
  const [done, setDone] = useState(false);
  return (
    <button
      type="button"
      className="btn"
      onClick={() => navigator.clipboard?.writeText(text).then(() => { setDone(true); setTimeout(() => setDone(false), 1500); })}
    >
      <Icon name={done ? 'check' : 'copy'} size={14} /> {done ? t('copied') : t('copy')}
    </button>
  );
}

function UsersTab({ me, onError }) {
  const t = useT();
  const lang = useLang();
  const [users, setUsers] = useState(null);
  const [form, setForm] = useState(null); // { username, displayName, role }
  const [issued, setIssued] = useState(null); // { name, password } — hiện một lần
  const [notice, setNotice] = useState('');
  const [busy, setBusy] = useState(false);

  const load = useCallback(() => adminApi.users().then(setUsers).catch((e) => onError(e.message)), [onError]);
  useEffect(() => { load(); }, [load]);

  const create = async (e) => {
    e.preventDefault();
    setBusy(true);
    try {
      const { user, password } = await adminApi.createUser(form);
      setIssued({ name: user.username, password });
      setForm(null);
      setNotice('');
      load();
    } catch (err) {
      onError(err.message);
    } finally {
      setBusy(false);
    }
  };

  const reset = async (u) => {
    if (!confirm(t('confirmReset', { name: u.username }))) return;
    try {
      const { password } = await adminApi.resetPassword(u.id);
      setIssued({ name: u.username, password });
      setNotice('');
    } catch (err) {
      onError(err.message);
    }
  };

  const remove = async (u) => {
    const typed = prompt(t('confirmDeleteUser', { name: u.username }));
    if (typed === null) return;
    if (typed.trim().toLowerCase() !== u.username) return setNotice(t('deleteMismatch'));
    try {
      const r = await adminApi.deleteUser(u.id);
      setIssued(null);
      setNotice(t('userDeleted', { name: u.username, c: r.conversations, p: r.projects }));
      load();
    } catch (err) {
      onError(err.message);
    }
  };

  return (
    <>
      <div className="admin-bar">
        {!form && <button className="btn primary" onClick={() => { setForm({ username: '', displayName: '', role: 'user' }); setIssued(null); }}><Icon name="plus" size={15} /> {t('grantAccount')}</button>}
      </div>

      {form && (
        <form className="project-form admin-form" onSubmit={create}>
          <label className="field">
            <span>{t('username')}</span>
            <input autoFocus value={form.username} onChange={(e) => setForm({ ...form, username: e.target.value.toLowerCase() })} placeholder="vd: tanaka" />
          </label>
          <label className="field">
            <span>{t('displayName')}</span>
            <input value={form.displayName} onChange={(e) => setForm({ ...form, displayName: e.target.value })} />
          </label>
          <label className="field">
            <span>{t('role')}</span>
            <select value={form.role} onChange={(e) => setForm({ ...form, role: e.target.value })}>
              <option value="user">{t('roleUser')}</option>
              <option value="admin">{t('roleAdmin')}</option>
            </select>
          </label>
          <div className="form-actions">
            <button type="button" className="btn ghost" onClick={() => setForm(null)}>{t('cancel')}</button>
            <button className="btn primary" disabled={busy || form.username.trim().length < 3}>{t('create')}</button>
          </div>
        </form>
      )}

      {issued && (
        <div className="pw-box" role="status">
          <div>
            <strong>{t('tempPasswordFor', { name: issued.name })}</strong>
            <p className="pw-hint">{t('tempPasswordHint')}</p>
          </div>
          <code className="pw-value">{issued.password}</code>
          <CopyButton text={issued.password} />
          <button className="icon-btn" onClick={() => setIssued(null)} title={t('close')}><Icon name="x" /></button>
        </div>
      )}
      {notice && <p className="empty-note admin-notice">{notice}</p>}

      {!users ? <p className="empty-note">…</p> : (
        <div className="table-wrap">
          <table className="data-table">
            <thead>
              <tr>
                <th>{t('username')}</th><th>{t('displayName')}</th><th>{t('role')}</th><th>{t('createdAt')}</th>
                <th>{t('lastSeen')}</th><th className="num">{t('conversationsCol')}</th><th />
              </tr>
            </thead>
            <tbody>
              {users.map((u) => (
                <tr key={u.id}>
                  <td><strong>{u.username}</strong> {u.id === me.id && <span className="muted">{t('you')}</span>}</td>
                  <td>{u.displayName}</td>
                  <td>{u.role === 'admin' ? t('roleAdmin') : t('roleUser')}</td>
                  <td>{formatDate(u.createdAt, lang)}</td>
                  <td>{u.lastSeenAt ? formatDate(u.lastSeenAt, lang) : t('never')}</td>
                  <td className="num">{u.conversationCount}</td>
                  <td className="row-actions">
                    <button className="btn" onClick={() => reset(u)}>{t('resetPassword')}</button>
                    {u.id !== me.id && <button className="btn danger" onClick={() => remove(u)}><Icon name="trash" size={14} /> {t('delete')}</button>}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </>
  );
}

// ---------- Token ----------

function rangeOf(key) {
  const now = new Date();
  const day = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  if (key === 'today') return day.toISOString();
  if (key === '7') return new Date(day.getTime() - 6 * 86400000).toISOString();
  if (key === '30') return new Date(day.getTime() - 29 * 86400000).toISOString();
  if (key === 'month') return new Date(now.getFullYear(), now.getMonth(), 1).toISOString();
  return null;
}
const RANGES = [['today', 'rangeToday'], ['7', 'range7'], ['30', 'range30'], ['month', 'rangeMonth'], ['all', 'rangeAll']];
const COLS = [
  ['turns', 'colTurns'], ['inputTokens', 'colInput'], ['outputTokens', 'colOutput'], ['cacheReadTokens', 'colCacheRead'],
  ['cacheWriteTokens', 'colCacheWrite'], ['totalTokens', 'colTotal'], ['costUsd', 'colCost'],
];

function useFmt() {
  const lang = useLang();
  const nf = useMemo(() => new Intl.NumberFormat(lang === 'ja' ? 'ja-JP' : 'vi-VN'), [lang]);
  return {
    n: (v) => (v == null ? '—' : nf.format(v)),
    usd: (v) => (v == null ? '—' : `$${Number(v).toFixed(v < 1 ? 4 : 2)}`),
    date: (iso) => (iso ? formatDate(iso, lang) : '—'),
  };
}

function UsageTab({ onError }) {
  const t = useT();
  const fmt = useFmt();
  const [range, setRange] = useState('30');
  const [data, setData] = useState(null);
  const [sort, setSort] = useState({ key: 'totalTokens', dir: -1 });
  const [open, setOpen] = useState(null); // userId đang xem chi tiết

  useEffect(() => {
    setData(null);
    adminApi.usage(rangeOf(range)).then(setData).catch((e) => onError(e.message));
  }, [range, onError]);

  const rows = useMemo(() => {
    const list = [...(data?.users ?? [])];
    list.sort((a, b) => {
      const va = sort.key === 'name' ? (a.username ?? '') : a[sort.key] ?? 0;
      const vb = sort.key === 'name' ? (b.username ?? '') : b[sort.key] ?? 0;
      return (va < vb ? -1 : va > vb ? 1 : 0) * sort.dir;
    });
    return list;
  }, [data, sort]);

  const head = (key, label, num = true) => (
    <th className={`${num ? 'num' : ''} sortable`} onClick={() => setSort((s) => ({ key, dir: s.key === key ? -s.dir : -1 }))}>
      {t(label)}{sort.key === key ? (sort.dir < 0 ? ' ↓' : ' ↑') : ''}
    </th>
  );

  return (
    <>
      <div className="admin-bar">
        <div className="seg-tabs small" role="group">
          {RANGES.map(([k, label]) => <button key={k} className={range === k ? 'active' : ''} onClick={() => setRange(k)}>{t(label)}</button>)}
        </div>
      </div>
      <p className="usage-note">{t('usageNote')}</p>
      {!data ? <p className="empty-note">…</p> : rows.length === 0 ? <p className="empty-note">{t('noUsage')}</p> : (
        <div className="table-wrap">
          <table className="data-table">
            <thead>
              <tr>
                {head('name', 'colUser', false)}
                {COLS.map(([k, l]) => <Fragment key={k}>{head(k, l)}</Fragment>)}
                {head('lastAt', 'colLast')}
              </tr>
            </thead>
            <tbody>
              {rows.map((u) => (
                <Fragment key={u.userId}>
                  <tr className={`clickable ${open === u.userId ? 'open' : ''}`} onClick={() => setOpen(open === u.userId ? null : u.userId)}>
                    <td>
                      <Icon name="chevron" size={13} className={`row-caret ${open === u.userId ? 'open' : ''}`} />
                      <strong>{u.displayName || u.username || u.userId}</strong>
                      {u.deleted && <span className="muted"> {t('deletedUser')}</span>}
                      {u.legacyTurns > 0 && <span className="muted"> · {u.legacyTurns} {t('legacyNote')}</span>}
                    </td>
                    {COLS.map(([k]) => <td key={k} className="num">{k === 'costUsd' ? fmt.usd(u[k]) : fmt.n(u[k])}</td>)}
                    <td className="num">{fmt.date(u.lastAt)}</td>
                  </tr>
                  {open === u.userId && (
                    <tr className="detail-row">
                      <td colSpan={COLS.length + 2}><UserDetail user={u} from={rangeOf(range)} onError={onError} /></td>
                    </tr>
                  )}
                </Fragment>
              ))}
            </tbody>
            <tfoot>
              <tr>
                <td><strong>{t('total')}</strong></td>
                {COLS.map(([k]) => <td key={k} className="num"><strong>{k === 'costUsd' ? fmt.usd(data.total[k]) : fmt.n(data.total[k])}</strong></td>)}
                <td />
              </tr>
            </tfoot>
          </table>
        </div>
      )}
    </>
  );
}

function UserDetail({ user, from, onError }) {
  const t = useT();
  const fmt = useFmt();
  const [turns, setTurns] = useState(null);
  useEffect(() => {
    adminApi.userUsage(user.userId, from).then(setTurns).catch((e) => onError(e.message));
  }, [user.userId, from, onError]);
  const statusLabel = { done: t('statusDone'), stopped: t('statusStopped'), error: t('statusError') };

  return (
    <div className="usage-detail">
      <h3 className="section-title">{t('byModel')}</h3>
      <table className="data-table compact">
        <thead><tr><th>{t('colModel')}</th>{COLS.map(([k, l]) => <th key={k} className="num">{t(l)}</th>)}</tr></thead>
        <tbody>
          {Object.entries(user.models).map(([m, v]) => (
            <tr key={m}><td>{m}</td>{COLS.map(([k]) => <td key={k} className="num">{k === 'costUsd' ? fmt.usd(v[k]) : fmt.n(v[k])}</td>)}</tr>
          ))}
        </tbody>
      </table>
      <h3 className="section-title">{t('turnsOf', { name: user.displayName || user.username || '' })}</h3>
      {!turns ? <p className="empty-note">…</p> : (
        <table className="data-table compact">
          <thead>
            <tr>
              <th>{t('colTime')}</th><th>{t('colModel')}</th><th>Effort</th><th className="num">{t('colInput')}</th><th className="num">{t('colOutput')}</th>
              <th className="num">{t('colCacheRead')}</th><th className="num">{t('colCacheWrite')}</th><th className="num">{t('colCost')}</th><th>{t('colStatus')}</th>
            </tr>
          </thead>
          <tbody>
            {turns.map((e, i) => (
              <tr key={i}>
                <td>{fmt.date(e.ts)}</td><td>{e.model}</td><td>{e.effort ?? '—'}</td>
                <td className="num">{fmt.n(e.inputTokens)}</td><td className="num">{fmt.n(e.outputTokens)}</td>
                <td className="num">{fmt.n(e.cacheReadTokens)}</td><td className="num">{fmt.n(e.cacheWriteTokens)}</td>
                <td className="num">{fmt.usd(e.costUsd)}</td>
                <td>
                  {statusLabel[e.status] ?? e.status}
                  {e.legacy && <span className="muted"> · {t('legacyNote')}</span>}
                  {e.partial && <span className="muted"> · {t('partialNote')}</span>}
                  {e.includesEarlier && <span className="muted"> · {t('earlierNote')}</span>}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}
