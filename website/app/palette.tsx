'use client';

import { useEffect, useRef, useState } from 'react';
import type { Destination } from './project';

export function Palette({ items }: { items: Destination[] }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState('');
  const [index, setIndex] = useState(0);
  const parts = query.toLowerCase().trim().split(/\s+/);
  const results = items.filter(item => parts.every(word => `${item.group} ${item.name}`.toLowerCase().includes(word)));
  function open() {
    dialog.current?.showModal();
    search.current?.focus();
  }
  useEffect(() => {
    function shortcut(e: KeyboardEvent) {
      if (!(e.metaKey || e.ctrlKey) || e.key.toLowerCase() !== 'k') return;
      e.preventDefault();
      if (dialog.current?.open) dialog.current.close();
      else open();
    }
    window.addEventListener('keydown', shortcut);
    return () => window.removeEventListener('keydown', shortcut);
  }, []);
  useEffect(() => {
    if (dialog.current?.open) document.getElementById(`result-${index}`)?.scrollIntoView({block: 'nearest'});
  }, [index, query]);
  return <>
    <button className="trigger" aria-label="Search pages and headings (Ctrl or Command K)" onClick={open}>
      <svg width="17" height="17" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.7" aria-hidden="true"><circle cx="8" cy="8" r="6"/><path d="m12.2 12.2 6 6"/></svg><kbd>⌘ K</kbd>
    </button>
    <dialog ref={dialog} className="palette" aria-label="Find a page or section" onClose={() => { setQuery(''); setIndex(0); }} onClick={e => { if (e.target === e.currentTarget) e.currentTarget.close(); }}>
      <div className="query">
        <input ref={search} value={query} placeholder="Search pages and headings…" aria-label="Search pages and headings" role="combobox" aria-expanded="true" aria-controls="results" aria-autocomplete="list" aria-activedescendant={results.length ? `result-${index}` : undefined}
          onChange={e => { setQuery(e.target.value); setIndex(0); }}
          onKeyDown={e => {
            if (!results.length || e.nativeEvent.isComposing) return;
            if (e.key === 'Enter') {
              dialog.current?.close();
              window.location.assign(results[index].href);
            } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
              e.preventDefault();
              setIndex((index + (e.key === 'ArrowDown' ? 1 : -1) + results.length) % results.length);
            }
          }}/>
        <button onClick={() => dialog.current?.close()} aria-label="Close search">Esc</button>
      </div>
      <div id="results" role="listbox" aria-label="Search results">
        {results.map((item, i) => <a role="option" tabIndex={-1} aria-selected={i === index} id={`result-${i}`} href={item.href} key={item.href} onClick={() => dialog.current?.close()}>{item.name}<small>{item.group}</small></a>)}
      </div>
      {!results.length && <p role="status">No matching pages or headings.</p>}
    </dialog>
  </>;
}
