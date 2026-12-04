import { useEffect, useState } from 'react';
import { listsApi } from '../api.js';
import { formatDate, useLang, useT } from '../i18n.js';
import { Icon } from './icons.jsx';
import { Modal } from './Outputs.jsx';

// Lịch sử List đã nạp (list-db, kho chung mọi tài khoản). Chỉ tên file và lúc nạp (người dùng 2026-10-29: không cần
// cột trùng). Xem được từ thanh bên (#/lists, không cần project) và từ nút trong trang project theo kỳ.

// Tên project theo kỳ 「1031号」 → 「1031」; tên khác → null (ẩn nút lịch sử List).
export const issueOfName = (name) => /^(\d{3,4})号/.exec(String(name ?? '').trim())?.[1] ?? null;

function ListHistoryTable({ issue, onError }) {
  const t = useT();
  const lang = useLang();
  const [h, setH] = useState(null);
  useEffect(() => {
    setH(null);
    listsApi.history(issue).then(setH).catch((e) => onError(e.message));
  }, [issue]);
  if (h === null) return <p className="thinking shimmer">…</p>;
  if (!h.found) return <p className="empty-note">{t('listHistoryEmpty', { issue })}</p>;
  return (
    <>
      <p className="list-history-summary">{t('listHistoryFiles', { n: h.sources.length })}</p>
      <div className="list-history-wrap">
        <table className="list-history">
          <thead>
            <tr><th>{t('lhFile')}</th><th>{t('lhAdded')}</th></tr>
          </thead>
          <tbody>
            {h.sources.map((s) => (
              <tr key={`${s.printKey}-${s.name}`}>
                <td>{s.name}</td>
                <td className="nowrap">{formatDate(s.addedAt, lang)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {[['lhRejected', h.rejected], ['lhRemoved', h.removed]].map(([key, items]) => items.length > 0 && (
        <div key={key}>
          <h3 className="section-title">{t(key)} <span className="count">{items.length}</span></h3>
          <ul className="list-history-marks">
            {items.map((m, i) => (
              <li key={i}>
                <span className="report-name">{m.name}</span>
                <span className="report-meta">{m.at ? formatDate(m.at, lang) : ''}{m.reason ? ` · ${m.reason}` : ''}</span>
              </li>
            ))}
          </ul>
        </div>
      ))}
    </>
  );
}

export function ListHistoryModal({ issue, onClose, onError }) {
  const t = useT();
  return (
    <Modal title={t('listHistoryTitle', { issue })} onClose={onClose}>
      <ListHistoryTable issue={issue} onError={onError} />
    </Modal>
  );
}

// Trang #/lists: mọi kỳ đã có List lưu; #/lists/<kỳ>: các file List của kỳ đó.
export function ListHistoryPage({ issue, onNavigate, onError }) {
  const t = useT();
  const lang = useLang();
  const [issues, setIssues] = useState(null);
  useEffect(() => {
    if (!issue) listsApi.issues().then(setIssues).catch((e) => onError(e.message));
  }, [issue]);
  return (
    <div className="page">
      <div className="page-inner list-history-page">
        {issue ? (
          <>
            <button className="link-btn back-link" onClick={() => onNavigate('#/lists')}>
              <Icon name="right" size={14} className="flip" />{t('allIssues')}
            </button>
            <h1 className="page-title">{t('listHistoryTitle', { issue })}</h1>
            <ListHistoryTable issue={issue} onError={onError} />
          </>
        ) : (
          <>
            <h1 className="page-title">{t('listHistoryPage')}</h1>
            <p className="msg-note">{t('listHistoryShared')}</p>
            {issues === null && <p className="thinking shimmer">…</p>}
            {issues?.length === 0 && <p className="empty-note">{t('noListIssues')}</p>}
            {issues?.length > 0 && (
              <div className="list-history-wrap">
                <table className="list-history list-history-issues">
                  <thead>
                    <tr><th>{t('lhIssue')}</th><th className="num">{t('lhFiles')}</th><th>{t('lhUpdated')}</th></tr>
                  </thead>
                  <tbody>
                    {issues.map((x) => (
                      <tr key={x.issue} onClick={() => onNavigate(`#/lists/${x.issue}`)}>
                        <td><button className="link-btn">{x.issue}号</button></td>
                        <td className="num">{x.files}</td>
                        <td className="nowrap">{formatDate(x.updatedAt, lang)}</td>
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
