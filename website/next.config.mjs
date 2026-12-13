// Keep regular `next dev` and `next start` at /. Pages uses a static export.
const exporting = process.env.PAGES_BASE_PATH !== undefined;
const basePath = process.env.PAGES_BASE_PATH ?? '';
if (basePath && !/^\/[A-Za-z0-9._-]+$/.test(basePath)) {
  throw new Error('Expected a Pages project path such as /onetool, without a trailing slash.');
}

/** @type {import('next').NextConfig} */
const config = {
  ...(exporting ? { output: 'export' } : {}),
  trailingSlash: true,
  basePath,
  env: { NEXT_PUBLIC_SITE_BASE: basePath },
};
export default config;
