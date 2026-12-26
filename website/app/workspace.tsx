'use client';

import { useState } from 'react';
import { sitePath } from './project';

const modes = [
  {
    name: 'Isolated', command: 'onetool --isolated', input: 'Empty /work', output: 'Explicit export',
    headline: 'Start with a blank canvas.',
    detail: 'Try a prototype without importing project files. Resume from a local checkpoint or export the result to a new folder.',
    guide: '/docs/workspace/', labels: ['No project files', 'Empty workspace', 'Local checkpoint'],
  },
  {
    name: 'Synced', command: 'onetool', input: 'Filtered snapshot', output: 'Guarded sync',
    headline: 'Work in an existing project.',
    detail: 'OneTool edits a filtered copy. By default, you review the diff before syncing changes back. Conflicts, deletions and renames block sync.',
    guide: '/docs/workspace/#automatic-synchronization', labels: ['Project snapshot', 'Private working copy', 'Check & sync'],
  },
  {
    name: 'One-shot', command: `onetool run --source ./src 'Count files by extension in /input.'`, input: 'Read-only /input', output: 'Answer only',
    headline: 'Get an answer without saving a session.',
    detail: 'Start without sharing files, or use --source to give Bash a read-only copy at /input. The workspace lasts one task. There’s no checkpoint or write-back.',
    guide: '/docs/cli/#disposable-tasks', labels: ['Read-only snapshot', 'Temporary workspace', 'Terminal output'],
  },
];

function Stack({ mode }: { mode: number }) {
  const isolated = mode === 0;
  const temporary = mode === 2;
  const plates = [
    <path key="files" d="M-36 19V-22H-9L0-12H36V19ZM-36-7H36"/>,
    <path key="box" d="M-28-15L0-30 28-15V15L0 30-28 15ZM-28-15L0 0 28-15M0 0V30M-14-23L14-8V5"/>,
    <path key="result" d={temporary ? 'M-30-20L-8 0-30 20M0 20H32' : isolated ? 'M-27-25H27V25H-27ZM-13-25V-6H13V-25M-12 25V8H12V25' : 'M-32 0L-9 22 32-21'}/>,
  ];
  return <svg className="stack" viewBox="0 0 560 460" aria-hidden="true">
    <defs>
      <linearGradient id="plate" x2="1" y2="1"><stop stopColor="#333e37"/><stop offset="1" stopColor="#111512"/></linearGradient>
      <linearGradient id="core" x2="1" y2="1"><stop stopColor="#bbff69"/><stop offset="1" stopColor="#6bbb4d"/></linearGradient>
      <pattern id="mesh" width="20" height="10" patternUnits="userSpaceOnUse"><path d="M0 5 10 0 20 5 10 10Z" stroke="currentColor" fill="none" opacity=".11" strokeWidth=".6"/></pattern>
      <path id="surface" d="M-155 0 0-76 155 0 0 76Z"/>
    </defs>
    <g transform="translate(202 38)" stroke="#62766a" strokeDasharray="3 6" opacity=".65">
      {[-140, 0, 140].map(x => <path key={x} d={`M${x} 0v382`}/>)}
    </g>
    <g key={mode}>
      {[2,1,0].map(i => {
        const muted = isolated && i === 0;
        const hot = i === 1;
        const line = hot ? '#d3ffa2' : '#82998a';
        return <g key={i} transform={`translate(202 ${90+132*i})`}>
          <g className="plate" style={{animationDelay:`${(2-i)*65}ms`}}>
            <g opacity={muted ? .38 : 1}>
              <path d="M-155 0v14L0 90l155-76V0L0 76Z" fill={hot ? '#426b31' : '#141c18'} stroke={line}/>
              <path d="M0 76v14" stroke={line}/>
              <use href="#surface" fill={hot ? 'url(#core)' : 'url(#plate)'} stroke={line}/>
              <use href="#surface" fill="url(#mesh)" color={hot ? '#172416' : '#f0ffee'}/>
              <g stroke={hot ? '#182817' : '#c1f591'} strokeWidth="4" strokeLinejoin="round" strokeLinecap="round" fill="none" transform="scale(1.13 .88)">{plates[i]}</g>
              {muted && <path d="M-42 26 42-26" stroke="#fff" strokeWidth="3"/>}
              {[0,1,2].map(n => <circle key={n} cx={-135+9*n} cy={17+4.4*n} r="2" fill="#ceff96"/>)}
            </g>
            <path d="M117-27h37l17-17h92" fill="none" stroke="#65786a"/>
            <circle cx="117" cy="-27" r="3" fill="#bdfa68"/>
            <text x="171" y="-55" fill="#a4b4aa" fontSize="12" letterSpacing="1.5">0{i+1} / {['INPUT','DOCKER','RESULT'][i]}</text>
            <text x="171" y="-19" fill="#e9f1ea" fontSize="15">{modes[mode].labels[i]}</text>
          </g>
          {i < 2 && !muted && <path className="packets" d="M-109 40v64M108 40v64" fill="none" stroke="#bcff6a" strokeWidth="2.5" strokeDasharray="6 15"/>}
        </g>;
      })}
    </g>
  </svg>;
}

export function Workspace() {
  const [mode, choose] = useState(0);
  const current = modes[mode];
  return <section className="wrap block workspace" id="workspace" aria-labelledby="workspace-title">
    <div className="label">02 / Workspace</div>
    <h2 id="workspace-title">Where does your code go?</h2>
    <div className="lab">
      <div className="blueprint"><Stack mode={mode}/></div>
      <div className="inspector">
        <div className="switcher" role="group" aria-label="Compare workspace modes">
          {modes.map(({name},i) => <button key={name} aria-pressed={i===mode} onClick={() => choose(i)}>{name}</button>)}
        </div>
        <div aria-live="polite" aria-atomic="true">
          <div className="explanation" key={mode}>
            <h3>{current.headline}</h3><p>{current.detail}</p>
            <dl>
              <div><dt>Input</dt><dd>{current.input}</dd></div>
              <div><dt>Output</dt><dd>{current.output}</dd></div>
            </dl>
            <code>{current.command}</code>
          </div>
        </div>
        <a className="inline" href={sitePath(current.guide)}>Read the guide →</a>
      </div>
    </div>
    <p className="boundary"><strong>Offline tools, online model.</strong> Docker runs without network access. The CLI sends prompts, tool results and the file names of small projects to OpenAI in every mode.</p>
  </section>;
}
