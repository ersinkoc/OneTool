"""Offline live/v1 planning and analysis. Never starts OneTool or a model."""
import argparse
from collections import Counter
from decimal import Decimal
from hashlib import sha256
import json
from pathlib import Path
import shutil
import subprocess

SUITE = Path(__file__).resolve().parent / 'v1'


def require(condition, message):
    if not condition:
        raise ValueError(message)


def fixture(root=SUITE):
    manifest = json.loads((root / 'manifest.json').read_bytes())
    require((manifest['source'], manifest['suite']) == ('live', 'live/v1'), 'wrong suite')
    files = {path.relative_to(root).as_posix(): sha256(path.read_bytes()).hexdigest()
             for path in root.rglob('*') if path.is_file() and path != root / 'manifest.json'}
    require(files == manifest['sha256'], 'fixture file list or SHA-256 mismatch')
    return manifest


def digest(manifest):
    return sha256(json.dumps(manifest, sort_keys=True).encode()).hexdigest()


def plan(manifest):
    attempts = manifest['rounds'] * len(manifest['tasks'])
    return {**manifest, 'manifest_digest': digest(manifest), 'attempts': attempts,
            'nominal_tokens': attempts * manifest['budgets']['tokens'],
            'warning': 'Each attempt may exceed its token threshold by one response.'}


def preflight(manifest):
    root = SUITE.parents[2]
    for tool in ('git', 'docker', 'onetool'):
        require(shutil.which(tool), f'missing executable: {tool}')

    def run(*cmd):
        return subprocess.check_output(cmd, cwd=root, text=True, timeout=60).strip()

    require(not run('git', 'status', '--porcelain'), 'dirty checkout')
    return {**plan(manifest), 'commit': run('git', 'rev-parse', 'HEAD'),
            'fixture_revision': run('git', 'rev-parse', 'HEAD:tests/live/v1'),
            'binary_sha256': sha256(Path(shutil.which('onetool')).read_bytes()).hexdigest(),
            'docker': run('docker', '--version'),
            'image_id': run('docker', 'image', 'inspect', '--format', '{{.Id}}', manifest['image'])}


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
            'expected_rate': outcomes['expected'] / len(records),
            'solvable_rate': verified / solved if solved else None,
            'verified_rate': verified / eligible if eligible else None,
            'tokens': sum(tokens) if None not in tokens else None,
            'estimated_usd': str(sum(costs)) if None not in costs else None,
            'outcomes': dict(outcomes), 'findings': findings(records)}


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
            'all_summary': summary(records, prices),
            'warm_summary': summary(records[len(manifest['tasks']):], prices),
            'rounds': [summary([pair for pair in records if pair[1]['round'] == r], prices)
                       for r in range(manifest['rounds'])]}


def compare(before, after):
    for field in ('model', 'effort', 'fixture_revision'):
        require(before['header'][field] == after['header'][field], f'different {field}')
    deltas = {}
    for group in ('all_summary', 'warm_summary'):
        deltas[group] = {key: after[group][key] - before[group][key]
                         for key in ('expected_rate', 'verified_rate', 'solvable_rate')}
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
    modes.add_argument('--report', type=Path)
    modes.add_argument('--compare', type=Path, nargs=2, metavar=('BASE', 'CURRENT'))
    parser.add_argument('--markdown', action='store_true')
    parser.add_argument('--prices', nargs=3, metavar=('INPUT', 'CACHED', 'OUTPUT'))
    args = parser.parse_args()
    try:
        manifest = fixture()
        prices = [Decimal(v) for v in args.prices or []]
        require(all(p.is_finite() and p >= 0 for p in prices), 'invalid price')
        if args.report:
            result = report(args.report, manifest, prices)
        elif args.compare:
            result = compare(*(report(p, manifest, prices) for p in args.compare))
        else:
            require(not args.markdown and not prices, 'use --report or --compare')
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
