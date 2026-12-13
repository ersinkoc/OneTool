export const repo = 'https://github.com/ersinkoc/OneTool';
export const source = `${repo}/blob/main`;
export type Destination = { name: string; group: string; href: string };

// Next prefixes its own bundles. Plain anchors, the palette and public files
// need the same base path, including when built for a project Pages site.
export function sitePath(path: string) {
  const base = process.env.NEXT_PUBLIC_SITE_BASE ?? '';
  return `${base}${path}`;
}
