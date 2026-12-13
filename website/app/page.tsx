import { Demo, Install } from './controls';
import { Sculpture } from './sculpture';
import { repo, sitePath } from './project';
import { release } from './library';

const version = release();
const guides = [
  ['CLI reference', 'Prompts, task lists and saved sessions', '/docs/cli'],
  ['Workspace', 'File filters, sync conflicts and recovery', '/docs/workspace'],
  ['Runtime', 'Docker resources, context and retries', '/docs/runtime'],
  ['Contribute', 'Set up a build and submit a change', '/docs/contributing'],
];

export default function Home() {
  return <main id="main">
      <section className="hero wrap" aria-labelledby="title">
        <div className="intro">
          <a className="release mono" href={sitePath(`/changelog/#v${version}`)}><i/>v{version}<b/>Release notes <span>↗</span></a>
          <h1 id="title">Four tools.<br/><em>One agent.</em></h1>
          <p>OneTool brings ChatGPT to your terminal. Read, edit and test code in an offline Docker workspace, then pick up where you left off.</p>
          <div className="actions">
            <a className="button primary" href="#install">Get started <span>↓</span></a>
            <a className="button" href="#demo"><svg width="15" height="16" viewBox="0 0 15 16" aria-hidden="true"><path fill="currentColor" d="M3 2 14 8 3 14Z"/></svg>View demo</a>
          </div>
        </div>
        <Sculpture/>
      </section>
      <section id="demo" className="wrap block">
        <div className="label">01 / Workflow</div>
        <h2>One fix, step by step.</h2>
        <p>Follow a failing test from the first search to the final rerun. Select a tool to inspect its part in the fix.</p>
        <Demo/>
        <div className="features">
          <article><span aria-hidden="true">[&nbsp;]</span><h3>Offline execution</h3><p>Tools share a private copy in Docker. The CLI connects to OpenAI and sends prompts and tool results.</p></article>
          <article><span aria-hidden="true">↳</span><h3>Local checkpoints</h3><p>Each completed tool call saves its result and files together. Continue with <code>onetool --resume NAME</code>.</p></article>
          <article><span aria-hidden="true">±</span><h3>Guarded sync</h3><p>OneTool checks for conflicting edits before applying changes. Review the last sandbox diff with <code>/diff</code>.</p></article>
        </div>
      </section>
      <section id="install" className="wrap block split">
        <div><div className="label">02 / Installation</div><h2>Start in your <br/>terminal.</h2>
          <p>You’ll need an <a href="https://developers.openai.com/siwc/token-sharing-open-source">eligible ChatGPT account</a>, a local browser and Docker running Linux containers.</p>
          <a className="inline" href={`${repo}/releases/tag/v${version}`}>Download v{version} binaries ↗</a>
        </div>
        <Install/>
      </section>
      <section id="docs" className="wrap block split">
        <div><div className="label">03 / Resources</div><h2>Go deeper.</h2></div>
        <div className="links">{guides.map(([title, detail, href]) => <a key={title} href={sitePath(`${href}/`)}><strong>{title}</strong><small>{detail}</small><span>↗</span></a>)}</div>
      </section>
    </main>;
}
