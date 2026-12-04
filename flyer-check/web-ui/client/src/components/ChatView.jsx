import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { formatSize } from '../api.js';
import { useT } from '../i18n.js';
import { Icon, Spinner } from './icons.jsx';
import Markdown from './Markdown.jsx';
import Outputs from './Outputs.jsx';

const base = (p) => String(p ?? '').split(/[\\/]/).pop();

function toolLabel(t, name, input = {}) {
  switch (name) {
    case 'Bash':
    case 'PowerShell': {
      const cmd = String(input.command ?? '');
      const fc = cmd.match(/flyer-check(?:\.exe|\.cmd)?"?\s+([\w-]+)/i);
      if (fc) return { icon: 'terminal', text: t('runFlyer', { cmd: fc[1] }) + (/--ai-review/.test(cmd) ? t('withAi') : '') };
      if (/cargo\s+build/.test(cmd)) return { icon: 'terminal', text: t('rebuild') };
      return { icon: 'terminal', text: input.description || cmd.split('\n')[0].slice(0, 90) };
    }
    case 'Read': return { icon: 'file', text: t('readFile', { f: base(input.file_path) }) + (input.pages ? t('pages', { p: input.pages }) : '') };
    case 'Write': return { icon: 'pencil', text: t('writeFile', { f: base(input.file_path) }) };
    case 'Edit': return { icon: 'pencil', text: t('editFile', { f: base(input.file_path) }) };
    case 'Glob': return { icon: 'search', text: t('findFile', { p: input.pattern ?? '' }) };
    case 'Grep': return { icon: 'search', text: t('grep', { p: input.pattern ?? '' }) };
    case 'Skill': return { icon: 'doc', text: t('skill', { s: input.skill ?? '' }) };
    case 'Agent':
    case 'Task': return { icon: 'globe', text: t('agent', { d: input.description ?? '' }) };
    case 'TodoWrite': return { icon: 'check', text: t('todo') };
    case 'AskUserQuestion': return { icon: 'question', text: t('ask') };
    default: return { icon: 'terminal', text: name };
  }
}

function ToolRow({ block }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const { icon, text } = toolLabel(t, block.name, block.input);
  const detail = block.input?.command ?? JSON.stringify(block.input, null, 2);
  return (
    <div className={`tool ${block.status}`}>
      <button type="button" className="tool-head" onClick={() => setOpen((o) => !o)} aria-expanded={open}>
        <span className="tool-icon">
          {block.status === 'running' ? <Spinner /> : <Icon name={block.status === 'error' ? 'alert' : icon} size={15} />}
        </span>
        <span className="tool-text">{text}</span>
        <Icon name={open ? 'chevron' : 'right'} size={14} className="tool-caret" />
      </button>
      {open && (
        <div className="tool-body">
          <div className="tool-label">{block.name}</div>
          <pre>{detail}</pre>
          {block.result != null && (
            <>
              <div className="tool-label">{block.status === 'error' ? t('error') : t('result')}</div>
              <pre className="tool-result">{block.result || t('empty')}</pre>
            </>
          )}
        </div>
      )}
    </div>
  );
}

function AssistantMessage({ msg, modelLabel }) {
  const t = useT();
  const active = msg.status === 'queued' || msg.status === 'running';
  const lastBlock = msg.blocks[msg.blocks.length - 1];
  const thinking = msg.status === 'running' && (!lastBlock || (lastBlock.type === 'tool' ? lastBlock.status !== 'running' : !lastBlock.text));
  return (
    <div className="msg assistant">
      <div className="avatar"><Icon name="check" size={14} /></div>
      <div className="msg-body">
        {msg.blocks.map((b, i) => (b.type === 'text' ? (b.text ? <Markdown key={i} text={b.text} /> : null) : <ToolRow key={b.id ?? i} block={b} />))}
        {msg.status === 'queued' && (
          <div className="thinking">
            {msg.wait?.reason === 'own' ? t('queuedOwn') : msg.wait?.reason === 'full' ? t('queuedFull', { n: msg.wait.running, max: msg.wait.limit }) : t('queued')}
          </div>
        )}
        {msg.status === 'running' && msg.exe?.ahead > 0 && <div className="thinking">{t('exeWait', { n: msg.exe.ahead })}</div>}
        {thinking && <div className="thinking shimmer">{t('working')}</div>}
        {msg.outputs?.length > 0 && <Outputs outputs={msg.outputs} />}
        {msg.status === 'error' && (
          <div className="msg-error"><Icon name="alert" size={16} /><span>{msg.error || t('errorDefault')}</span></div>
        )}
        {msg.status === 'stopped' && <div className="msg-note">{t('stopped')}</div>}
        {!active && (
          <div className="msg-meta">
            <span>{modelLabel(msg.model)}{msg.effort ? ` · ${msg.effort}` : ''}</span>
            {msg.durationMs != null && <span>{t('seconds', { n: (msg.durationMs / 1000).toFixed(0) })}</span>}
            {msg.costUsd != null && <span>${msg.costUsd.toFixed(3)}</span>}
          </div>
        )}
      </div>
    </div>
  );
}

function UserMessage({ msg }) {
  const t = useT();
  return (
    <div className="msg user">
      <div className="user-bubble">
        {msg.attachments?.length > 0 && (
          <div className="file-chips in-msg">
            {msg.attachments.map((a) => (
              <div key={a.path} className="file-chip">
                <span className="file-chip-icon">{a.name.split('.').pop().slice(0, 4).toUpperCase()}</span>
                <span className="file-chip-body">
                  <span className="file-chip-name" title={a.name}>{a.name}</span>
                  <span className="file-chip-meta">{formatSize(a.size)}</span>
                </span>
              </div>
            ))}
          </div>
        )}
        {msg.feature && (
          <div className="file-chips in-msg">
            <div className="file-chip feature-chip">
              <span className="file-chip-icon"><Icon name="check" size={16} /></span>
              <span className="file-chip-body">
                <span className="file-chip-name" title={msg.feature.label}>{msg.feature.label}</span>
                <span className="file-chip-meta">{t('featureChip')}</span>
              </span>
            </div>
          </div>
        )}
        {msg.text && <div className="user-text">{msg.text}</div>}
      </div>
    </div>
  );
}

export default function ChatView({ conv, config }) {
  const scrollRef = useRef(null);
  const stick = useRef(true);
  const modelLabel = (id) => config?.models.find((m) => m.id === id)?.label ?? id;

  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  });
  useEffect(() => {
    stick.current = true;
  }, [conv.id]);

  return (
    <div
      className="chat-scroll"
      ref={scrollRef}
      onScroll={(e) => {
        const el = e.currentTarget;
        stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 80;
      }}
    >
      <div className="chat">
        {conv.messages.map((m) => (m.role === 'user' ? <UserMessage key={m.id} msg={m} /> : <AssistantMessage key={m.id} msg={m} modelLabel={modelLabel} />))}
      </div>
    </div>
  );
}
