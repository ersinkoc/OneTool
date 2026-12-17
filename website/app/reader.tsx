import Markdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import { library, linkFor, type Guide } from './library';
import { CopyCode } from './controls';
import { source } from './project';

export function Reader({ guide }: { guide: Guide }) {
  const next = library[library.indexOf(guide) + 1];
  return <main className="wrap reader" id="main">
    <aside>
      <div className="label">Reference</div>
      <div className="guide-list">{library.map(g => <a key={g.slug} href={g.href} aria-current={guide === g ? 'page' : undefined}>{g.title}</a>)}</div>
      <div className="contents">
        <div className="label">On this page</div>
        {guide.sections.map(s => <a key={s.id} href={`#${s.id}`}>{s.name}</a>)}
      </div>
    </aside>
    <div className="prose">
      <Markdown remarkPlugins={[remarkGfm]} skipHtml components={{
        a: ({href, children}) => <a href={linkFor(guide.file, href ?? '')}>{children}</a>,
        h2: ({node, children}) => {
          const id = guide.anchors.find(s => s.line === node?.position?.start.line)?.id;
          return <h2 id={id}>{children}{id && <a className="anchor" aria-label="Section permalink" href={`#${id}`}>#</a>}</h2>;
        },
        h3: ({node, children}) => {
          const id = guide.anchors.find(s => s.line === node?.position?.start.line)?.id;
          return <h3 id={id}>{children}</h3>;
        },
        pre: ({node, children}) => {
          const code = node?.children[0];
          const classes = code?.type === 'element' ? code.properties.className : undefined;
          const language = Array.isArray(classes) ? String(classes[0] ?? '').replace(/^language-/, '') : '';
          return <div className="example">
            <span>{language || 'text'}</span><CopyCode/>
            <pre tabIndex={0}>{children}</pre>
          </div>;
        },
        table: ({children}) => <div className="table-wrap" tabIndex={0}><table>{children}</table></div>,
      }}>{guide.text}</Markdown>
      <div className="more"><a href={`${source}/${guide.file}`}>Source ↗</a>{next && <a href={next.href}>{next.title} →</a>}</div>
    </div>
  </main>;
}
