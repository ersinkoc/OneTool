'use client';

import { useEffect, useRef, useState } from 'react';
import { repo, sitePath } from './project';

export function Menu() {
  const [open, setOpen] = useState(false);
  const toggle = useRef<HTMLButtonElement>(null);
  return <>
    <button className="menu" ref={toggle} aria-expanded={open} aria-controls="navigation" onClick={() => setOpen(!open)}>{open ? 'Close ×' : 'Menu ☰'}</button>
    <nav id="navigation" className={open ? 'open' : ''} onClick={() => setOpen(false)} onKeyDown={e => {
      if (e.key === 'Escape') { setOpen(false); toggle.current?.focus(); }
    }}>
      <a href={sitePath('/#demo')}>Demo</a><a href={sitePath('/#workspace')}>Workspace</a><a href={sitePath('/#install')}>Install</a><a href={sitePath('/docs/installation/')}>Docs</a><a href={sitePath('/changelog/')}>Changelog</a>
      <a className="github" href={repo}>
        <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M12 .7a11.6 11.6 0 0 0-3.66 22.6c.58.1.8-.25.8-.56v-2.16c-3.24.71-3.92-1.37-3.92-1.37-.53-1.34-1.29-1.7-1.29-1.7-1.05-.72.08-.71.08-.71 1.17.08 1.78 1.19 1.78 1.19 1.03 1.78 2.71 1.27 3.38.97.1-.75.4-1.27.74-1.56-2.58-.3-5.3-1.3-5.3-5.74 0-1.27.46-2.3 1.2-3.12-.12-.29-.52-1.47.12-3.08 0 0 .98-.31 3.2 1.19a11 11 0 0 1 5.83 0c2.22-1.5 3.2-1.19 3.2-1.19.64 1.61.24 2.79.12 3.08.75.82 1.2 1.85 1.2 3.12 0 4.46-2.72 5.44-5.31 5.73.42.36.79 1.07.79 2.16v3.19c0 .31.21.67.8.56A11.6 11.6 0 0 0 12 .7Z"/></svg>
        GitHub <span>↗</span>
      </a>
    </nav>
  </>;
}

const steps = [
  { tool: 'search', title: 'Find the code', command: 'query: "def add("', output: 'src/calc.py:1: def add(a, b):' },
  { tool: 'read_file', title: 'Inspect the function', command: 'src/calc.py   lines 1–2', output: '1  def add(a, b):\n2      return a - b' },
  { tool: 'apply_patch', title: 'Replace one match', command: 'src/calc.py', output: '−     return a - b\n+     return a + b' },
  { tool: 'bash', title: 'Run the tests', command: 'python3 -m unittest discover -s tests', output: '...\nRan 3 tests in 0.001s\n\nOK' },
];

const findings = [
  'One match in the calculator module.',
  'The function subtracts b instead of adding it.',
  'Replaced one operator in src/calc.py.',
  'All three tests passed on the edited copy.',
];

export function Demo() {
  const [step, select] = useState(0);
  const [playing, play] = useState(false);
  useEffect(() => {
    if (!playing) return;
    const pauseOnHide = () => { if (document.hidden) play(false); };
    document.addEventListener('visibilitychange', pauseOnHide);
    const timer = setTimeout(() => {
      if (step === steps.length - 1) play(false);
      else select(step + 1);
    }, 3500);
    return () => {
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', pauseOnHide);
    };
  }, [step, playing]);
  const active = steps[step];
  return <div className="demo">
    <div className="steps" role="group" aria-label="Example tool calls">
      {steps.map(({tool, title}, index) => <button key={tool} aria-pressed={step === index} onClick={() => { play(false); select(index); }}>
        <small>0{index + 1}</small><span>{tool}</span><strong>{title}</strong>
      </button>)}
    </div>
    <div className="console">
      <div className="consolebar mono"><span>~/calculator</span><span>Simulation</span><button onClick={() => {
        if (!playing && step === steps.length - 1) select(0);
        play(!playing);
      }}>{playing ? 'Ⅱ Pause' : step === steps.length - 1 ? '↻ Replay' : '▶ Play'}</button></div>
      <div className="screen mono">
        <div><em>onetool &gt;</em> Fix the failing addition test.</div>
        <div className="failure">test_add: expected 5, got −1 for add(2, 3)</div>
        <div aria-live="polite" aria-atomic="true">
          <div key={step} className="output">
            <em>→ {active.tool}</em> {active.command}
            <pre>{active.output.split('\n').map((line,i) => <span className={line.startsWith('−') ? 'removed' : line.startsWith('+') || line === 'OK' ? 'added' : ''} key={i}>{line || ' '}</span>)}</pre>
            <div className="finding">{findings[step]}</div>
          </div>
        </div>
      </div>
      <div className="playhead mono">
        <span>0{step+1} / 04</span>
        <div className="segments" aria-hidden="true">{steps.map(({tool},i) => <b key={tool} className={i<=step ? 'lit' : ''}/>)}</div>
        <button aria-label="Previous tool" disabled={!step} onClick={() => { play(false); select(step-1); }}>←</button>
        <button aria-label="Next tool" disabled={step===steps.length-1} onClick={() => { play(false); select(step+1); }}>→</button>
      </div>
    </div>
  </div>;
}

const platforms = ['macOS', 'Linux', 'Windows'];

export function CopyCode() {
  const [status, set] = useState('Copy');
  useEffect(() => {
    if (status === 'Copy') return;
    const timer = setTimeout(() => set('Copy'), 2300);
    return () => clearTimeout(timer);
  }, [status]);
  return <button className="copy-code" aria-live="polite" onClick={async event => {
    const code = event.currentTarget.parentElement?.querySelector('code');
    if (!code) return;
    try {
      await navigator.clipboard.writeText((code.textContent ?? '').replace(/\n$/, ''));
      set('Copied ✓');
    } catch {
      const range = document.createRange();
      range.selectNodeContents(code);
      const selection = window.getSelection();
      selection?.removeAllRanges();
      selection?.addRange(range);
      set('Copy manually');
    }
  }}>{status}</button>;
}

export function Snippet({ text }: { text: string }) {
  return <div className="snippet"><code>{text}</code><CopyCode/></div>;
}

export function Install({ version }: { version: string }) {
  const unix = `sh -c 'installer=$(curl -qfsSL https://raw.githubusercontent.com/ersinkoc/OneTool/v${version}/install.sh) && sh -c "$installer"'`;
  const windows = `irm https://raw.githubusercontent.com/ersinkoc/OneTool/v${version}/install.ps1 | iex`;
  const [platform, set] = useState('macOS');
  useEffect(() => {
    if (/Windows/.test(navigator.userAgent)) set('Windows');
    else if (/Linux/.test(navigator.userAgent)) set('Linux');
  }, []);
  const win = platform === 'Windows';
  return <div className="installer">
    <div className="platforms" role="group" aria-label="Operating system">
      {platforms.map(name => <button key={name} onClick={() => set(name)} aria-pressed={name === platform}>{name}</button>)}
    </div>
    <p>{win ? 'Windows x64, including x64 emulation on Windows 11 Arm. Use PowerShell 5.1 or 7.' : platform === 'Linux' ? 'Linux x64 or ARM64 with glibc, OpenSSL 3, curl and sha256sum or shasum.' : 'Apple Silicon or Intel Mac with curl and shasum.'}</p>
    <p>Review the <a href={`https://github.com/ersinkoc/OneTool/blob/v${version}/install.${win ? 'ps1' : 'sh'}`}>v{version} installer</a> before running it. It checks the checksum and version, installs OneTool and updates PATH.</p>
    <Snippet key={platform} text={win ? windows : unix}/>
    <div className="login-step"><span className="vendor openai" aria-hidden="true"/>Sign in with ChatGPT</div>
    <p>{win ? 'In the same PowerShell window, run' : 'Open a new terminal and run'} the command below. Complete sign-in in your browser before continuing.</p>
    <Snippet text="onetool login"/>
    <p>Start Docker, then check your local login, Linux container support, cached images and project dependencies. This check doesn’t pull images or run project code.</p>
    <Snippet text="onetool doctor"/>
    <p>Start with an empty workspace. The first task may need to download a Docker image.</p>
    <Snippet text="onetool --isolated"/>
    <p>v{version} asks before syncing by default. <a href="#publish">Choose a publish policy</a> to control write-back. Bash runs in Docker without approval. <a href={sitePath('/docs/installation/')}>Installation guide ↗</a></p>
  </div>;
}
