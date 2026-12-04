import { useEffect, useState } from 'react';
import { shuseiListsApi } from '../api.js';
import { formatDate, useLang, useT } from '../i18n.js';
import { Icon } from './icons.jsx';

// Lịch sử List đã nạp của hệ 万代 (người dùng 2026-11-17): kho chia theo tuần (35w, 36w, 37w…), chung mọi tài khoản.
// Mỗi List (A, B…) của tuần = ラフリスト đầy đủ + các 修正リスト 「差分のみ」 áp theo SP; bản nạp sau đè lên bản cũ.
// #/shusei/lists = mọi tuần; #/shusei/lists/<năm>-<tuần>w = các file của tuần đó, theo từng List.

const STATUS = { base: 'slhBase', applied: 'slhApplied', pending: 'slhPending', superseded: 'slhSuperseded' };

function marksText(m) {
  if (!m) return '';
  return [['○', m.add], ['△', m.chg], ['×', m.del]].filter(([, n]) => n > 0).map(([s, n]) => `${s}${n}`).join(' ');
}

function WeekDetail({ weekKey, onError }) {
  const t = useT();
  const lang = useLang();
  const [h, setH] = useState(null);
  useEffect(() => {
    setH(null);
    shuseiListsApi.history(weekKey).then(setH).catch((e) => onError(e.message));
  }, [weekKey]);
  if (h === null) return <p className="thinking shimmer">…</p>;
  if (!h.found) return <p className="empty-note">{t('slhEmptyWeek', { week: weekKey })}</p>;
  return (
    <>
      {h.tags.map((tag) => {
        const files = h.files.filter((f) => f.tag === tag.tag);
        return (
          <section key={tag.tag} className="slh-tag">
            <h2 className="section-title">
              {t('slhListTitle', { tag: tag.tag })}
              {tag.orikomi && <span className="slh-sub">{t('slhOrikomi', { d: `${tag.orikomi.slice(0, 2)}/${tag.orikomi.slice(2)}` })}</span>}
            </h2>
            <p className="list-history-summary">
              {tag.headSp != null
                ? t('slhNow', { sp: tag.headSp, time: tag.headTime || '—', rows: tag.rowsNow ?? '—' })
                : t('slhNoBase')}
              {tag.pending > 0 && <span className="slh-warn"> · {t('slhPendingN', { n: tag.pending })}</span>}
            </p>
            <div className="list-history-wrap">
              <table className="list-history">
                <thead>
                  <tr>
                    <th>{t('lhFile')}</th>
                    <th>{t('slhKind')}</th>
                    <th className="num">SP</th>
                    <th className="num">{t('slhRows')}</th>
                    <th>{t('slhStatus')}</th>
                    <th>{t('lhAdded')}</th>
                  </tr>
                </thead>
                <tbody>
                  {files.map((f) => (
                    <tr key={`${f.name}-${f.addedAt}`} className={`slh-${f.status}`}>
                      <td className="slh-name">{f.name}</td>
                      <td className="nowrap">{t(f.kind === 'diff' ? 'slhDiff' : 'slhFull')}</td>
                      <td className="num nowrap">{f.kind === 'diff' ? `${f.spCompare} → ${f.spNow}` : f.spNow}</td>
                      <td className="num nowrap">{f.kind === 'diff' ? marksText(f.marks) || f.rows : f.rows}</td>
                      <td>
                        <span className={`slh-status slh-status-${f.status}`}>{t(STATUS[f.status] ?? 'slhApplied')}</span>
                        {f.statusNote && <div className="slh-note">{f.statusNote}</div>}
                      </td>
                      <td className="nowrap">{formatDate(f.addedAt, lang)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </section>
        );
      })}
      {[['slhReplaced', h.replaced], ['lhRemoved', h.removed]].map(([key, items]) => items.length > 0 && (
        <div key={key}>
          <h3 className="section-title">{t(key)} <span className="count">{items.length}</span></h3>
          <ul className="list-history-marks">
            {items.map((m, i) => (
              <li key={i}>
                <span className="report-name">{m.tag ? `List ${m.tag} · ` : ''}{m.name}</span>
                <span className="report-meta">{m.at ? formatDate(m.at, lang) : ''}{m.reason ? ` · ${m.reason}` : ''}</span>
              </li>
            ))}
          </ul>
        </div>
      ))}
    </>
  );
}

export function ShuseiListHistoryPage({ weekKey, onNavigate, onError }) {
  const t = useT();
  const lang = useLang();
  const [weeks, setWeeks] = useState(null);
  useEffect(() => {
    if (!weekKey) shuseiListsApi.weeks().then(setWeeks).catch((e) => onError(e.message));
  }, [weekKey]);
  const weekLabel = (key) => key.replace(/^(\d{4})-(\d+)w$/, '$2w ($1)');
  return (
    <div className="page">
      <div className="page-inner list-history-page">
        {weekKey ? (
          <>
            <button className="link-btn back-link" onClick={() => onNavigate('#/shusei/lists')}>
              <Icon name="right" size={14} className="flip" />{t('slhAllWeeks')}
            </button>
            <h1 className="page-title">{t('slhWeekTitle', { week: weekLabel(weekKey) })}</h1>
            <p className="msg-note">{t('slhRule')}</p>
            <WeekDetail weekKey={weekKey} onError={onError} />
          </>
        ) : (
          <>
            <h1 className="page-title">{t('slhPage')}</h1>
            <p className="msg-note">{t('slhShared')}</p>
            {weeks === null && <p className="thinking shimmer">…</p>}
            {weeks?.length === 0 && <p className="empty-note">{t('noListIssues')}</p>}
            {weeks?.length > 0 && (
              <div className="list-history-wrap">
                <table className="list-history list-history-issues">
                  <thead>
                    <tr><th>{t('slhWeek')}</th><th>{t('slhLists')}</th><th className="num">{t('lhFiles')}</th><th>{t('lhUpdated')}</th></tr>
                  </thead>
                  <tbody>
                    {weeks.map((w) => (
                      <tr key={w.key} onClick={() => onNavigate(`#/shusei/lists/${w.key}`)}>
                        <td><button className="link-btn">{weekLabel(w.key)}</button></td>
                        <td>
                          {w.tags.map((x) => (
                            <span key={x.tag} className={`slh-chip ${x.pending > 0 || x.headSp == null ? 'warn' : ''}`}>
                              {x.tag}{x.headSp != null ? ` · SP${x.headSp}` : ''}{x.rowsNow != null ? ` · ${x.rowsNow}` : ''}
                            </span>
                          ))}
                        </td>
                        <td className="num">{w.files}</td>
                        <td className="nowrap">{formatDate(w.updatedAt, lang)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
}
