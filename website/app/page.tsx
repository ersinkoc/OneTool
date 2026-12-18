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
          <p>OneTool is a terminal coding agent. Review code in read-only mode, plan a fix or patch and test it in Docker. Choose when changes reach your project. Sign in with <strong>ChatGPT</strong> instead of an API key.</p>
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
        <Install version={version}/>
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
          <p>OneTool detects Cargo workspaces and Python unittest suites. Use <code>/checks</code> to see which checks ran and whether they passed. Review the diff for the division-by-zero case.</p>
          <Snippet text="/diff"/>
          <p>Want to keep the files? Export to a new folder before typing <code>/exit</code>. The destination must not already exist.</p>
          <Snippet text="/export ../calculator"/>
        </div>
      </section>
      <section id="publish" className="wrap block split" aria-labelledby="publish-title">
        <div><div className="label">05 / Existing projects</div>
          <h2 id="publish-title">Review first or sync automatically.</h2>
          <p>Choose a working mode when you start a session. Use <code>ask</code> for explanations, <code>plan</code> for a step-by-step proposal or <code>review</code> for findings by file and severity. All three allow search and file reads but block Bash and patches.</p>
          <a className="inline" href={sitePath('/docs/cli/#working-modes')}>Compare working modes →</a>
          <p>New synchronized sessions default to <code>edit</code> and ask before syncing. The v0.0.11 default, <code>auto</code>, can sync even if tests fail. Every sync checks for conflicts. Nothing is committed to Git.</p>
          <a className="inline" href={sitePath('/docs/cli/#publish-policies')}>Compare all four publish policies →</a>
        </div>
        <div className="installer">
          <p>Inspect a trusted project without changing it.</p>
          <Snippet text="onetool --mode review"/>
          <p>Start a new session to make edits. In <code>edit</code> mode, the default is <code>--publish ask</code>: review the diff and type <code>y</code> or <code>yes</code> to approve.</p>
          <Snippet text="onetool --name demo --mode edit"/>
          <p>In <code>auto</code> mode, require all test suites to pass on the exact copy you’re about to write.</p>
          <Snippet text="onetool --publish verified"/>
          <p>Import the project but keep edits in the session. Use <code>/diff</code> to review them.</p>
          <Snippet text="onetool --publish never"/>
        </div>
      </section>
      <section id="session" className="wrap block split" aria-labelledby="session-title">
        <div><div className="label">06 / Saved sessions</div>
          <h2 id="session-title">Pick up where you left off.</h2>
          <p>Run <code>onetool --resume demo</code> to reopen the named session with its saved mode and publish policy. Use <code>/status</code> to see what changed, what passed and whether your files were updated.</p>
          <a className="inline" href={sitePath('/docs/cli/#following-a-task')}>Track a task with /usage and /status →</a>
          <p>After a task in a synced session, save a local project note with <code>/memory set style Keep public APIs stable.</code> Only add <code>--memory</code> when you want to share current notes with the model for that invocation.</p>
          <a className="inline" href={sitePath('/docs/cli/#project-memory')}>Manage project notes and named checks →</a>
          <p>Set task limits with <code>--task-seconds</code>, <code>--tokens</code> and <code>--repairs</code>. OneTool counts work already done when you resume.</p>
          <a className="inline" href={sitePath('/docs/cli/#session-configuration')}>Configure budget defaults →</a>
        </div>
        <div className="links">{[
          ['/budget', 'Inspect task limits and usage.', 'task-budgets'],
          ['/checkpoints', 'Find pre-sync backups. Preview a restore with /undo N before applying it.', 'restore-a-project'],
          ['/map calculator', 'Rank files in the saved copy by keyword without calling the model.', 'project-map'],
          ['/context', 'Inspect the byte budget, saved requirements, decisions and open questions.', 'structured-context'],
          ['/checks', 'Review saved commands and test results without rerunning them.', 'following-a-task'],
          ['/compact', 'Ask the model to summarize older history while keeping the goal and two newest groups.', 'manual-compaction'],
        ].map(([command, detail, anchor]) => <a key={command} href={sitePath(`/docs/cli/#${anchor}`)}><strong>{command}</strong><small>{detail}</small><span>↗</span></a>)}</div>
      </section>
      <section id="automation" className="wrap block split" aria-labelledby="automation-title">
        <div><div className="label">07 / Automation</div>
          <h2 id="automation-title">Run a task queue from a script.</h2>
          <p>Use <code>--json</code> for a single result or <code>--jsonl</code> to stream events for a queue. Check verification and publication separately: exit code <code>0</code> doesn’t mean tests passed or files changed.</p>
          <a className="inline" href={sitePath('/docs/cli/#machine-output')}>Explore the result and event schemas →</a>
        </div>
        <div className="installer">
          <p>Run tasks from <code>tasks.md</code> without reading input. Use <code>--publish ask</code> to hold edits for review. Saved automatic policies still apply.</p>
          <Snippet text="onetool --name fixes --non-interactive --publish ask --jsonl --file tasks.md"/>
          <p>When approval is needed, OneTool delivers the current answer, saves the remaining queue and stops with <a href={sitePath('/docs/cli/#exit-codes-and-non-interactive-sessions')}>exit code 3</a>.</p>
          <p>Export the <a href={sitePath('/docs/cli/#export-a-saved-task-result')}>latest delivered result</a> as Markdown without calling the model or continuing the queue.</p>
          <Snippet text="onetool --resume fixes --export-result markdown"/>
        </div>
      </section>
      <section id="docs" className="wrap block split">
        <div><div className="label">08 / Resources</div><h2>Find a guide.</h2>
          <p>Resume a session, inspect a change or learn exactly which files OneTool can see.</p>
          <a className="inline" href={sitePath('/changelog/')}>What’s new in v{version} →</a>
        </div>
        <div className="links">{guides.map(([title, detail, href]) => <a key={title} href={sitePath(`${href}/`)}><strong>{title}</strong><small>{detail}</small><span>↗</span></a>)}</div>
      </section>
    </main>;
}
