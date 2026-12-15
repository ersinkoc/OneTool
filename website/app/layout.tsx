import type { Metadata } from 'next';
import '@fontsource-variable/geist';
import '@fontsource-variable/geist-mono';
import './globals.css';
import './reading.css';
import { Menu } from './controls';
import { Palette } from './palette';
import { destinations } from './library';
import { sitePath, source } from './project';

const art = {
  '--mark': `url("${sitePath('/mark.svg')}")`,
  '--loop': `url("${sitePath('/loop.svg')}")`,
} as React.CSSProperties;

const title = 'OneTool — Four tools. One coding agent.';
const description = 'Review code, edit files and run tests from your terminal with OneTool. Tools run in offline Docker. Sign in with ChatGPT, resume sessions and control when edits sync.';
export const metadata: Metadata = {
  title, description, icons: { icon: sitePath('/mark.svg') },
  openGraph: { title, description, type: 'website', siteName: 'OneTool' },
};

function Brand() {
  return <a className="brand" href={sitePath('/')}><span aria-hidden="true"/>OneTool</a>;
}

export default function Layout({ children }: { children: React.ReactNode }) {
  return <html lang="en" data-scroll-behavior="smooth"><body id="home" style={art}>
    <a className="skip" href="#main">Skip to content</a>
    <header><div className="wrap bar"><Brand/><Menu/><Palette items={destinations()}/></div></header>
    {children}
    <footer><div className="wrap bar"><Brand/><a href={`${source}/LICENSE`}>MIT license</a><a href={sitePath('/docs/security/')}>Security</a><a href={`${source}/roadmap.md`}>Roadmap</a><a href="#home">Back to top ↑</a></div></footer>
  </body></html>;
}
