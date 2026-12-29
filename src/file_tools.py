"""Embedded in the Rust binary, executed only by isolated Python inside /work."""
import base64
import contextlib
import hashlib
import io
import json
import os
import re
import secrets
import stat
import sys

LIMIT = 8192
MAX_BYTES = 8 * 1024 * 1024
UNREADABLE = 'Cannot access regular UTF-8 file; check path, links and permissions'


class Conflict(Exception):
    pass


def result(text, success=True):
    data = text.encode('utf-8')
    if len(data) > LIMIT:
        text = data[:LIMIT - 16].decode('utf-8', 'ignore') + '\n[truncated]'
    print(json.dumps({'success': success, 'output': text}))


@contextlib.contextmanager
def opened(path):
    # Pin every component to a directory descriptor; never resolve a link.
    parts = path.split('/')
    if any(p in ('', '.', '..') for p in parts):
        raise Conflict('Invalid relative path')
    flags = os.O_DIRECTORY | os.O_NOFOLLOW | os.O_RDONLY
    with contextlib.ExitStack() as stack:
        parent = os.open('/work', flags)
        stack.callback(os.close, parent)
        for part in parts[:-1]:
            parent = os.open(part, flags, dir_fd=parent)
            stack.callback(os.close, parent)
        name = parts[-1]
        fd = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=parent)
        stack.callback(os.close, fd)
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
            raise Conflict('Expected a regular file without links')
        with os.fdopen(fd, 'rb', closefd=False) as src:
            data = src.read(MAX_BYTES + 1)
        if len(data) > MAX_BYTES:
            raise Conflict('Expected UTF-8 text within the project limit')
        yield parent, name, info, data


def checked(data, digest):
    if hashlib.sha256(data).digest() != base64.b64decode(digest, validate=True):
        raise Conflict('File differs from checkpoint; refresh with bash')
    if b'\x00' in data:
        raise Conflict('Expected UTF-8 text, not binary data')
    return data.decode('utf-8')


def locate(text, old, start=0):
    # read_file hides the \r of a Windows line ending, so a line feed in an
    # anchor matches either ending. An anchor with a \r is literal.
    if '\r' in old or '\r' not in text:
        at = text.find(old, start)
        return (at, at + len(old)) if at >= 0 else None
    lines = map(re.escape, old.split('\n'))
    found = re.compile(r'(?:\r\n|(?<!\r)\n)'.join(lines)).search(text, start)
    return found and found.span()


def endings(text, at, old, new):
    # New lines take the line ending of the text they replace or stand in.
    if '\r' in old or '\r' in new:
        return new
    end = text.find('\n', at)
    if end < 0:
        end = text.rfind('\n', 0, at)
    return new.replace('\n', '\r\n') if end > 0 and text[end - 1] == '\r' else new


def replaced(text, edits, label):
    # Match every anchor against the same version, never an intermediate one.
    spans = []
    for index, edit in edits:
        old = edit['old_text']
        span = locate(text, old)
        if not span:
            raise Conflict(label(index) + 'Missing or stale anchor; read_file again')
        at, stop = span
        if locate(text, old, at + 1):
            raise Conflict(label(index) + 'Ambiguous anchor; include more context')
        spans.append((at, stop, index, endings(text, at, old, edit['new_text'])))
    parts = []
    end = 0
    for at, stop, index, new in sorted(spans):
        if at < end:
            raise Conflict(label(index) + 'Overlaps another edit; combine them')
        parts += [text[end:at], new]
        end = stop
    updated = ''.join(parts + [text[end:]]).encode('utf-8')
    if not updated or len(updated) > MAX_BYTES:
        raise Conflict(label(edits[0][0]) + 'Patch would empty the file or exceed the file limit')
    return updated


def stage(parent, info, data, stack):
    tmp = '.onetool-' + secrets.token_hex(16)
    fd = os.open(tmp, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600, dir_fd=parent)

    def discard():
        with contextlib.suppress(FileNotFoundError):
            os.unlink(tmp, dir_fd=parent)
    stack.callback(discard)
    with os.fdopen(fd, 'wb') as dest:
        dest.write(data)
        os.fchmod(dest.fileno(), info.st_mode & 0o777)
    return tmp


def patch(action, digests):
    edits = [action] + (action.get('more_edits') or [])
    paths = {}
    for index, edit in enumerate(edits):
        paths.setdefault(edit['path'], []).append((index, edit))

    def label(index):
        return f"Edit {index + 1} ({edits[index]['path']}), no files changed: " if len(edits) > 1 else ''

    with contextlib.ExitStack() as stack:
        ready = []
        for path, group in paths.items():
            try:
                parent, name, info, data = stack.enter_context(opened(path))
                text = checked(data, digests[path])
            except (OSError, UnicodeError):
                raise Conflict(label(group[0][0]) + UNREADABLE) from None
            ready.append((parent, name, info, data, replaced(text, group, label)))
        # Nothing is visible until every file is checked, written and current.
        # Keep a ready copy of each original so a failed group can be undone.
        files = [(p, n, i, stage(p, i, new, stack),
                  stage(p, i, old, stack) if len(ready) > 1 else None)
                 for p, n, i, old, new in ready]
        for parent, name, info, *_ in files:
            now = os.stat(name, dir_fd=parent, follow_symlinks=False)
            if not os.path.samestat(info, now) or now.st_ctime_ns != info.st_ctime_ns:
                raise Conflict('File changed during patch; read_file again')
        done = []
        try:
            for parent, name, _, new, old in files:
                os.replace(new, name, src_dir_fd=parent, dst_dir_fd=parent)
                done.append((parent, name, old))
        except OSError:
            for parent, name, old in done:
                os.replace(old, name, src_dir_fd=parent, dst_dir_fd=parent)
            raise Conflict('Cannot write patch; no files changed') from None
    if len(edits) == 1:
        return 'Applied one replacement'
    return f'Applied {len(edits)} replacements in {len(files)} file(s)'


def lines(data):
    for number, line in enumerate(io.BytesIO(data), 1):
        yield number, line.rstrip(b'\r\n').decode('utf-8')


class Page:
    """Whole rows within the reply limit, plus a marker for where to continue."""

    def __init__(self, most):
        self.rows = []
        self.size = 0
        self.most = most

    def add(self, key, row):
        data = row.encode('utf-8')
        if not self.rows and len(data) > LIMIT - 1200:
            # One oversized line must not block progress to the next one.
            row = data[:LIMIT - 1200].decode('utf-8', 'ignore') + ' [line truncated]'
            data = row.encode('utf-8')
        if len(self.rows) == self.most or self.size + len(data) > LIMIT:
            return False
        self.rows.append((key, row))
        self.size += len(data) + 1
        return True

    def text(self):
        return '\n'.join(row for _, row in self.rows)

    def truncated(self, marker):
        # The marker names the last row kept, so drop rows until both fit.
        while True:
            end = marker(self.rows[-1][0])
            if self.size + len(end.encode('utf-8')) <= LIMIT:
                return self.text() + '\n' + end
            self.size -= len(self.rows.pop()[1].encode('utf-8')) + 1


def search(paths, action):
    fold = str.casefold if action.get('ignore_case') else str
    query = fold(action['query'])
    last, _, skip = (action.get('after') or ':0').rpartition(':')
    page = Page(100)
    scanned = 0
    if not query:
        # Names only. Line 1 gives the marker the form that `after` expects.
        for path in paths:
            if path != last and not page.add(f'{path}:1', path):
                return page.truncated(lambda key: f'[truncated] after {key}')
        return page.text() or ('No more files' if last else 'No files')
    for path in paths:
        with opened(path) as (_, _, _, data):
            scanned += len(data)
            if scanned > MAX_BYTES:
                raise Conflict('Project changed during search')
            if b'\x00' in data:
                continue
            try:
                data.decode('utf-8')
            except UnicodeDecodeError:
                continue
        for number, line in lines(data):
            if query not in fold(line) or path == last and number <= int(skip):
                continue
            if not page.add(f'{path}:{number}', f'{path}:{number}:{line}'):
                return page.truncated(lambda key: f'[truncated] after {key}')
    return page.text() or ('No more matches' if last else 'No matches')


MODS = r'^\s*(?:(?:export|default|declare|public|private|protected|internal|static|final|abstract|sealed|open|override|virtual|partial|readonly|data|suspend|async|inline)\s+)*'
OUTLINES = {
    'rs': r'^\s*(?:pub(?:\([^)]*\))?\s+)?(?:(?:default|const|async|unsafe|extern(?:\s+"[^"]*")?)\s+)*(?:(?:fn|struct|enum|trait|union|mod|type|static|const)\s+\w|impl\b|macro_rules!)',
    'py pyi': r'^\s*(?:async\s+def|def|class)\s+\w',
    'js jsx ts tsx mjs cjs mts cts': MODS + r'(?:function\b|(?:class|interface|type|enum|namespace)\s+[\w$])|^(?:export\s+)?(?:const|let|var)\s+[\w$]',
    'go': r'^(?:func|type|var|const)\b',
    'java kt kts cs scala swift php': MODS + r'(?:class|interface|enum|record|struct|trait|object|namespace|protocol|extension|fun|func|function|def)\s+\w|^\s*(?:public|private|protected|internal)\s[^;=]*\(',
    'c h cc cpp cxx hh hpp': r'^(?:(?:struct|class|enum|union|typedef|namespace|template)\b|#\s*define\b|[A-Za-z_][\w\s*&:<>,~]*\([^;]*$)',
    'rb': r'^\s*(?:class|module|def)\s',
    'sh bash': r'^\s*(?:function\s+\w|[\w-]+\s*\(\))',
    'md markdown': r'^#{1,6}\s',
    'toml ini cfg': r'^\s*\[',
}


def read_files(action, digests):
    # Rows of several files, each group under its path. File text cannot pose
    # as a header or note, because every line of a file is numbered.
    page = Page(200)
    cut = lambda key: f'[truncated] stopped in {key[0]} after line {key[1]}; request the rest'
    files = {}
    shown = None
    for item in [action] + action['more_ranges']:
        path = item.get('path') or action['path']
        if path not in files:
            try:
                if digests[path] is None:
                    raise Conflict('File missing or excluded from the project')
                with opened(path) as (_, _, _, data):
                    checked(data, digests[path])
                files[path] = data, None
            except Conflict as error:
                files[path] = None, str(error)
            except (OSError, UnicodeError):
                files[path] = None, UNREADABLE
        data, problem = files[path]
        rows = [] if path == shown else [(item['start_line'] - 1, f'== {path} ==')]
        shown = path
        if problem:
            rows += [(0, f'[{problem}]')] if rows else []
        else:
            rows += range_rows(path, data, item, action.get('outline'))
        for number, row in rows:
            if not page.add((path, number), row):
                return page.truncated(cut), True
    return page.text(), any(problem is None for _, problem in files.values())


def range_rows(path, data, item, outline):
    declared = outline and outline_pattern(path)
    if outline and not declared:
        yield item['end_line'], '[No outline for this file type; read a line range or search]'
        return
    last, found = 0, False
    for number, line in lines(data):
        if number > item['end_line']:
            break
        last = number
        if number < item['start_line']:
            continue
        if not outline:
            yield number, f'{number}: {line}'
        elif row := declaration(declared, line):
            found = True
            yield number, f'{number}: {row}'
    if outline and not found:
        yield item['end_line'], '[No declarations found in this range]'
    elif not outline and last < item['end_line']:
        yield last, f'[end of file at line {last}]'


def outline_pattern(path):
    kind = path.rpartition('.')[2].lower()
    pattern = next((p for names, p in OUTLINES.items() if kind in names.split()), None)
    return pattern and re.compile(pattern)


def declaration(declared, line):
    line = line.rstrip()
    if declared.search(line[:400]):
        return line if len(line) <= 200 else line[:200] + ' [...]'


def read(action, data):
    ranges = [(r['start_line'], r['end_line'])
              for r in [action] + (action.get('more_ranges') or [])]
    first = min(start for start, _ in ranges)
    end = max(stop for _, stop in ranges)
    page = Page(200)
    if action.get('outline'):
        declared = outline_pattern(action['path'])
        if declared is None:
            return 'No outline for this file type; read a line range or search'
        for number, line in lines(data):
            if number > end:
                break
            if (number >= first and any(a <= number <= b for a, b in ranges)
                    and (row := declaration(declared, line))
                    and not page.add(number, f'{number}: {row}')):
                return page.truncated(lambda key: f'[truncated] outline continues at line {key + 1}')
        return page.text() or 'No declarations found in this range'
    found = {}
    last = 0
    for number, line in lines(data):
        if number > end:
            break
        last = number
        if number >= first and any(a <= number <= b for a, b in ranges):
            found[number] = line
    if len(ranges) == 1:
        return '\n'.join(f'{n}: {line}' for n, line in found.items()) or 'End of file'
    for start, stop in ranges:
        for number in range(start, stop + 1):
            ended = number not in found
            row = f'[end of file at line {last}]' if ended else f'{number}: {found[number]}'
            if not page.add(number, row):
                # Rows dropped for the marker are covered by the last kept line.
                return page.truncated(
                    lambda key: f'[truncated] last line shown: {key}; request the rest of the ranges')
            if ended:
                break
    return page.text()


def execute(action, selection):
    if action['op'] == 'search':
        return search(selection, action)
    if action['op'] == 'apply_patch':
        return patch(action, selection)
    if len(selection) > 1:
        return read_files(action, selection)
    with opened(action['path']) as (_, _, _, data):
        checked(data, selection[action['path']])
        return read(action, data)


try:
    reply = execute(*json.load(sys.stdin))
    result(*reply) if isinstance(reply, tuple) else result(reply)
except Conflict as error:
    result(str(error), False)
except (OSError, UnicodeError):
    result(UNREADABLE, False)
