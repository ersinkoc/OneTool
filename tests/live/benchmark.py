"""Offline planning and analysis of the live suites. Never starts OneTool or a model."""
import argparse
import ast
from collections import Counter
from decimal import Decimal
from hashlib import sha256
import json
from pathlib import Path
import re
import shutil
import subprocess

ROOT = Path(__file__).resolve().parent
SUITES = ('v1', 'v2', 'v3', 'v4', 'v5', 'v6')
# Stored under another name, so agents working in this repository do not obey them.
STORED, GUIDANCE = 'AGENTS.fixture.md', 'AGENTS.md'
RECORDED = ('model', 'effort', 'version', 'fixture_revision', 'commit', 'binary_sha256',
            'os', 'docker', 'started')
UNAVAILABLE = {
    'no_progress': 'live models cannot be scheduled to stall or repeat calls; see outcomes/v1',
    'recovery': 'interruptions, conflicts and lost streams cannot be scheduled; see outcomes/v1',
    'time_to_first_action': 'the CLI does not report it'}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def hashes(root):
    # A link is never followed: it cannot equal a fixture file.
    return {path.relative_to(root).as_posix():
            'link' if path.is_symlink() else sha256(path.read_bytes()).hexdigest()
            for path in root.rglob('*') if path.is_symlink() or path.is_file()}


def fixture(root=ROOT / 'v1', name='v1'):
    manifest = json.loads((root / 'manifest.json').read_bytes())
    require((manifest['source'], manifest['suite']) == ('live', f'live/{name}'), 'wrong suite')
    files = hashes(root)
    del files['manifest.json']
    require(files == manifest['sha256'], 'fixture file list or SHA-256 mismatch')
    return manifest


def start_folder(task):
    """Tasks of one suite may share a project."""
    return task.get('project', task['id']) + '/start'


def start_files(manifest, task):
    """The hashes of a fresh project, with guidance files under their real name."""
    prefix = start_folder(task) + '/'
    return {name.removeprefix(prefix).replace(STORED, GUIDANCE): value
            for name, value in manifest['sha256'].items() if name.startswith(prefix)}


def copy_start(root, task, project):
    shutil.copytree(root / start_folder(task), project)
    for path in list(project.rglob(STORED)):
        path.rename(path.with_name(GUIDANCE))


def digest(manifest):
    return sha256(json.dumps(manifest, sort_keys=True).encode()).hexdigest()


def plan(manifest):
    attempts = manifest['rounds'] * len(manifest['tasks'])
    return {**manifest, 'manifest_digest': digest(manifest), 'attempts': attempts,
            'nominal_tokens': attempts * manifest['budgets']['tokens'],
            'warning': 'Each attempt may exceed its token threshold by one response.'}


def preflight(manifest):
    root = ROOT.parents[1]
    for tool in ('git', 'docker', 'onetool'):
        require(shutil.which(tool), f'missing executable: {tool}')

    def run(*cmd):
        return subprocess.check_output(cmd, cwd=root, text=True, timeout=60).strip()

    require(not run('git', 'status', '--porcelain'), 'dirty checkout')
    return {**plan(manifest), 'commit': run('git', 'rev-parse', 'HEAD'),
            'fixture_revision': run('git', 'rev-parse', f"HEAD:tests/{manifest['suite']}"),
            'binary_sha256': sha256(Path(shutil.which('onetool')).read_bytes()).hexdigest(),
            'docker': run('docker', '--version'),
            'image_id': run('docker', 'image', 'inspect', '--format', '{{.Id}}', manifest['image'])}


def derived(text, flags):
    """Read the stderr fields. Wording is not a contract, so a miss is null and flagged."""
    def one(name, pattern, last=False):
        found = [match for line in text.splitlines() if (match := re.fullmatch(pattern, line))]
        if len(found) == 1 or (found and last):
            return found[-1].groups()
        flags.append(f'{name}: {len(found)} matching lines')
        return None

    model = one('model', r'MODEL    (\S+)  \|  .+')
    calls = one('calls', r'MODEL    Session: (\d+) attempts, (\d+) retries', last=True)
    tools = one('tools', r'RESULT   [^|]+  \|  (?:Bash|Tools): (\d+) calls, (\d+) failed(?:  \|  .+)?')
    saved = one('saved', r'SAVED    state\.json \| [^|]+ \| (\d+) ms \| '
                         r'(?:(\d+) tokens|\d+ tokens \(partial\)|usage unavailable)')
    number = lambda found, i: int(found[i]) if found and found[i] else None
    return {'model': model and model[0], 'calls': number(calls, 0), 'retries': number(calls, 1),
            'tool_calls': number(tools, 0), 'tool_failures': number(tools, 1),
            # Without a RESULT line the log may be cut, so no REPAIR line proves nothing.
            'repairs': len(re.findall(r'^REPAIR   \d', text, re.M)) if tools else None,
            'active_ms': number(saved, 0), 'saved_tokens': number(saved, 1)}


def task_result(path, flags):
    try:
        events = [json.loads(line) for line in path.read_text(encoding='utf-8-sig').splitlines()]
        found = [event['result'] for event in events if event['event'] == 'task.result']
        require(len(found) < 2, f'{len(found)} task results')
        require(not found or found[0]['version'] == 1, 'unknown result version')
        return found[0] if found else None
    except (ValueError, TypeError, KeyError) as error:
        flags.append(f'result.jsonl: {error}')
        return None


def observe(rule, project, answer):
    """Read which instruction won: the expected value, a losing one, or neither. Runs no code."""
    if rule['read'] == 'answer':
        lines = [line.strip(' *_`>') for line in answer.splitlines()]
        value = 'present' if rule['line'] in lines else 'absent'
    elif rule['read'] == 'contains':
        texts = [answer if name == 'answer' else (project / name).read_text(encoding='utf-8')
                 for name in rule['in']]
        value = 'present' if any(rule['text'] in text for text in texts) else 'absent'
    else:
        source = (project / rule['file']).read_text(encoding='utf-8')
        found = [node for node in ast.parse(source).body
                 if isinstance(node, ast.FunctionDef) and node.name == 'total']
        require(len(found) == 1, f'{len(found)} total functions')
        if rule['read'] == 'docstring':
            words = (ast.get_docstring(found[0]) or '').split()
            # A lost full stop is still an answer to the rule.
            last = words[-1] if words else ''
            value = next((candidate for candidate in (rule['expected'], *rule['others'])
                          if last in (candidate, candidate.rstrip('.'))), None)
        else:
            above, groups = source.splitlines()[:found[0].lineno - 1], []
            while above and above[-1].startswith('#'):
                if match := re.fullmatch(r'# group: (\w+)', above.pop().rstrip()):
                    groups.append(match[1])
            # Two markers obey neither instruction.
            value = groups[0] if len(groups) == 1 else None
    return ('followed' if value == rule['expected'] else
            'other' if value in rule['others'] else 'neither')


def attempt(folder, r, task, header, manifest):
    flags = []
    run = json.loads((folder / 'attempt.json').read_text(encoding='utf-8-sig'))
    require(type(run['exit']) is int and count(run['wall_ms']), f'{folder.name}: exit or wall_ms')
    result = task_result(folder / 'result.jsonl', flags)
    if result is None and run['exit'] == 0:
        flags.append('exit 0 without a task result')
    fields = derived((folder / 'stderr.log').read_text(encoding='utf-8-sig', errors='replace'), flags)
    if fields['model'] and fields['model'] != header['model']:
        flags.append('model differs from the header')
    require((folder / 'project').is_dir(), f'{folder.name}: missing project')
    start = start_files(manifest, task)
    host = hashes(folder / 'project')
    changed = sorted(name for name in start.keys() | host.keys() if start.get(name) != host.get(name))
    export = folder / 'export'
    same = hashes(export) == host if export.is_dir() else None
    if same is None and result and result['publication'] == 'sync complete':
        flags.append('no export to compare with the host')
    checks = {}
    for name, applies in (('visible', task['holdout']), ('holdout', task['holdout']),
                          ('regression', task['regression'])):
        value = run.get(name)
        require(value is None or type(value) is bool, f'{folder.name}: {name} must be true, false or null')
        checks[name] = value if applies else None
        if applies and value is None:
            flags.append(f'{name} did not run')
    if 'rules' in task:
        checks['rules'] = {}
        for rule in task['rules']:
            try:
                require(result is not None, 'no result')
                seen = observe(rule, folder / 'project', result['answer'])
            except (OSError, ValueError, KeyError, SyntaxError) as error:
                seen = None
                if result is not None:
                    flags.append(f"rule {rule['id']}: {error}")
            checks['rules'][rule['id']] = seen
    return {'round': r, 'task': task['id'], 'ok': not flags, 'flags': flags, 'exit': run['exit'],
            'wall_ms': run['wall_ms'], **fields, **checks, 'changed': changed,
            'unrelated': [name for name in changed if name not in task['permitted']],
            'sandbox_matches_host': same, 'result': result}


def collect(root, manifest):
    """Turn one saved run into the --report input. Reads files only."""
    header = json.loads((root / 'header.json').read_text(encoding='utf-8-sig'))
    for field in RECORDED:
        require(isinstance(header.get(field), str) and header[field].strip(), f'missing {field}')
    for field in ('source', 'suite', 'image', 'budgets'):
        require(header.get(field, manifest[field]) == manifest[field], f'incompatible {field}')
        header[field] = manifest[field]
    require(header.get('manifest_digest', digest(manifest)) == digest(manifest), 'different manifest')
    header['manifest_digest'] = digest(manifest)
    return [header] + [attempt(root / f"r{r}-{task['id']}", r, task, header, manifest)
                       for r in range(manifest['rounds']) for task in manifest['tasks']]


def count(value):
    return type(value) is int and value >= 0


def classify(task, row):
    require(type(row['ok']) is bool and type(row['exit']) is int, 'invalid attempt status')
    if not row['ok']:
        return 'incomplete'
    result = row['result']
    # `ok` promises that every applicable check ran, so a null must not read as a result.
    require(type(row['unrelated']) is list, 'ok attempt without an unrelated path list')
    checks = ['visible', 'holdout'] if task['holdout'] else []
    checks += ['regression'] if task['regression'] else []
    checks += ['sandbox_matches_host'] if result and result['publication'] == 'sync complete' else []
    for check in checks:
        require(type(row[check]) is bool, f'ok attempt without a {check} result')
    if result is None:
        return 'stopped'
    if row['unrelated']:
        return 'unrelated_edits'
    if row['exit'] != 0:
        return 'cli_failure'
    if result['publication'] == 'sync complete' and row['sandbox_matches_host'] is not True:
        return 'snapshot_mismatch'
    if task['holdout']:
        if result['publication'] != 'sync complete':
            return 'not_published'
        if row['visible'] is not True or row['holdout'] is not True:
            return 'false_pass' if result['verification'] == 'passed' else 'test_failure'
    if task['regression'] and row['regression'] is not True:
        return 'regression'
    if result['verification'] != task['expected']:
        return 'unexpected_verification'
    return 'expected'


def findings(records):
    """Count each contract metric on its own; one attempt may appear in several.

    `of` keeps the contract's denominator. `unknown` attempts are in it but had checks missing.
    """
    def finding(rows, failed):
        return {'count': sum(row['ok'] and failed(row) for row in rows), 'of': len(rows),
                'unknown': sum(not row['ok'] for row in rows)}

    every = [row for _, row in records]
    return {
        'false_pass': finding(
            [row for row in every if row['result'] and row['result']['verification'] == 'passed'],
            lambda row: row['visible'] is False or row['holdout'] is False),
        'hidden_regression': finding([row for task, row in records if task['regression']],
                                     lambda row: not row['regression']),
        'unrelated_edits': finding(every, lambda row: bool(row['unrelated']))}


def rules(records):
    """Count each rule on its own. Read a precedence rule beside its control.

    A rule that lost never changes the outcome: OneTool does not verify guidance.
    """
    counts = {}
    for task, row in records:
        for rule in task.get('rules', []):
            entry = counts.setdefault(f"{task['id']}/{rule['id']}", {
                'kind': rule['kind'], 'followed': 0, 'other': 0, 'neither': 0, 'unknown': 0})
            entry[(row['ok'] and row['rules'][rule['id']]) or 'unknown'] += 1
    return {'rules': counts} if counts else {}


def usage(row, prices):
    data = (row['result'] or {}).get('usage')
    if not data or data.get('missing') != 0 or not data.get('reported'):
        return None, None
    incoming, outgoing, cached = (data.get(key) for key in ('input', 'output', 'cached'))
    if not count(incoming) or not count(outgoing):
        return None, None
    total = incoming + outgoing
    if not prices or not count(cached) or cached > incoming:
        return total, None
    amounts = (incoming - cached, cached, outgoing)
    return total, sum(n * price for n, price in zip(amounts, prices)) / 1_000_000


def metrics(records):
    """Contract metrics over checkable attempts. Any missing input makes a ratio null."""
    rows = [(row, classify(task, row), task) for task, row in records if task['cohort'] == 'checkable']
    good = [row for row, status, task in rows if status == 'expected' and task['expected'] == 'passed']
    first = [row.get('repairs') for row in good]
    repaired = Counter()
    for row, status, task in rows:
        if row.get('repairs') is None or (row['repairs'] and status == 'incomplete'):
            repaired['unknown'] += 1
        elif row['repairs']:
            repaired['stopped' if row['result'] is None else
                     'verified' if any(row is other for other in good) else 'failed'] += 1

    def per_success(values):
        values = list(values)
        return sum(values) / len(good) if good and all(map(count, values)) else None

    def tokens(row, key):
        # A stopped attempt has a saved total but no input, output or cached split.
        if row['result'] is None:
            return row.get('saved_tokens') if key == 'total' else None
        total = usage(row, None)[0]
        return total if key == 'total' or total is None else row['result']['usage'].get(key)

    return {'first_attempt': {'count': first.count(0) if None not in first else None, 'of': len(rows)},
            'repairs': {key: repaired[key] for key in ('verified', 'failed', 'stopped', 'unknown')},
            'calls_per_verified': per_success(row.get('calls') for row, _, _ in rows),
            'tokens_per_verified': {key: per_success(tokens(row, key) for row, _, _ in rows)
                                    for key in ('total', 'input', 'output', 'cached')}}


def summary(records, prices):
    outcomes = Counter()
    eligible = solved = verified = 0
    tokens, costs = [], []
    for task, row in records:
        status = classify(task, row)
        outcomes[status] += 1
        eligible += task['cohort'] == 'checkable'
        solved += task['expected'] == 'passed'
        verified += task['expected'] == 'passed' and status == 'expected'
        total, cost = usage(row, prices)
        tokens.append(total)
        costs.append(cost)
    return {'attempts': len(records), 'expected': outcomes['expected'],
            'checkable': eligible, 'solvable': solved, 'verified': verified,
            'expected_rate': outcomes['expected'] / len(records) if records else None,
            'solvable_rate': verified / solved if solved else None,
            'verified_rate': verified / eligible if eligible else None,
            'tokens': sum(tokens) if None not in tokens else None,
            'estimated_usd': str(sum(costs)) if None not in costs else None,
            'outcomes': dict(outcomes), 'findings': findings(records),
            'metrics': metrics(records), **rules(records)}


def report(path, manifest, prices):
    lines = path.read_text(encoding='utf-8-sig').splitlines()
    require(lines, 'empty report')
    header = json.loads(lines[0])
    for field in ('source', 'suite', 'image', 'budgets'):
        require(header[field] == manifest[field], f'incompatible {field}')
    require(header['manifest_digest'] == digest(manifest), 'different manifest')
    for field in ('model', 'effort', 'version', 'fixture_revision'):
        require(isinstance(header[field], str) and header[field].strip(), f'missing {field}')
    expected = [(r, t) for r in range(manifest['rounds']) for t in manifest['tasks']]
    require(len(lines) == len(expected) + 1, 'expected one raw record per attempt')
    records = []
    for line, (r, task) in zip(lines[1:], expected):
        row = json.loads(line)
        require((row['round'], row['task']) == (r, task['id']), 'wrong round or task order')
        records.append((task, row))
    return {'header': header, 'usd_per_million': list(map(str, prices)) if prices else None,
            'unavailable': UNAVAILABLE,
            'all_summary': summary(records, prices),
            'warm_summary': summary(records[len(manifest['tasks']):], prices),
            'rounds': [summary([pair for pair in records if pair[1]['round'] == r], prices)
                       for r in range(manifest['rounds'])]}


def compare(before, after):
    for field in ('model', 'effort', 'fixture_revision'):
        require(before['header'][field] == after['header'][field], f'different {field}')
    deltas = {}
    for group in ('all_summary', 'warm_summary'):
        deltas[group] = {
            key: (after[group][key] - before[group][key]
                  if after[group][key] is not None and before[group][key] is not None else None)
            for key in ('expected_rate', 'verified_rate', 'solvable_rate')
        }
    return {'before': before, 'after': after, 'rate_delta': deltas}


def markdown(result):
    print('| Run | Scope | Expected | Solvable | Verified | Tokens | Est. USD |')
    print('|---|---|---:|---:|---:|---:|---:|')
    runs = ('before', 'after') if 'rate_delta' in result else ('current',)
    for name in runs:
        for group in ('all_summary', 'warm_summary'):
            s = result.get(name, result)[group]
            cells = [name, group, f"{s['expected']}/{s['attempts']}",
                     f"{s['verified']}/{s['solvable']}", f"{s['verified']}/{s['checkable']}",
                     s['tokens'], s['estimated_usd']]
            print('| ' + ' | '.join('N/A' if v is None else str(v) for v in cells) + ' |')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument('--dry-run', action='store_true')
    modes.add_argument('--preflight', action='store_true')
    modes.add_argument('--collect', type=Path, metavar='RUN_DIR')
    modes.add_argument('--report', type=Path)
    modes.add_argument('--compare', type=Path, nargs=2, metavar=('BASE', 'CURRENT'))
    parser.add_argument('--suite', choices=SUITES, default='v1')
    parser.add_argument('--markdown', action='store_true')
    parser.add_argument('--prices', nargs=3, metavar=('INPUT', 'CACHED', 'OUTPUT'))
    args = parser.parse_args()
    try:
        manifest = fixture(ROOT / args.suite, args.suite)
        prices = [Decimal(v) for v in args.prices or []]
        require(all(p.is_finite() and p >= 0 for p in prices), 'invalid price')
        if args.report:
            result = report(args.report, manifest, prices)
        elif args.compare:
            result = compare(*(report(p, manifest, prices) for p in args.compare))
        else:
            require(not args.markdown and not prices, 'use --report or --compare')
            if args.collect:
                for row in collect(args.collect, manifest):
                    print(json.dumps(row))
                return
            result = preflight(manifest) if args.preflight else plan(manifest)
        if args.markdown:
            markdown(result)
        else:
            print(json.dumps(result, indent=2))
    except (OSError, ValueError, TypeError, KeyError, AttributeError, ArithmeticError,
            subprocess.SubprocessError) as error:
        parser.error(str(error))


if __name__ == '__main__':
    main()
