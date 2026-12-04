import { useEffect, useRef, useState } from 'react';
import { formatSize } from '../api.js';
import { useLang, useT } from '../i18n.js';
import { Icon, Spinner } from './icons.jsx';

let seq = 0;

// Menu bật lên dùng chung: đóng khi bấm ra ngoài hoặc Esc.
export function usePopover() {
  const [open, setOpen] = useState(false);
  const ref = useRef(null);
  useEffect(() => {
    if (!open) return;
    const close = (e) => !ref.current?.contains(e.target) && setOpen(false);
    const esc = (e) => e.key === 'Escape' && setOpen(false);
    document.addEventListener('mousedown', close);
    document.addEventListener('keydown', esc);
    return () => {
      document.removeEventListener('mousedown', close);
      document.removeEventListener('keydown', esc);
    };
  }, [open]);
  return { open, setOpen, ref };
}

// Chọn model và mức effort. Chỉ hiện các mức effort mà Claude CLI báo là model đang chọn hỗ trợ.
function ModelPicker({ config, model, onModel, effort, onEffort }) {
  const t = useT();
  const lang = useLang();
  const { open, setOpen, ref } = usePopover();
  const current = config?.models.find((m) => m.id === model);
  const hint = (m) => (typeof m.hint === 'object' ? m.hint[lang] ?? m.hint.vi : m.hint);
  const efforts = current?.efforts ?? [];
  return (
    <div className="popover-anchor" ref={ref}>
      <button type="button" className="model-btn" disabled={!config} onClick={() => setOpen((o) => !o)} aria-haspopup="listbox" aria-expanded={open}>
        {current?.label ?? model ?? '…'}
        {effort && efforts.includes(effort) && <span className="model-effort">{effort}</span>}
        <Icon name="chevron" size={14} />
      </button>
      {open && (
        <div className="menu menu-right" role="dialog">
          <ul role="listbox">
            {config.models.map((m) => (
              <li key={m.id}>
                <button type="button" role="option" aria-selected={m.id === model} className={m.id === model ? 'active' : ''} onClick={() => onModel(m.id)}>
                  <span className="menu-name">{m.label}</span>
                  {hint(m) && <span className="menu-hint">{hint(m)}</span>}
                  {m.id === model && <Icon name="check" size={16} className="menu-check" />}
                </button>
              </li>
            ))}
          </ul>
          {efforts.length > 0 && (
            <div className="effort-block">
              <div className="menu-title">{t('effortTitle')}</div>
              <div className="effort-seg" role="radiogroup" aria-label={t('effortTitle')}>
                {efforts.map((e) => (
                  <button key={e} type="button" role="radio" aria-checked={effort === e} className={effort === e ? 'active' : ''} onClick={() => onEffort(e)}>
                    {e}
                  </button>
                ))}
              </div>
              <p className="effort-hint">{t('effortHint')}</p>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

// Prompt tiếng Nhật hiện trước, tiếng Việt ngay sau, với mọi ngôn ngữ giao diện (người dùng chốt 2026-11-05).
export function japaneseFirst(prompts) {
  return [...prompts.filter((p) => p.lang === 'ja'), ...prompts.filter((p) => p.lang !== 'ja')];
}

// 「Chọn chức năng」: chỉ hiện tên chức năng (không đường dẫn, không câu lệnh); chọn → thẻ chức năng trong ô gõ.
function PromptPicker({ prompts, selected, onPick }) {
  const t = useT();
  const { open, setOpen, ref } = usePopover();
  const item = (p) => (
    <li key={p.file}>
      <button type="button" className={selected === p.file ? 'active' : ''} onClick={() => { onPick(p); setOpen(false); }}>
        <span className="menu-name">{p.label}</span>
      </button>
    </li>
  );
  return (
    <div className="popover-anchor" ref={ref}>
      <button type="button" className="chip-btn" onClick={() => setOpen((o) => !o)} aria-haspopup="menu" aria-expanded={open} title={t('promptsTitle')}>
        <Icon name="check" size={16} />
        <span>{t('prompts')}</span>
      </button>
      {open && (
        <div className="menu menu-left menu-wide" role="menu">
          <div className="menu-title">{t('promptsTitle')}</div>
          {prompts.length === 0 && <p className="menu-empty">{t('promptsEmpty')}</p>}
          <ul>{japaneseFirst(prompts).map(item)}</ul>
        </div>
      )}
    </div>
  );
}

// Chỉ đổi ngôn ngữ giao diện. Ngôn ngữ báo cáo do prompt quyết định.
export function LangToggle({ lang, onLang }) {
  const t = useT();
  return (
    <div className="lang-toggle" role="group" aria-label={t('langTitle')} title={t('langTitle')}>
      {[['vi', 'VI'], ['ja', 'JA']].map(([id, label]) => (
        <button key={id} type="button" className={lang === id ? 'active' : ''} aria-pressed={lang === id} onClick={() => onLang(id)}>{label}</button>
      ))}
    </div>
  );
}

function AutoApproveToggle({ on, onChange }) {
  const t = useT();
  return (
    <button
      type="button"
      className={`chip-btn auto-toggle ${on ? 'on' : ''}`}
      aria-pressed={on}
      title={on ? t('autoOnTitle') : t('autoOffTitle')}
      onClick={() => onChange(!on)}
    >
      <Icon name="shield" size={15} />
      <span>{on ? t('autoOn') : t('autoOff')}</span>
    </button>
  );
}

export default function Composer({ config, prompts = [], onLang, model, onModel, effort, onEffort, autoApprove, onAutoApprove, onSend, onStop, busy, running, autoFocus, placeholder }) {
  const t = useT();
  const lang = useLang();
  const [text, setText] = useState('');
  // Chức năng đã chọn ({ file, label, … } của /api/prompts); server ghép câu lệnh khi gửi.
  const [feature, setFeature] = useState(null);
  const [files, setFiles] = useState([]);
  const [dragging, setDragging] = useState(false);
  const taRef = useRef(null);
  const inputRef = useRef(null);

  // Chép FileList thành mảng NGAY: FileList của <input> bị xoá khi đặt value = '' (và dataTransfer bị
  // xoá sau sự kiện drop), còn hàm cập nhật state có thể chạy trễ → nếu đọc trễ sẽ ra danh sách rỗng.
  const addFiles = (list) => {
    const added = Array.from(list ?? []).map((file) => ({ key: ++seq, file, progress: null }));
    if (added.length) setFiles((fs) => [...fs, ...added]);
  };
  const pickFeature = (p) => {
    setFeature(p && p.file ? { file: p.file, label: p.label } : null);
    taRef.current?.focus();
  };

  useEffect(() => {
    const ta = taRef.current;
    if (!ta) return;
    ta.style.height = 'auto';
    ta.style.height = `${Math.min(ta.scrollHeight, 280)}px`;
  }, [text]);

  useEffect(() => {
    const onPreset = (e) => pickFeature(e.detail);
    let depth = 0;
    const hasFiles = (e) => [...(e.dataTransfer?.types ?? [])].includes('Files');
    const enter = (e) => { if (hasFiles(e)) { depth++; setDragging(true); } };
    const leave = (e) => { if (hasFiles(e) && --depth <= 0) { depth = 0; setDragging(false); } };
    const over = (e) => hasFiles(e) && e.preventDefault();
    const drop = (e) => {
      if (!hasFiles(e)) return;
      e.preventDefault();
      depth = 0;
      setDragging(false);
      addFiles(e.dataTransfer.files);
    };
    window.addEventListener('preset', onPreset);
    window.addEventListener('dragenter', enter);
    window.addEventListener('dragleave', leave);
    window.addEventListener('dragover', over);
    window.addEventListener('drop', drop);
    return () => {
      window.removeEventListener('preset', onPreset);
      window.removeEventListener('dragenter', enter);
      window.removeEventListener('dragleave', leave);
      window.removeEventListener('dragover', over);
      window.removeEventListener('drop', drop);
    };
  }, []);

  const canSend = !busy && !running && (text.trim() || files.length || feature);

  const submit = async () => {
    if (!canSend) return;
    const payload = files.map((f) => ({
      file: f.file,
      onProgress: (p) => setFiles((fs) => fs.map((x) => (x.key === f.key ? { ...x, progress: p } : x))),
    }));
    await onSend(text.trim(), payload, feature?.file ?? null);
    setText('');
    setFiles([]);
    setFeature(null);
  };

  return (
    <>
      {dragging && (
        <div className="drop-overlay">
          <div className="drop-card"><Icon name="clip" size={28} />{t('dropHere')}</div>
        </div>
      )}
      <form className="composer" onSubmit={(e) => { e.preventDefault(); submit(); }}>
        {(files.length > 0 || feature) && (
          <div className="file-chips">
            {feature && (
              <div className="file-chip feature-chip">
                <span className="file-chip-icon"><Icon name="check" size={16} /></span>
                <span className="file-chip-body">
                  <span className="file-chip-name" title={feature.label}>{feature.label}</span>
                  <span className="file-chip-meta">{t('featureChip')}</span>
                </span>
                {!busy && (
                  <button type="button" className="icon-btn sm" title={t('featureRemove')} onClick={() => setFeature(null)}>
                    <Icon name="x" size={14} />
                  </button>
                )}
              </div>
            )}
            {files.map((f) => (
              <div key={f.key} className="file-chip">
                <span className="file-chip-icon">{f.file.name.split('.').pop().slice(0, 4).toUpperCase()}</span>
                <span className="file-chip-body">
                  <span className="file-chip-name" title={f.file.name}>{f.file.name}</span>
                  <span className="file-chip-meta">
                    {f.progress != null && f.progress < 1 ? t('uploading', { p: Math.round(f.progress * 100) }) : formatSize(f.file.size)}
                  </span>
                </span>
                {!busy && (
                  <button type="button" className="icon-btn sm" title={t('removeFile')} onClick={() => setFiles((fs) => fs.filter((x) => x.key !== f.key))}>
                    <Icon name="x" size={14} />
                  </button>
                )}
              </div>
            ))}
          </div>
        )}
        <textarea
          ref={taRef}
          rows={1}
          value={text}
          autoFocus={autoFocus}
          placeholder={running ? t('placeholderRunning') : placeholder ?? t('placeholder')}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              submit();
            }
          }}
          onPaste={(e) => e.clipboardData.files.length && (e.preventDefault(), addFiles(e.clipboardData.files))}
        />
        <div className="composer-bar">
          <input ref={inputRef} type="file" multiple hidden onChange={(e) => { addFiles(e.target.files); e.target.value = ''; }} />
          <button type="button" className="icon-btn outline" title={t('attach')} onClick={() => inputRef.current.click()} disabled={busy}>
            <Icon name="clip" />
          </button>
          <PromptPicker prompts={prompts} selected={feature?.file} onPick={pickFeature} />
          {onAutoApprove && <AutoApproveToggle on={autoApprove} onChange={onAutoApprove} />}
          <div className="spacer" />
          <ModelPicker config={config} model={model} onModel={onModel} effort={effort} onEffort={onEffort} />
          {running ? (
            <button type="button" className="send-btn stop" onClick={onStop} title={t('stop')}>
              <Icon name="stop" size={16} />
            </button>
          ) : (
            <button type="submit" className="send-btn" disabled={!canSend} title={t('send')}>
              {busy ? <Spinner /> : <Icon name="up" />}
            </button>
          )}
        </div>
      </form>
    </>
  );
}
