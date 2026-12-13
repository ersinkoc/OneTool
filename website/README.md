# OneTool website

Next.js App Router project. Use Node.js 22 LTS or newer and a full repository checkout. From the repository root:

```sh
cd website
npm install
npm run dev
```

Open http://localhost:3000. No API keys, ChatGPT account or Docker instance are needed. The terminal is a scripted example, not a live shell. The installer buttons copy text only.

## GitHub Pages

Target: `https://onetool.oxog.dev/`. Both production and pull requests build at `/`, without a repository prefix. `public/CNAME` is copied into the export and checked before upload. GitHub Actions deployments still require configuring the domain in Pages settings.

1. In GitHub **Settings → Pages**, select **GitHub Actions** as the source. Set **Custom domain** to `onetool.oxog.dev` and save. In the `oxog.dev` DNS zone, point `onetool` (CNAME) to `ersinkoc.github.io` without a scheme or path. Remove conflicting records for this hostname. If using Cloudflare, select DNS only during setup. Once GitHub validates DNS and provisions the certificate, enable **Enforce HTTPS**.
2. From the repository root install the workflow and check the production export:

```sh
npm --prefix website run setup:pages
cd website
npm ci
npm run build:pages
python scripts/check-pages.py
cd ..
```

The setup command copies only `github-setup/templates/workflows/pages.yml` to `.github/workflows/pages.yml`. It refuses to overwrite a different workflow. Keep the two files in sync. The local export defaults to `/`; set `PAGES_BASE_PATH` to test a different project path. `npm start` is for the regular `npm run build` only.

3. Review the intended files and commit both the workflow and website. Do not commit `website/out/`, `node_modules/`, `.next/`, `next-env.d.ts` or `*.tsbuildinfo`. Keep `package-lock.json` tracked. Merge to `main` and follow **Actions → Publish OneTool website**. Use **Run workflow** on `main` for a manual retry.

The production workflow builds from the full checkout, validates the domain and exported HTML links, and deploys only `website/out`. Updates to the website, documentation and release notes trigger a rebuild. No personal token or `gh-pages` branch is needed.

Pull requests to `main` run the export and link checks at `/` without uploading or deploying a site. To include the workflow in your first commit, run `git add .github/workflows/pages.yml` from the repository root after `setup:pages`. If a different workflow already exists, review `git diff --no-index .github/workflows/pages.yml github-setup/templates/workflows/pages.yml` and merge the changes manually.

## Local server checks

```sh
npm run typecheck
npm run build
npm start
```

## Maintenance

- `app/library.ts` maps six guides and the changelog to static pages. Edit the original Markdown and rebuild. The first published `## [x.y.z](...)` heading in `CHANGELOG.md` supplies the homepage version; keep the newest release first. Keep installer commands in `app/controls.tsx` identical to the project README.
- Check `/docs/installation`, `/docs/cli`, and `/changelog`. Press Ctrl/⌘ K, search for a heading, select it with the arrow keys and press Enter. Escape dismisses the dialog.
- `app/signal.ts` creates the animated knot. Three.js loads in the browser after the static illustration. `public/loop.svg` remains visible when WebGL is unavailable. Fonts are bundled locally.
- Smoke test desktop and mobile layouts, keyboard navigation, reduced motion, pausing and replaying the simulation, and switching between installer commands. Clipboard access requires HTTPS or localhost.
