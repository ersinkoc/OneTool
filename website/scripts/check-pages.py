"""Verify the static project export before publishing it to GitHub Pages."""
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urljoin, urlsplit
import os

ROOT = Path(__file__).resolve().parents[1] / 'out'
PREFIX = os.environ.get('PAGES_BASE_PATH', '').rstrip('/') + '/'
DOMAIN = 'onetool.oxog.dev'
ORIGIN = 'https://' + DOMAIN


class Links(HTMLParser):
    def __init__(self):
        super().__init__()
        self.urls = []
        self.ids = set()

    def handle_starttag(self, tag, attrs):
        for name, value in attrs:
            if name in ('href', 'src') and value:
                self.urls.append(value)
            if name == 'id':
                self.ids.add(value)


def check():
    pages = {}
    for path in ROOT.rglob('index.html'):
        page = Links()
        page.feed(path.read_text(encoding='utf-8'))
        pages[path] = page
    expected = ['index.html', 'changelog/index.html', 'mark.svg', 'loop.svg']
    expected += [f'docs/{slug}/index.html' for slug in
                 ('installation', 'cli', 'workspace', 'runtime', 'contributing', 'security')]
    for file in expected:
        if not (ROOT / file).is_file():
            raise SystemExit(f'Missing export: {file}')
    cname = ROOT / 'CNAME'
    if not cname.is_file() or cname.read_text(encoding='utf-8').strip() != DOMAIN:
        raise SystemExit(f'Expected out/CNAME to contain {DOMAIN}')
    for path, page in pages.items():
        origin = ORIGIN + PREFIX + path.relative_to(ROOT).as_posix()
        for value in page.urls:
            url = urlsplit(urljoin(origin, value))
            if url.netloc != DOMAIN:
                continue
            if not url.path.startswith(PREFIX):
                raise SystemExit(f'{path}: {value} escapes {PREFIX}')
            target = ROOT / unquote(url.path[len(PREFIX):])
            if target.is_dir():
                target /= 'index.html'
            if not target.is_file():
                raise SystemExit(f'{path}: missing target {value}')
            if url.fragment and target in pages and unquote(url.fragment) not in pages[target].ids:
                raise SystemExit(f'{path}: missing heading {value}')
    print(f'Checked {len(pages)} static pages under {PREFIX}')


if __name__ == '__main__':
    check()
