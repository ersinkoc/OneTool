"""Preview by default. Never commit, push or replace existing GitHub files."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
REPO = 'ersinkoc/OneTool'
API = 'repos/' + REPO
TOPICS = 'rust cli ai coding-agent ai-agent chatgpt openai docker terminal developer-tools automation llm sandbox'.split()
SETTINGS = dict(description='A terminal coding agent in Rust with four tools, offline Docker execution, resumable sessions and guarded workspace sync.',
                has_issues=True, has_discussions=True, allow_squash_merge=True,
                delete_branch_on_merge=True)
BADGES = f'''[![CI](https://github.com/{REPO}/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/{REPO}/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/{REPO})](https://github.com/{REPO}/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/{REPO}/total)](https://github.com/{REPO}/releases)
[![License](https://img.shields.io/github/license/{REPO})](LICENSE)'''


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def api(path='', method='GET', body=None, missing=False):
    cmd = ['gh', 'api', '--hostname', 'github.com', '--method', method, API + path]
    if body is not None:
        cmd += ['--input', '-']
    result = subprocess.run(cmd, input=json.dumps(body) if body is not None else None,
                            capture_output=True, encoding='utf-8')
    if result.returncode:
        if missing and 'HTTP 404' in result.stderr:
            return None
        raise SystemExit(f'{method} {path}: {result.stderr.strip()}')
    return json.loads(result.stdout) if result.stdout.strip() else True


def preflight():
    origin = subprocess.check_output(['git', 'remote', 'get-url', 'origin'], cwd=ROOT, text=True).strip()
    require(origin.rstrip('/').removesuffix('.git').lower() in
            [p + REPO.lower() for p in ('https://github.com/', 'git@github.com:', 'ssh://git@github.com/')],
            'Expected origin github.com/ersinkoc/OneTool. No changes made.')
    repo = api()
    require(repo['full_name'].lower() == REPO.lower() and repo.get('permissions', {}).get('admin')
            and repo['default_branch'] == 'main' and not repo['archived'],
            'Expected admin access, an active repository and main as default branch.')
    return repo


def checked(path):
    # Do not follow existing links or junctions into another directory.
    for component in (path, *path.parents):
        if component == ROOT:
            break
        require(not component.is_symlink() and component.resolve() == component,
                f'Unexpected link: {component}')
    return path


def files():
    planned = {}
    base = HERE / 'templates'
    for source in sorted(base.rglob('*')):
        if not checked(source).is_file():
            continue
        relative = source.relative_to(base)
        target = checked(ROOT / '.github' / relative)
        if target.exists():
            same = target.is_file() and target.read_text(encoding='utf-8') == source.read_text(encoding='utf-8')
            print('UNCHANGED' if same else 'KEEP existing; review manually:', target.relative_to(ROOT))
        elif relative.name == 'CODEOWNERS' and any((ROOT / x).exists() for x in ('CODEOWNERS', 'docs/CODEOWNERS')):
            print('KEEP existing CODEOWNERS')
        else:
            planned[target] = source.read_bytes()
    readme = checked(ROOT / 'README.md')
    raw = readme.read_bytes()
    ci = ROOT / '.github/workflows/ci.yml'
    if ci not in planned and ci.read_text(encoding='utf-8') != (base / 'workflows/ci.yml').read_text(encoding='utf-8'):
        print('SKIP badges: existing CI differs')
    elif b'![' not in raw and raw.startswith((b'# OneTool\n', b'# OneTool\r\n')):
        nl = b'\r\n' if raw.startswith(b'# OneTool\r') else b'\n'
        planned[readme] = raw.replace(b'# OneTool' + nl, b'# OneTool' + nl + nl + BADGES.encode().replace(b'\n', nl) + nl, 1)
    for path in planned:
        print('ADD badges to' if path == readme else 'CREATE', path.relative_to(ROOT))
    return planned, raw


def settings(repo):
    old = {key: repo[key] for key in SETTINGS}
    diff = {k: v for k, v in SETTINGS.items() if old[k] != v}
    for key, value in diff.items():
        print(key, repr(old[key]), '->', repr(value))
    topics = api('/topics')['names']
    merged = sorted(set(topics + TOPICS))
    require(len(merged) <= 20, 'More than 20 combined topics. Reduce TOPICS before applying.')
    reports = api('/private-vulnerability-reporting')['enabled']
    alerts = api('/vulnerability-alerts', missing=True) is not None
    updates = api('/automated-security-fixes')['enabled']
    actions = []
    if diff:
        actions.append(('', 'PATCH', diff))
    if set(merged) != set(topics):
        actions.append(('/topics', 'PUT', {'names': merged}))
    for path, enabled in [('/private-vulnerability-reporting', reports),
                          ('/vulnerability-alerts', alerts), ('/automated-security-fixes', updates)]:
        if not enabled:
            actions.append((path, 'PUT', None))
    return {'settings': old, 'topics': topics, 'private_reporting': reports,
            'alerts': alerts, 'security_fixes': updates}, actions


def protection():
    # Add a new ruleset, never replace existing branch protection or approval rules.
    rules = api('/rulesets?per_page=100')
    name = 'OneTool main CI'
    if any(r['name'] == name for r in rules):
        print('KEEP existing ruleset:', name)
        return {}, []
    require(len(rules) < 100, 'Too many rulesets for automatic review.')
    sha = api('/branches/main')['commit']['sha']
    runs = api('/actions/workflows/ci.yml/runs?branch=main&event=push&per_page=1')['workflow_runs']
    require(runs and runs[0]['head_sha'] == sha and runs[0]['conclusion'] == 'success',
            'Wait for successful push CI on the current main commit.')
    jobs = api('/actions/runs/' + str(runs[0]['id']) + '/jobs')['jobs']
    require(any(j['name'] == 'OneTool checks' and j['conclusion'] == 'success' for j in jobs),
            'Missing successful OneTool checks job.')
    body = dict(name=name, target='branch', enforcement='active',
                conditions={'ref_name': {'include': ['refs/heads/main'], 'exclude': []}},
                rules=[{'type': 'deletion'}, {'type': 'non_fast_forward'},
                       {'type': 'required_status_checks', 'parameters': {
                           'strict_required_status_checks_policy': True,
                           'required_status_checks': [{'context': 'OneTool checks'}]}}])
    return {'main': sha, 'existing_rulesets': rules}, [('/rulesets', 'POST', body)]


def main():
    parser = argparse.ArgumentParser()
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--apply', action='store_true')
    mode.add_argument('--dry-run', action='store_true')
    parser.add_argument('--protect-main', action='store_true')
    args = parser.parse_args()
    print(REPO, 'APPLY' if args.apply else 'PREVIEW')
    repo = preflight()
    planned = {}
    if args.protect_main:
        state, actions = protection()
    else:
        planned, raw = files()
        state, actions = settings(repo)
    for path, method, data in actions:
        print(method, API + path, json.dumps(data) if data else '')
    if not (actions or planned):
        print('No pending changes.')
        return
    if not args.apply:
        print('Preview only. No changes made.')
        return
    directory = Path.home() / 'OneTool-setup-backups'
    directory.mkdir(mode=0o700, exist_ok=True)
    backup = Path(tempfile.mkdtemp(dir=directory, prefix='setup-'))
    print('Backup:', backup)
    state['planned_files'] = [str(p.relative_to(ROOT)) for p in planned]
    (backup / 'before.json').write_text(json.dumps(state, indent=2), encoding='utf-8')
    readme = ROOT / 'README.md'
    if readme in planned:
        (backup / 'README.md').write_bytes(raw)
    for path, content in planned.items():
        path.parent.mkdir(parents=True, exist_ok=True)
        if path == readme:
            require(path.read_bytes() == raw, 'README changed; stopping.')
            path.write_bytes(content)
        else:
            with path.open('xb') as f:
                f.write(content)
    for path, method, data in actions:
        if path == '/topics':
            require(api(path)['names'] == state['topics'], 'Topics changed; review and rerun.')
        if path == '/rulesets':
            require(api('/branches/main')['commit']['sha'] == state['main'], 'main changed; rerun.')
        result = api(path, method, data)
        print('Applied:', method, API + path)
        if path == '/rulesets':
            print('New ruleset ID:', result['id'])
    print('Review git status and diffs. Nothing committed or pushed.')


if __name__ == '__main__':
    try:
        main()
    except (OSError, subprocess.CalledProcessError, KeyError, ValueError) as error:
        sys.exit(f'Setup stopped: {error}')
