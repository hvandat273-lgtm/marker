import { useEffect, useState } from 'react';
import { api, fileUrl, formatSize } from '../api.js';
import { useT } from '../i18n.js';
import { Icon } from './icons.jsx';
import Markdown from './Markdown.jsx';

const IMG = /\.(png|jpe?g|webp)$/i;

export function Modal({ title, onClose, children, wide }) {
  const t = useT();
  useEffect(() => {
    const onKey = (e) => e.key === 'Escape' && onClose();
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, [onClose]);
  return (
    <div className="modal-scrim" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className={`modal ${wide ? 'wide' : ''}`} role="dialog" aria-modal="true" aria-label={title}>
        <div className="modal-head">
          <h2>{title}</h2>
          <button className="icon-btn" onClick={onClose} title={t('close')}><Icon name="x" /></button>
        </div>
        <div className="modal-body">{children}</div>
      </div>
    </div>
  );
}

// Xem một file báo cáo .md (giữ xuống dòng đơn như báo cáo flyer-check).
export function ReportModal({ path, title, onClose }) {
  const t = useT();
  const [text, setText] = useState(null);
  const [err, setErr] = useState('');
  useEffect(() => {
    fetch(fileUrl(path)).then((r) => (r.ok ? r.text() : Promise.reject(new Error(`HTTP ${r.status}`)))).then(setText).catch((e) => setErr(e.message));
  }, [path]);
  return (
    <Modal title={title} onClose={onClose} wide>
      <div className="modal-actions">
        <a className="btn" href={fileUrl(path, true)}><Icon name="download" size={15} />{t('download')}</a>
      </div>
      {err ? <p className="msg-error">{err}</p> : text == null ? <p className="thinking shimmer">{t('loadingReport')}</p> : <Markdown text={text} breaks />}
    </Modal>
  );
}

function ImagesModal({ files, onClose }) {
  const t = useT();
  const shown = files.slice(0, 300);
  return (
    <Modal title={t('imagesTitle', { n: files.length })} onClose={onClose} wide>
      {files.length > shown.length && <p className="msg-note">{t('imagesShown', { a: shown.length, b: files.length })}</p>}
      <div className="img-grid">
        {shown.map((f) => (
          <a key={f.path} href={fileUrl(f.path)} target="_blank" rel="noreferrer" className="img-cell" title={f.rel}>
            <img src={fileUrl(f.path)} loading="lazy" alt={f.rel} />
            <span>{f.rel.split('/').pop()}</span>
          </a>
        ))}
      </div>
    </Modal>
  );
}

export function JobCard({ job }) {
  const t = useT();
  const [modal, setModal] = useState(null);
  const [showAll, setShowAll] = useState(false);
  const reports = job.files.filter((f) => /\.md$/i.test(f.rel));
  const pdfs = job.files.filter((f) => /\.pdf$/i.test(f.rel));
  const images = job.files.filter((f) => IMG.test(f.rel));
  const incomplete = job.files.some((f) => f.rel.startsWith('診断/'));

  return (
    <div className="job-card">
      <div className="job-head">
        <span className="job-icon"><Icon name="folder" size={18} /></span>
        <div className="job-title">
          <strong>{job.name}</strong>
          <span>{t('filesN', { n: job.files.length })}</span>
        </div>
        <button className="btn ghost" onClick={() => api.openFolder(job.dir)} title={job.dir}>
          <Icon name="external" size={15} />{t('openFolder')}
        </button>
      </div>
      {incomplete && (
        <div className="msg-error"><Icon name="alert" size={16} /><span>{t('incomplete')}</span></div>
      )}
      <div className="job-actions">
        {reports.map((f) => (
          <button key={f.path} className="job-file" onClick={() => setModal({ type: 'report', file: f })}>
            <Icon name="doc" size={16} />
            <span className="job-file-name">{f.rel.split('/').pop()}</span>
            <span className="job-file-kind">{t('report')}</span>
          </button>
        ))}
        {pdfs.map((f) => (
          <a key={f.path} className="job-file" href={fileUrl(f.path)} target="_blank" rel="noreferrer">
            <Icon name="file" size={16} />
            <span className="job-file-name">{f.rel.split('/').pop()}</span>
            <span className="job-file-kind">PDF</span>
          </a>
        ))}
        {images.length > 0 && (
          <button className="job-file" onClick={() => setModal({ type: 'images' })}>
            <Icon name="image" size={16} />
            <span className="job-file-name">{t('images')}</span>
            <span className="job-file-kind">{t('imagesN', { n: images.length })}</span>
          </button>
        )}
      </div>
      <button className="link-btn" onClick={() => setShowAll((s) => !s)}>
        <Icon name={showAll ? 'chevron' : 'right'} size={14} />{t('allFiles')}
      </button>
      {showAll && (
        <ul className="file-tree">
          {job.files.map((f) => (
            <li key={f.path}>
              <a href={fileUrl(f.path, !/\.(md|pdf|png|jpe?g|webp|txt|log|json)$/i.test(f.rel))} target="_blank" rel="noreferrer">{f.rel}</a>
              <span>{formatSize(f.size)}</span>
            </li>
          ))}
        </ul>
      )}
      {modal?.type === 'report' && <ReportModal path={modal.file.path} title={modal.file.rel.split('/').pop()} onClose={() => setModal(null)} />}
      {modal?.type === 'images' && <ImagesModal files={images} onClose={() => setModal(null)} />}
    </div>
  );
}

export default function Outputs({ outputs }) {
  const t = useT();
  return (
    <div className="outputs">
      <div className="outputs-title">{t('resultsTitle')}</div>
      {outputs.map((job) => <JobCard key={job.dir} job={job} />)}
    </div>
  );
}
