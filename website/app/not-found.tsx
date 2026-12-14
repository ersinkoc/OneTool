import { sitePath } from './project';

export default function NotFound() {
  return <main className="wrap" id="main" style={{ padding: "75px 0 110px" }}>
    <div className="prose">
      <h1>Page not found</h1>
      <p>This page does not exist. Return to the <a href={sitePath('/')}>OneTool home page</a> or read the <a href={sitePath('/docs/installation/')}>installation guide</a>.</p>
    </div>
  </main>;
}
