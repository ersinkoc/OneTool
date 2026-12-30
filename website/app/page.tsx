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
  ['Workspace', 'File filters, large projects and recovery', '/docs/workspace'],
  ['Runtime', 'Docker resources, context and retries', '/docs/runtime'],
  ['Contribute', 'Set up a build and submit a change', '/docs/contributing'],
];

export default function Home() {
  return <main id="main">
      <section className="hero wrap" aria-labelledby="title">
        <div className="intro">
          <a className="release mono" href={sitePath(`/changelog/#v${version}`)}><i/>v{version}<b/>Release notes <span>↗</span></a>
          <h1 id="title">Four tools.<br/><em>One agent.</em></h1>
          <p>OneTool is an open-source coding agent for your terminal. It searches your code, reads files, applies patches and runs tests in Docker. <strong>Review the diff</strong> before changes reach your project.</p>
          <div className="actions">
            <a className="button primary" href="#install">Get started <span>↓</span></a>
            <a className="button" href="#demo"><svg width="15" height="16" viewBox="0 0 15 16" aria-hidden="true"><path fill="currentColor" d="M3 2 14 8 3 14Z"/></svg>See it in action</a>
          </div>
          <a className="login-link" href="#login"><span className="vendor openai" aria-hidden="true"/>ChatGPT sign-in · No API key needed <span aria-hidden="true">↓</span></a>
        </div>
        <Sculpture/>
      </section>
      <section id="demo" className="wrap block">
        <div className="label">01 / Interactive demo</div>
        <h2>Why does 2 + 3 return −1?</h2>
        <p>Follow OneTool from a failing Python test to a one-line fix. Play the simulation or select a tool to inspect its input and output.</p>
        <Demo/>
      </section>
      <Workspace/>
      <section id="install" className="wrap block split">
        <div><div className="label">03 / Installation</div><h2>Install OneTool.</h2>
          <p>First, install a recent <a href="https://cli.github.com/">GitHub CLI</a> and sign in with <code>gh auth login</code>. The installer uses <code>gh attestation verify</code> to confirm that the OneTool release workflow built the download.</p>
          <p>To run OneTool, you’ll need Docker running Linux containers, a local browser and an <a href="https://developers.openai.com/siwc/token-sharing-open-source">eligible ChatGPT account</a>.</p>
          <a className="inline" href={`${repo}/releases/tag/v${version}`}>Download v{version} binaries ↗</a>
        </div>
        <Install/>
      </section>
      <section id="login" className="wrap access" aria-labelledby="login-title">
        <div className="access-heading">
          <span className="vendor openai" aria-hidden="true"/>
          <div><h2 id="login-title">Sign in with ChatGPT.</h2>
            <p>After <a href="#install">installation</a>, open a new terminal on macOS or Linux. On Windows, keep using the same PowerShell window.</p>
          </div>
          <a className="inline" href="https://developers.openai.com/siwc/token-sharing-open-source">Check eligibility ↗</a>
        </div>
        <ol className="login-flow">
          <li><div className="flow-label">01 / Account</div><h3>Connect your account.</h3>
            <p>Run this command, then review the access request on OpenAI’s sign-in page in your browser.</p>
            <Snippet text="onetool login"/></li>
          <li><div className="flow-label">02 / Setup</div><h3>Check your setup.</h3>
            <p>Start Docker and check your login, container support and cached images without running project code.</p>
            <Snippet text="onetool doctor"/></li>
          <li><div className="flow-label">03 / Session</div><h3>Start with an empty folder.</h3>
            <p>Open an isolated workspace without importing your project. The first task may download a Docker image.</p>
            <Snippet text="onetool --isolated"/></li>
        </ol>
        <div className="stack-note"><span><i className="vendor rust" aria-hidden="true"/>Built in Rust</span><span><i className="vendor docker" aria-hidden="true"/>Tools run in Docker</span><small>OneTool is an independent open-source project, not an OpenAI product.</small></div>
      </section>
      <section id="first-task" className="wrap block split" aria-labelledby="task-title">
        <div><div className="label">04 / First task</div>
          <h2 id="task-title">Build and test a calculator.</h2>
          <p>Use the isolated session to build a Rust library and test how it handles division by zero. No local Rust installation required.</p>
          <a className="inline" href={sitePath('/docs/cli/#planning-and-verification')}>How verification works →</a>
        </div>
        <div className="installer">
          <p>At the OneTool prompt, paste this request. Wait for the answer and check the test output.</p>
          <Snippet text="Create a Rust calculator library with no dependencies. Implement addition and division. Return an error for division by zero. Write and run tests for all three cases."/>
          <p>When OneTool finishes, type <code>/checks</code> to see which tests ran. Then inspect the diff. Does the library return an error instead of crashing?</p>
          <Snippet text="/diff"/>
          <p>Want to keep the files? Export to a new folder before typing <code>/exit</code>. The destination must not already exist.</p>
          <Snippet text="/export ../calculator"/>
        </div>
      </section>
      <section id="publish" className="wrap block split" aria-labelledby="publish-title">
        <div><div className="label">05 / Existing projects</div>
          <h2 id="publish-title">Choose how OneTool works.</h2>
          <p>Need a second opinion? Use <code>ask</code> to understand code, <code>plan</code> to outline a change or <code>review</code> to find issues. These modes can search and read files, but can’t run Bash or apply patches.</p>
          <a className="inline" href={sitePath('/docs/cli/#working-modes')}>Compare working modes →</a>
          <p>Ready to make changes? By default, new synced sessions use <code>edit</code> mode. OneTool can run Bash in Docker without asking, but waits for approval before writing to your project. Sync checks for conflicts and never commits to Git.</p>
          <a className="inline" href={sitePath('/docs/cli/#publish-policies')}>Compare all four publish policies →</a>
        </div>
        <div className="installer">
          <p>Run one of these commands from a trusted project. Start here for a read-only review.</p>
          <Snippet text="onetool --mode review"/>
          <p>Name your editing session so you can resume it later. Review the diff and type <code>yes</code> to sync.</p>
          <Snippet text="onetool --name demo --mode edit"/>
          <p>Sync automatically only when all required test suites pass on the exact copy being published.</p>
          <Snippet text="onetool --publish verified"/>
          <p>Import the project but keep edits in the session. Use <code>/diff</code> to review them.</p>
          <Snippet text="onetool --publish never"/>
          <p>Name what must stay the same in your request. If a protected test, document or file changes anyway, OneTool holds the whole sync until you approve it, even with automatic sync.</p>
          <Snippet text="Fix the parser. Do not change the tests."/>
          <a className="inline" href={sitePath('/docs/cli/#protected-files')}>See what a request can protect →</a>
        </div>
      </section>
      <section id="session" className="wrap block split" aria-labelledby="session-title">
        <div><div className="label">06 / Saved sessions</div>
          <h2 id="session-title">Pick up where you left off.</h2>
          <p>Reopen your named session with its saved mode and sync policy. Type <code>/status</code> to see what changed, which checks passed and whether the changes reached your project.</p>
          <Snippet text="onetool --resume demo"/>
          <a className="inline" href={sitePath('/docs/cli/#following-a-task')}>Track a task with /usage and /status →</a>
          <p>Keep project preferences such as “Keep public APIs stable” in local notes. Add <code>--memory</code> to share them with the model for one invocation.</p>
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
          <p>Run the tasks in <code>tasks.md</code> in order, stream progress as JSONL and hold changes for review.</p>
          <Snippet text="onetool --name fixes --non-interactive --publish ask --jsonl --file tasks.md"/>
          <p>When approval is needed, OneTool delivers the current answer, saves the remaining queue and stops with <a href={sitePath('/docs/cli/#exit-codes-and-non-interactive-sessions')}>exit code 3</a>.</p>
          <p>Export the <a href={sitePath('/docs/cli/#export-a-saved-task-result')}>latest delivered result</a> as Markdown without calling the model or continuing the queue.</p>
          <Snippet text="onetool --resume fixes --export-result markdown"/>
        </div>
      </section>
      <section id="faq" className="wrap block split" aria-labelledby="faq-title">
        <div><div className="label">08 / FAQ</div>
          <h2 id="faq-title">Common questions.</h2>
          <a className="inline" href={sitePath('/docs/security/')}>Read the security and privacy guide →</a>
        </div>
        <div className="questions">
          <details><summary>Do I need an API key?</summary>
            <p>No. Run <code>onetool login</code> and <a href="#login">sign in with an eligible ChatGPT account</a> in your browser.</p></details>
          <details><summary>What should I do before upgrading?</summary>
            <p>Finish pending syncs and restores, stop older clients and <a href={`${repo}/blob/main/docs/compatibility.md#before-opening-saved-work`}>back up your sessions</a>. Going back to an older version may not work: it can refuse sessions saved by a newer one. The <a href={sitePath('/changelog/')}>changelog</a> has the upgrade notes.</p></details>
          <details><summary>Can I use OneTool offline?</summary>
            <p>The tools run in Docker without network access. The CLI needs a connection to OpenAI for model responses and may need to download Docker images before a task.</p></details>
          <details><summary>What does OpenAI receive?</summary>
            <p>The CLI sends prompts, tool results and the file names of small projects. Tool results can include source code and test output. Even read-only reviews can share code. Use <code>--isolated</code> to start without importing project files.</p></details>
          <details><summary>Can OneTool change my files without asking?</summary>
            <p>New synced sessions ask by default. Automatic policies and some older saved sessions can write without a prompt. Use <code>--publish never</code> to keep edits in the session.</p></details>
          <details><summary>Why did my request run read-only?</summary>
            <p>OneTool edits only when it recognizes a request for a change, in English or Turkish. Questions and unclear requests stay read-only. Check the <code>PLAN</code> line, then start your request with <code>Edit:</code> to allow changes or <code>Read-only:</code> to <a href={sitePath('/docs/cli/#planning-and-verification')}>block them</a>.</p></details>
          <details><summary>What if tests fail?</summary>
            <p>Check <code>/checks</code> for results. <code>--publish verified</code> holds changes if any required suite fails or results are missing. <code>--mode auto</code> alone can sync even after a failure. In a terminal, you also see what the model wrote about the failure, marked as not verified.</p></details>
          <details><summary>Can I work on an existing project?</summary>
            <p>Yes. Open a trusted project in your terminal and run <code>onetool --mode review</code> for a read-only assessment. Start a new <a href="#publish">editing session</a> to apply fixes.</p></details>
          <details><summary>What if my project has thousands of files?</summary>
            <p>One task can use up to 4,096 files and 8 MiB after filtering. Run <code>onetool doctor</code> to check. Leave out what a task doesn’t need with <code>.onetoolignore</code>. After v0.8.0, you can also pick a part for one session with <code>--only services/api</code>. <a href={sitePath('/docs/workspace/#large-projects')}>Work on a large project</a>.</p></details>
          <details><summary>How do I return to a task?</summary>
            <p>Start with <code>onetool --name demo</code> and reopen it with <code>onetool --resume demo</code>. One-shot tasks started with <code>onetool run</code> don’t save a session.</p></details>
        </div>
      </section>
      <section id="docs" className="wrap block split">
        <div><div className="label">09 / Resources</div><h2>Find a guide.</h2>
          <p>Resume a session, inspect a change or learn exactly which files OneTool can see.</p>
          <a className="inline" href={sitePath(`/changelog/#v${version}`)}>What’s new in v{version} →</a>
          <p>For larger work, <a href={sitePath('/docs/cli/#project-guidance')}>share project guidance from AGENTS.md</a> or <a href={sitePath('/docs/cli/#dependent-milestones')}>split a task into milestones</a> that each need a passing check.</p>
        </div>
        <div className="links">{guides.map(([title, detail, href]) => <a key={title} href={sitePath(`${href}/`)}><strong>{title}</strong><small>{detail}</small><span>↗</span></a>)}</div>
      </section>
      <section className="wrap block closing" aria-labelledby="closing-title">
        <h2 id="closing-title">Try OneTool on a small task.</h2>
          <p>Start in an empty workspace, run the tests and decide whether to export the result.</p>
        <div className="actions">
          <a className="button primary" href="#install">Get started ↑</a>
          <a className="button" href={repo}>View on GitHub ↗</a>
        </div>
      </section>
    </main>;
}
