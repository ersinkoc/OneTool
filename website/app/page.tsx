import { Demo, Install } from './controls';
import { Sculpture } from './sculpture';
import { Workspace } from './workspace';
import './studio.css';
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
          <p>Sign in with your <strong>ChatGPT account</strong>. Ask OneTool to find, edit and test code from your terminal. No API key required.</p>
          <div className="actions">
            <a className="button primary" href="#install">Get started <span>↓</span></a>
            <a className="button" href="#demo"><svg width="15" height="16" viewBox="0 0 15 16" aria-hidden="true"><path fill="currentColor" d="M3 2 14 8 3 14Z"/></svg>View demo</a>
          </div>
          <a className="login-link" href="#login"><span className="vendor openai" aria-hidden="true"/>How ChatGPT sign-in works <span aria-hidden="true">↓</span></a>
        </div>
        <Sculpture/>
      </section>
      <section id="login" className="wrap access" aria-labelledby="login-title">
        <div className="access-heading">
          <span className="vendor openai" aria-hidden="true"/>
          <div><h2 id="login-title">Sign in with ChatGPT.</h2>
            <p>Use an eligible ChatGPT account. Sign in through OpenAI in your browser, not on this website.</p>
          </div>
          <a className="inline" href="https://developers.openai.com/siwc/token-sharing-open-source">Check eligibility ↗</a>
        </div>
        <ol className="login-flow">
          <li><div className="flow-label">01 / Terminal</div><h3>Run the login command.</h3>
            <p>After you <a href="#install">install OneTool</a>, open a local terminal and run <code>onetool login</code>.</p></li>
          <li><div className="flow-label">02 / Browser</div><h3>Continue with OpenAI.</h3>
            <p>Choose your ChatGPT account and review the access request. You don’t need to create or paste an API key.</p></li>
          <li><div className="flow-label">03 / Terminal</div><h3>Start an isolated session.</h3>
            <p>Once sign-in finishes, run <code>onetool --isolated</code> to try a task without changing your project files.</p></li>
        </ol>
        <div className="stack-note"><span><i className="vendor rust" aria-hidden="true"/>Built in Rust</span><span><i className="vendor docker" aria-hidden="true"/>Tools run in Docker</span><small>OneTool is an independent open-source project, not an OpenAI product.</small></div>
      </section>
      <section id="demo" className="wrap block">
        <div className="label">01 / Workflow</div>
        <h2>One fix, step by step.</h2>
        <p>Follow a failing test from the first search to the final rerun. Select a tool to inspect its part in the fix.</p>
        <Demo/>
      </section>
      <Workspace/>
      <section id="install" className="wrap block split">
        <div><div className="label">03 / Installation</div><h2>Start in your <br/>terminal.</h2>
          <p>You’ll need an <a href="https://developers.openai.com/siwc/token-sharing-open-source">eligible ChatGPT account</a>, a local browser and Docker running Linux containers.</p>
          <a className="inline" href={`${repo}/releases/tag/v${version}`}>Download v{version} binaries ↗</a>
        </div>
        <Install/>
      </section>
      <section id="docs" className="wrap block split">
        <div><div className="label">04 / Resources</div><h2>Go deeper.</h2>
          <p>Resume a session, inspect a change or learn exactly which files OneTool can see.</p>
          <a className="inline" href={sitePath('/changelog/')}>What’s new in v{version} →</a>
        </div>
        <div className="links">{guides.map(([title, detail, href]) => <a key={title} href={sitePath(`${href}/`)}><strong>{title}</strong><small>{detail}</small><span>↗</span></a>)}</div>
      </section>
    </main>;
}
