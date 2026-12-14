import { Demo, Install, Snippet } from './controls';
import { Sculpture } from './sculpture';
import { Workspace } from './workspace';
import './studio.css';
import { repo, sitePath } from './project';
import { release } from './library';

const version = release();
const guides = [
  ['Installation', 'Platform support, offline setup and troubleshooting', '/docs/installation'],
  ['Security & privacy', 'Data sent to OpenAI and stored locally', '/docs/security'],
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
          <p>OneTool is a terminal coding agent. Trace a bug, patch code and run tests in Docker. Resume your session and choose when edits reach your project. Sign in with <strong>ChatGPT</strong> instead of an API key.</p>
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
      <section id="first-task" className="wrap block split" aria-labelledby="task-title">
        <div><div className="label">04 / First task</div>
          <h2 id="task-title">Build a calculator.</h2>
          <p>Start with <code>onetool --isolated</code>. You’ll work in an empty directory in Docker, so you don’t need a project or a local Rust installation.</p>
          <a className="inline" href={sitePath('/docs/cli/#planning-and-verification')}>How verification works →</a>
        </div>
        <div className="installer">
          <p>At the OneTool prompt, paste this request. Wait for the answer and check the test output.</p>
          <Snippet text="Create a Rust calculator library with no dependencies. Implement addition and division. Return an error for division by zero. Write and run tests for all three cases."/>
          <p>Run <code>/checks</code> to see which tests ran and whether they passed. Then review the changes, including the test for division by zero.</p>
          <Snippet text="/diff"/>
          <p>Want to keep the files? Export to a new folder before typing <code>/exit</code>. The destination must not already exist.</p>
          <Snippet text="/export ../calculator"/>
        </div>
      </section>
      <section id="publish" className="wrap block split" aria-labelledby="publish-title">
        <div><div className="label">05 / Existing projects</div>
          <h2 id="publish-title">Choose when edits reach your files.</h2>
          <p>In a trusted project, start a synced session with <code>--publish</code>. OneTool remembers your choice on resume. Every write still requires a conflict check. Nothing is committed to Git.</p>
          <a className="inline" href={sitePath('/docs/cli/#publish-policies')}>Compare all four policies →</a>
        </div>
        <div className="installer">
          <p>Review a diff preview before writing changes. Only <code>y</code> or <code>yes</code> approves the edits.</p>
          <Snippet text="onetool --publish ask"/>
          <p>Sync only when all required test suites pass on the exact copy you’re about to write.</p>
          <Snippet text="onetool --publish verified"/>
          <p>Import the project but keep edits in the session. Use <code>/diff</code> to review them.</p>
          <Snippet text="onetool --publish never"/>
          <p>The default, <code>always</code>, syncs eligible changes even if tests fail or don’t run.</p>
        </div>
      </section>
      <section id="session" className="wrap block split" aria-labelledby="session-title">
        <div><div className="label">06 / Saved sessions</div>
          <h2 id="session-title">Pick up where you left off.</h2>
          <p>Run <code>onetool --resume demo</code> to reopen a session named <code>demo</code>. Use <code>/status</code> to see what changed, what passed and whether your files were updated.</p>
          <a className="inline" href={sitePath('/docs/cli/#following-a-task')}>Track a task with /usage and /status →</a>
        </div>
        <div className="links">{[
          ['/map calculator', 'Rank files in the saved copy by keyword without calling the model.', 'project-map'],
          ['/context', 'Inspect the byte budget, saved requirements, decisions and open questions.', 'structured-context'],
          ['/checks', 'Review saved commands and test results without rerunning them.', 'following-a-task'],
          ['/compact', 'Ask the model to summarize older history while keeping the goal and two newest groups.', 'manual-compaction'],
        ].map(([command, detail, anchor]) => <a key={command} href={sitePath(`/docs/cli/#${anchor}`)}><strong>{command}</strong><small>{detail}</small><span>↗</span></a>)}</div>
      </section>
      <section id="docs" className="wrap block split">
        <div><div className="label">07 / Resources</div><h2>Find a guide.</h2>
          <p>Resume a session, inspect a change or learn exactly which files OneTool can see.</p>
          <a className="inline" href={sitePath('/changelog/')}>What’s new in v{version} →</a>
        </div>
        <div className="links">{guides.map(([title, detail, href]) => <a key={title} href={sitePath(`${href}/`)}><strong>{title}</strong><small>{detail}</small><span>↗</span></a>)}</div>
      </section>
    </main>;
}
