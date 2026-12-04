import { useState } from 'react';
import { useT } from '../i18n.js';
import { Icon } from './icons.jsx';

function QuestionForm({ questions, onAnswer }) {
  const t = useT();
  const [picked, setPicked] = useState({});
  const [other, setOther] = useState({});

  const toggle = (q, label) =>
    setPicked((p) => {
      const cur = p[q.question] ?? [];
      if (!q.multiSelect) return { ...p, [q.question]: [label] };
      return { ...p, [q.question]: cur.includes(label) ? cur.filter((x) => x !== label) : [...cur, label] };
    });

  const answers = Object.fromEntries(
    questions.map((q) => {
      const vals = [...(picked[q.question] ?? [])];
      if (other[q.question]?.trim()) vals.push(other[q.question].trim());
      return [q.question, vals.join(', ')];
    }),
  );
  const complete = questions.every((q) => answers[q.question]);

  return (
    <>
      {questions.map((q) => (
        <fieldset key={q.question} className="question">
          <legend>{q.question}</legend>
          <div className="question-options">
            {q.options?.map((o) => {
              const on = (picked[q.question] ?? []).includes(o.label);
              return (
                <button key={o.label} type="button" className={`option ${on ? 'on' : ''}`} onClick={() => toggle(q, o.label)} aria-pressed={on}>
                  <span className="option-label">{o.label}</span>
                  {o.description && <span className="option-desc">{o.description}</span>}
                </button>
              );
            })}
          </div>
          <input
            className="question-other"
            placeholder={t('other')}
            value={other[q.question] ?? ''}
            onChange={(e) => setOther((o) => ({ ...o, [q.question]: e.target.value }))}
          />
        </fieldset>
      ))}
      <div className="perm-actions">
        <button className="btn ghost" onClick={() => onAnswer({ decision: 'deny' })}>{t('skip')}</button>
        <button className="btn primary" disabled={!complete} onClick={() => onAnswer({ decision: 'allow', answers })}>{t('answer')}</button>
      </div>
    </>
  );
}

export default function PermissionPanel({ permission, onAnswer, onAllowAll }) {
  const t = useT();
  const [sent, setSent] = useState(false);
  const answer = (body) => {
    setSent(true);
    onAnswer(body);
  };
  const { kind, toolName, input } = permission;

  if (kind === 'question') {
    return (
      <div className="perm-panel">
        <div className="perm-title"><Icon name="question" />{t('needAnswer')}</div>
        <QuestionForm questions={input.questions ?? []} onAnswer={answer} />
      </div>
    );
  }

  const detail = input.command ?? input.file_path ?? input.url ?? JSON.stringify(input, null, 2);
  return (
    <div className="perm-panel">
      <div className="perm-title"><Icon name="shield" />{t('wantsTool')} <code>{toolName}</code></div>
      {input.description && <p className="perm-desc">{input.description}</p>}
      <pre className="perm-detail">{detail}</pre>
      <div className="perm-actions">
        <button className="btn ghost" disabled={sent} onClick={() => answer({ decision: 'deny' })}>{t('deny')}</button>
        <button className="btn" disabled={sent} onClick={() => answer({ decision: 'always' })}>{t('always', { tool: toolName })}</button>
        {onAllowAll && (
          <button className="btn" disabled={sent} onClick={() => { setSent(true); onAllowAll(); }}>
            <Icon name="shield" size={15} />{t('allowAll')}
          </button>
        )}
        <button className="btn primary" disabled={sent} onClick={() => answer({ decision: 'allow' })} autoFocus>{t('allow')}</button>
      </div>
    </div>
  );
}
