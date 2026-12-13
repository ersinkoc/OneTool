'use client';

import { useEffect, useRef, useState } from 'react';
import { repo, sitePath, source } from './project';

export function Menu() {
  const [open, setOpen] = useState(false);
  const toggle = useRef<HTMLButtonElement>(null);
  return <>
    <button className="menu" ref={toggle} aria-expanded={open} aria-controls="navigation" onClick={() => setOpen(!open)}>{open ? 'Close ×' : 'Menu ☰'}</button>
    <nav id="navigation" className={open ? 'open' : ''} onClick={() => setOpen(false)} onKeyDown={e => {
      if (e.key === 'Escape') { setOpen(false); toggle.current?.focus(); }
    }}>
      <a href={sitePath('/#demo')}>Demo</a><a href={sitePath('/#install')}>Install</a><a href={sitePath('/docs/installation/')}>Docs</a><a href={sitePath('/changelog/')}>Changelog</a>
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

export function Demo() {
  const [step, select] = useState(0);
  const [playing, play] = useState(false);
  useEffect(() => {
    if (!playing) return;
    const timer = setTimeout(() => {
      if (step === steps.length - 1) play(false);
      else select(step + 1);
    }, 2400);
    return () => clearTimeout(timer);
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
        <div key={step} className="output" aria-live="polite">
          <em>→ {active.tool}</em> {active.command}
          <pre>{active.output}</pre>
          {step === 3 && <div>Fixed subtraction in add(). All 3 tests passed.</div>}
          <i/>
        </div>
      </div>
    </div>
  </div>;
}

const platforms = ['macOS', 'Linux', 'Windows'];
const unix = `sh -c 'installer=$(curl -qfsSL https://raw.githubusercontent.com/ersinkoc/OneTool/main/install.sh) && sh -c "$installer"'`;
const windows = 'irm https://raw.githubusercontent.com/ersinkoc/OneTool/main/install.ps1 | iex';

function Snippet({ text }: { text: string }) {
  const [status, set] = useState('Copy');
  useEffect(() => {
    if (status === 'Copy') return;
    const timer = setTimeout(() => set('Copy'), 2300);
    return () => clearTimeout(timer);
  }, [status]);
  return <div className="snippet">
    <code>{text}</code>
    <button aria-live="polite" onClick={async () => {
      try { await navigator.clipboard.writeText(text); set('Copied ✓'); }
      catch { set('Select text'); }
    }}>{status}</button>
  </div>;
}

export function Install() {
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
    <p>Review the <a href={`${source}/install.${win ? 'ps1' : 'sh'}`}>installer from main</a> before running it in {win ? 'PowerShell' : 'your shell'}. It installs the binary and updates PATH.</p>
    <Snippet key={platform} text={win ? windows : unix}/>
    <p>{win ? 'In the same window, sign' : 'Open a new terminal. Sign'} in, then try an empty project without write-back.</p>
    <Snippet text={'onetool login\nonetool --isolated'}/>
    <p>Without <code>--isolated</code>, coding sessions automatically update eligible files in the current directory. Bash runs without approval. <a href={sitePath('/docs/installation/')}>Installation guide ↗</a></p>
  </div>;
}
