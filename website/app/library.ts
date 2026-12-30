import { readFileSync } from 'node:fs';
import { posix } from 'node:path';
import { sitePath, source, type Destination } from './project';

// Only these repository files become public pages. Route input is never a filename.
const entries = [
  ['installation', 'Installation', 'docs/installation.md'],
  ['cli', 'CLI reference', 'docs/cli.md'],
  ['workspace', 'Sync & recovery', 'docs/workspace.md'],
  ['runtime', 'Runtime limits', 'docs/runtime.md'],
  ['security', 'Security & privacy', 'SECURITY.md'],
  ['contributing', 'Contributing', 'CONTRIBUTING.md'],
  ['changelog', 'Changelog', 'CHANGELOG.md'],
];

// Level 2 and 3 headings get ids so repository links such as cli.md#preserved-regressions resolve.
function headings(text: string) {
  const result: { id: string; name: string; line: number; level: number }[] = [];
  const seen = new Map<string, number>();
  let fence = '';
  text.split(/\r?\n/).forEach((line, index) => {
    const marker = line.match(/^(?: {0,3})(`{3,}|~{3,})/);
    if (marker) {
      if (!fence) fence = marker[1];
      else if (marker[1][0] === fence[0] && marker[1].length >= fence.length && line.slice(marker[0].length).trim() === '') fence = '';
      return;
    }
    const level = line.startsWith('## ') ? 2 : line.startsWith('### ') ? 3 : 0;
    if (fence || !level) return;
    const name = line.slice(level + 1).replace(/\[([^\]]+)\]\([^)]+\)/g, '$1').replaceAll('`','').trim();
    const version = level === 2 && name.match(/^(\d+\.\d+\.\d+)\b/);
    const base = version ? `v${version[1]}` : name.toLowerCase().replace(/[^a-z0-9 -]/g, '').replace(/ /g, '-');
    // Repeated names (Added, Fixed under each release) get -1, -2 suffixes, as on GitHub.
    const count = seen.get(base) ?? 0;
    seen.set(base, count + 1);
    const id = count ? `${base}-${count}` : base;
    result.push({ name, id, line: index + 1, level });
  });
  return result;
}

export const library = entries.map(([slug, title, file]) => {
  const text = readFileSync(`../${file}`, 'utf8');
  const anchors = headings(text);
  return { slug, title, file, text, anchors, sections: anchors.filter(h => h.level === 2),
    href: sitePath(slug === 'changelog' ? '/changelog/' : `/docs/${slug}/`) };
});
export type Guide = (typeof library)[number];

export function release() {
  // Only dated headings are published; undated candidate headings have no tag or binaries yet.
  const latest = library.find(g => g.slug === 'changelog')?.sections
    .find(s => /^v\d/.test(s.id) && /\d{4}-\d{2}-\d{2}$/.test(s.name));
  if (!latest) throw new Error('No published release in CHANGELOG.md');
  return latest.id.slice(1);
}

export function destinations(): Destination[] {
  return [
    { name: 'Home', group: 'OneTool', href: sitePath('/') },
    { name: 'ChatGPT login · OpenAI sign-in', group: 'OneTool', href: sitePath('/#login') },
    { name: 'Interactive demo', group: 'OneTool', href: sitePath('/#demo') },
    { name: 'Compare workspace modes', group: 'OneTool', href: sitePath('/#workspace') },
    { name: 'Install OneTool', group: 'OneTool', href: sitePath('/#install') },
    { name: 'First task · Build a calculator', group: 'OneTool', href: sitePath('/#first-task') },
    { name: 'Working modes · --mode auto, ask, plan, review, edit', group: 'OneTool', href: sitePath('/#publish-title') },
    { name: 'Publish policies · --publish always, verified, ask, never', group: 'OneTool', href: sitePath('/#publish') },
    { name: 'Protected files · Do not change the tests', group: 'OneTool', href: sitePath('/docs/cli/#protected-files') },
    { name: 'Large projects · thousands of files, --only, .onetoolignore', group: 'OneTool', href: sitePath('/docs/workspace/#large-projects') },
    { name: 'Saved sessions · /status /map /context /checks /compact /usage /budget /checkpoints', group: 'OneTool', href: sitePath('/#session') },
    { name: 'Automation · --non-interactive --json --jsonl --export-result', group: 'OneTool', href: sitePath('/#automation') },
    { name: 'FAQ · API keys, offline use, privacy and failed tests', group: 'OneTool', href: sitePath('/#faq') },
    ...library.flatMap(g => [
      { name: g.title, group: 'Reference', href: g.href },
      ...g.sections.map(s => ({ name: s.name, group: g.title, href: `${g.href}#${s.id}` })),
    ]),
  ];
}

export function linkFor(file: string, href: string) {
  if (href.startsWith('/') && !href.startsWith('//')) return sitePath(href);
  if (!href || /^(https?:|mailto:|#|\/)/i.test(href)) return href;
  const hashAt = href.indexOf('#');
  const beforeHash = hashAt >= 0 ? href.slice(0, hashAt) : href;
  const hash = hashAt >= 0 ? href.slice(hashAt + 1) : '';
  const queryAt = beforeHash.indexOf('?');
  const relative = queryAt >= 0 ? beforeHash.slice(0, queryAt) : beforeHash;
  const query = queryAt >= 0 ? beforeHash.slice(queryAt) : '';
  const path = posix.join(posix.dirname(file), relative);
  const guide = library.find(g => g.file === path);
  return (guide?.href ?? `${source}/${path}`) + query + (hash ? `#${hash}` : '');
}
