import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';

// The isolated OneTool workspace excludes .github. Install from the full clone.
const repo = new URL('../../', import.meta.url);
const template = new URL('github-setup/templates/workflows/pages.yml', repo);
const directory = new URL('.github/workflows/', repo);
const target = new URL('pages.yml', directory);
const contents = readFileSync(template, 'utf8');
mkdirSync(directory, { recursive: true });
if (!existsSync(target)) {
  writeFileSync(target, contents, { flag: 'wx' });
  console.log('Created .github/workflows/pages.yml');
} else if (readFileSync(target, 'utf8').replaceAll('\r\n', '\n') === contents.replaceAll('\r\n', '\n')) {
  console.log('Pages workflow is already installed.');
} else {
  console.error('Existing .github/workflows/pages.yml differs. Review the template and merge manually.');
  process.exitCode = 1;
}
