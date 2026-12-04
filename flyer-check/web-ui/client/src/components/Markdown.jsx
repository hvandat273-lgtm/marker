import { useState } from 'react';
import ReactMarkdown from 'react-markdown';
import remarkBreaks from 'remark-breaks';
import remarkGfm from 'remark-gfm';
import { Icon } from './icons.jsx';

function CodeBlock({ children, ...props }) {
  const [copied, setCopied] = useState(false);
  const text = String(children?.props?.children ?? '').replace(/\n$/, '');
  return (
    <div className="code-block">
      <button
        type="button"
        className="copy-btn"
        onClick={() => navigator.clipboard?.writeText(text).then(() => { setCopied(true); setTimeout(() => setCopied(false), 1500); })}
      >
        <Icon name={copied ? 'check' : 'copy'} size={14} />
        {copied ? 'Đã chép' : 'Chép'}
      </button>
      <pre {...props}>{children}</pre>
    </div>
  );
}

// Trong ô bảng: mã List (`0022-00`) và khoảng ngày (`23/11–24/11`) không bị ngắt dòng giữa chừng khi cột hẹp.
const NOBR = /(\d{4}-\d{2}|\d{1,2}\/\d{1,2}[–~-]\d{1,2}\/\d{1,2})/;

function keepTogether(children) {
  const parts = Array.isArray(children) ? children : [children];
  return parts.flatMap((part, i) =>
    typeof part === 'string'
      ? part.split(NOBR).map((s, j) => (j % 2 ? <span key={`${i}-${j}`} className="nobr">{s}</span> : s))
      : [part],
  );
}

const components = {
  table: ({ node, ...props }) => (
    <div className="table-wrap"><table {...props} /></div>
  ),
  td: ({ node, children, ...props }) => <td {...props}>{keepTogether(children)}</td>,
  pre: ({ node, ...props }) => <CodeBlock {...props} />,
  a: ({ node, ...props }) => <a {...props} target="_blank" rel="noreferrer" />,
};

// breaks: giữ xuống dòng đơn (báo cáo flyer-check viết mỗi dòng một ý, không cách dòng trống).
export default function Markdown({ text, breaks = false }) {
  return (
    <div className="markdown">
      <ReactMarkdown remarkPlugins={breaks ? [remarkGfm, remarkBreaks] : [remarkGfm]} components={components}>{text}</ReactMarkdown>
    </div>
  );
}
