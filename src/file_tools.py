"""Embedded in the Rust binary, executed only by isolated Python inside /work."""
import base64
import contextlib
import hashlib
import io
import json
import os
import secrets
import stat
import sys

LIMIT = 8192
MAX_BYTES = 8 * 1024 * 1024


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


def patch(action, parent, name, info, text):
    old = action['old_text']
    at = text.find(old)
    if at < 0:
        raise Conflict('Missing or stale anchor; read_file again')
    if text.find(old, at + 1) >= 0:
        raise Conflict('Ambiguous anchor; include more context')
    updated = text.replace(old, action['new_text'], 1).encode('utf-8')
    if not updated or len(updated) > MAX_BYTES:
        raise Conflict('Patch would empty the file or exceed the file limit')
    tmp = '.onetool-' + secrets.token_hex(16)
    fd = os.open(tmp, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600, dir_fd=parent)
    try:
        with os.fdopen(fd, 'wb') as dest:
            dest.write(updated)
            os.fchmod(dest.fileno(), info.st_mode & 0o777)
        now = os.stat(name, dir_fd=parent, follow_symlinks=False)
        if not os.path.samestat(info, now) or now.st_ctime_ns != info.st_ctime_ns:
            raise Conflict('File changed during patch; read_file again')
        os.replace(tmp, name, src_dir_fd=parent, dst_dir_fd=parent)
    finally:
        with contextlib.suppress(FileNotFoundError):
            os.unlink(tmp, dir_fd=parent)
    return 'Applied one replacement'


def lines(data):
    for number, line in enumerate(io.BytesIO(data), 1):
        yield number, line.rstrip(b'\r\n').decode('utf-8')


def search(paths, query):
    hits = []
    size = 0
    scanned = 0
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
            if query not in line:
                continue
            if len(hits) == 100:
                return '\n'.join(hits) + '\n[truncated]'
            hit = f'{path}:{number}:{line}'
            hits.append(hit)
            size += len(hit) + 1
            if size > LIMIT:
                return '\n'.join(hits)
    return '\n'.join(hits) or 'No matches'


def execute(action, selection):
    if action['op'] == 'search':
        return search(selection, action['query'])
    with opened(action['path']) as (parent, name, info, data):
        if hashlib.sha256(data).digest() != base64.b64decode(selection, validate=True):
            raise Conflict('File differs from checkpoint; refresh with bash')
        if b'\x00' in data:
            raise Conflict('Expected UTF-8 text, not binary data')
        text = data.decode('utf-8')
        if action['op'] == 'apply_patch':
            return patch(action, parent, name, info, text)
        rows = []
        for number, line in lines(data):
            if number > action['end_line']:
                break
            if number >= action['start_line']:
                rows.append(f'{number}: {line}')
        return '\n'.join(rows) or 'End of file'


try:
    result(execute(*json.load(sys.stdin)))
except Conflict as error:
    result(str(error), False)
except (OSError, UnicodeError):
    result('Cannot access regular UTF-8 file; check path, links and permissions', False)
