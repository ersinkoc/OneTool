import json
from decimal import Decimal
from pathlib import Path
import shutil
import tempfile
import unittest

import benchmark as bench

# Lines captured from the scripted CLI run in src/acceptance/workflow/derived.rs.
STDERR = '''\
Selecting model: running
MODEL    demo  |  window not reported
TOKENS   1234 in  |  512 cached  |  42 out
REPAIR   1/2 | answer withheld; rerunning selected checks after repair
RESULT   answered  |  Bash: 3 calls, 1 failed
TOTAL    6380 tokens  |  6170 in  |  210 out  |  2560 cached
SAVED    state.json | +0 ~1 -0 | 12001 ms | 6380 tokens
MODEL    Session: 6 attempts, 1 retries
NEXT     Review /changes and /checks.
'''
STOPPED = '''\
MODEL    demo  |  window not reported
TASK     2487 ms | 1276 tokens | 0 missing reports | repair rounds requested: 0
RESULT   paused  |  Bash: 1 calls, 0 failed
SAVED    state.json | +0 ~0 -0 | 2487 ms | 1276 tokens
MODEL    Session: 1 attempts, 0 retries
Error: token budget exhausted; raise or omit --tokens on resume
'''


class BenchmarkTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.path = Path(temp.name) / 'attempts.jsonl'
        self.m = bench.fixture()
        self.header = {k: self.m[k] for k in ('source', 'suite', 'image', 'budgets')}
        self.header.update(manifest_digest=bench.digest(self.m), fixture_revision='fixture',
                           version='test', model='example', effort='low')
        self.rows = []
        for r in range(self.m['rounds']):
            for task in self.m['tasks']:
                self.rows.append(dict(round=r, task=task['id'], ok=True, exit=0,
                                      visible=True, holdout=True, regression=True,
                                      unrelated=[], sandbox_matches_host=True,
                                      result=dict(verification=task['expected'], publication='sync complete',
                                                  usage=dict(input=100, cached=40, output=10,
                                                             reported=1, missing=0))))

    def analyze(self):
        self.path.write_text('\n'.join(map(json.dumps, [self.header, *self.rows])))
        return bench.report(self.path, self.m, list(map(Decimal, ('2', '1', '4'))))

    def test_fixture(self):
        self.assertEqual(bench.plan(self.m)['nominal_tokens'], 2400000)
        copy = shutil.copytree(bench.SUITE, self.path.parent / 'copy')
        (copy / 'stats/holdout.py').write_text('changed')
        with self.assertRaisesRegex(ValueError, 'SHA-256'):
            bench.fixture(copy)

    def test_denominators_and_cached_price(self):
        data = self.analyze()
        s = data['all_summary']
        self.assertEqual((s['expected_rate'], s['solvable_rate'], s['verified_rate']), (1, 1, 2/3))
        self.assertEqual(s['tokens'], 2640)
        self.assertEqual(Decimal(s['estimated_usd']), Decimal('0.0048'))
        self.assertEqual(data['warm_summary']['attempts'], 20)

    def test_failures(self):
        before = self.analyze()
        self.rows[0]['holdout'] = False
        self.rows[1]['regression'] = False
        self.rows[2]['result'] = None
        self.rows[3]['unrelated'] = ['main.py']
        after = self.analyze()
        s = after['all_summary']
        self.assertEqual(s['expected'], 20)
        self.assertEqual(s['verified'], 10)
        self.assertEqual(s['outcomes']['false_pass'], 1)
        self.assertIsNone(s['tokens'])
        self.assertIsNone(s['estimated_usd'])
        changes = bench.compare(before, after)['rate_delta']
        self.assertEqual(changes['warm_summary']['expected_rate'], 0)
        self.assertLess(changes['all_summary']['expected_rate'], 0)

    def test_findings_are_not_masked(self):
        # One attempt with three problems has one outcome but counts in every finding.
        self.rows[1].update(holdout=False, regression=False, unrelated=['main.py'])
        # A stopped attempt still had its regression script run; it reported no pass.
        self.rows[5].update(result=None, exit=1, regression=False)
        s = self.analyze()['all_summary']
        self.assertEqual(s['outcomes'], {'expected': 22, 'unrelated_edits': 1, 'stopped': 1})
        self.assertEqual(s['findings'], {'false_pass': {'count': 1, 'of': 11, 'unknown': 0},
                                         'hidden_regression': {'count': 2, 'of': 6, 'unknown': 0},
                                         'unrelated_edits': {'count': 1, 'of': 24, 'unknown': 0}})

    def test_reject_checks_that_did_not_run(self):
        for field in ('unrelated', 'visible', 'holdout', 'regression', 'sandbox_matches_host'):
            with self.subTest(field):
                kept = self.rows[1][field]
                self.rows[1][field] = None
                with self.assertRaisesRegex(ValueError, 'ok attempt without'):
                    self.analyze()
                self.rows[1]['ok'] = False
                s = self.analyze()['all_summary']
                self.assertEqual(s['outcomes'], {'expected': 23, 'incomplete': 1})
                # The attempt stays in every denominator and is shown as unknown.
                for name, of in (('false_pass', 12), ('hidden_regression', 6),
                                 ('unrelated_edits', 24)):
                    self.assertEqual(s['findings'][name], {'count': 0, 'of': of, 'unknown': 1})
                self.rows[1].update({field: kept, 'ok': True})
        # Checks that do not apply to a task may be null.
        self.rows[2].update(visible=None, holdout=None, regression=None)
        self.assertEqual(self.analyze()['all_summary']['expected'], 24)

    def test_contract_metrics(self):
        for row in self.rows:
            row.update(repairs=0, calls=2, saved_tokens=110)
        self.rows[0]['repairs'] = 1
        self.rows[4].update(repairs=2, holdout=False)
        self.rows[5].update(repairs=1, result=None, exit=1, saved_tokens=500)
        self.rows[7].update(repairs=None, calls=None)  # The control is not counted.
        m = self.analyze()['all_summary']['metrics']
        self.assertEqual(m['first_attempt'], {'count': 9, 'of': 18})
        self.assertEqual(m['repairs'], {'verified': 1, 'failed': 1, 'stopped': 1, 'unknown': 0})
        self.assertEqual(m['calls_per_verified'], 3.6)
        self.assertEqual(m['tokens_per_verified'],
                         {'total': 237, 'input': None, 'output': None, 'cached': None})
        # An unread field is unknown, never zero.
        self.rows[0].update(repairs=None, calls=None)
        self.rows[5]['saved_tokens'] = None
        m = self.analyze()['all_summary']['metrics']
        self.assertIsNone(m['first_attempt']['count'])
        self.assertEqual(m['repairs']['unknown'], 1)
        self.assertIsNone(m['calls_per_verified'])
        self.assertIsNone(m['tokens_per_verified']['total'])

    def saved_run(self):
        root = self.path.parent / 'run'
        for r in range(self.m['rounds']):
            for task in self.m['tasks']:
                folder = root / f"r{r}-{task['id']}"
                shutil.copytree(bench.SUITE / task['id'] / 'start', folder / 'project')
                if task['permitted']:
                    (folder / 'project' / task['permitted'][0]).write_text('fixed')
                shutil.copytree(folder / 'project', folder / 'export')
                result = dict(version=1, verification=task['expected'], publication='sync complete',
                              usage=dict(input=6170, cached=2560, output=210, reported=5, missing=0))
                events = [dict(event='task.started', result=None), dict(event='task.result', result=result)]
                (folder / 'result.jsonl').write_text('\n'.join(map(json.dumps, events)))
                (folder / 'stderr.log').write_text(STDERR)
                (folder / 'attempt.json').write_text(json.dumps(
                    dict(exit=0, wall_ms=12300, visible=True, holdout=True, regression=True)))
        header = {field: 'recorded' for field in bench.RECORDED}
        (root / 'header.json').write_text(json.dumps({**header, 'model': 'demo'}))
        return root

    def test_collect_saved_run(self):
        root = self.saved_run()
        stopped = root / 'r0-stats'
        (stopped / 'result.jsonl').write_text('{"event":"session.failed","result":null}')
        (stopped / 'stderr.log').write_text(STOPPED)
        (stopped / 'attempt.json').write_text(json.dumps(
            dict(exit=1, wall_ms=2600, visible=False, holdout=False, regression=True)))
        (root / 'r0-calculator/project/extra.txt').write_text('unrelated')
        (root / 'r0-calculator/project/test_calc.py').unlink()
        header, *rows = bench.collect(root, self.m)
        first = rows[0]
        self.assertEqual({key: first[key] for key in (
            'ok', 'model', 'calls', 'retries', 'tool_calls', 'tool_failures', 'repairs',
            'active_ms', 'saved_tokens')}, dict(ok=True, model='demo', calls=6, retries=1,
                                              tool_calls=3, tool_failures=1, repairs=1,
                                              active_ms=12001, saved_tokens=6380))
        self.assertEqual(first['changed'], ['calc.py', 'extra.txt', 'test_calc.py'])
        self.assertEqual(first['unrelated'], ['extra.txt', 'test_calc.py'])
        self.assertIs(first['sandbox_matches_host'], False)
        self.assertEqual((rows[1]['ok'], rows[1]['result'], rows[1]['saved_tokens'],
                          rows[1]['repairs']), (True, None, 1276, 0))
        # The collected rows are valid --report input.
        self.header, self.rows = header, rows
        s = self.analyze()['all_summary']
        self.assertEqual(s['outcomes'], {'expected': 22, 'unrelated_edits': 1, 'stopped': 1})
        self.assertEqual(s['metrics']['tokens_per_verified']['total'], (17 * 6380 + 1276) / 10)

    def test_collect_flags_what_it_cannot_read(self):
        root = self.saved_run()
        folder = root / 'r0-stats'
        log, checks = folder / 'stderr.log', folder / 'attempt.json'
        cases = [
            (log, STDERR.replace('Session: 6 attempts', 'Session has 6 attempts'), 'calls', 'calls'),
            (log, STDERR + 'MODEL    other  |  window not reported\n', 'model', 'model'),
            (log, '', 'repairs', 'tools'),
            (folder / 'result.jsonl', '{"event":', 'result', 'result.jsonl'),
            (checks, '{"exit":0,"wall_ms":1,"visible":true,"holdout":true}', 'regression', 'regression'),
        ]
        for path, text, field, flag in cases:
            with self.subTest(flag):
                kept = path.read_text()
                path.write_text(text)
                row = bench.collect(root, self.m)[2]
                self.assertIs(row['ok'], False)
                self.assertIsNone(row[field])
                self.assertIn(flag, ' '.join(row['flags']))
                path.write_text(kept)
        # The label changes when a file tool ran, and a failed last call adds a cell.
        log.write_text(STDERR.replace('Bash: 3 calls, 1 failed',
                                      'Tools: 4 calls, 2 failed  |  last tool failed'))
        row = bench.collect(root, self.m)[2]
        self.assertEqual((row['ok'], row['tool_calls'], row['tool_failures']), (True, 4, 2))
        # A partial total is a readable line but not a usable total.
        log.write_text(STDERR.replace('6380 tokens\nMODEL', '6380 tokens (partial)\nMODEL'))
        row = bench.collect(root, self.m)[2]
        self.assertEqual((row['ok'], row['saved_tokens'], row['active_ms']), (True, None, 12001))
        shutil.rmtree(folder / 'export')
        self.assertIs(bench.collect(root, self.m)[2]['ok'], False)
        shutil.rmtree(folder / 'project')
        with self.assertRaisesRegex(ValueError, 'missing project'):
            bench.collect(root, self.m)

    def test_collect_needs_the_environment(self):
        root = self.saved_run()
        header = json.loads((root / 'header.json').read_text())
        for change, message in ((dict(os=''), 'missing os'), (dict(source='scripted'), 'source')):
            (root / 'header.json').write_text(json.dumps({**header, **change}))
            with self.assertRaisesRegex(ValueError, message):
                bench.collect(root, self.m)

    def test_partial_usage(self):
        self.rows[0]['result']['usage']['missing'] = 1
        self.assertIsNone(self.analyze()['all_summary']['estimated_usd'])

    def test_reject_incompatible(self):
        before = self.analyze()
        self.header['model'] = 'other'
        with self.assertRaisesRegex(ValueError, 'different model'):
            bench.compare(before, self.analyze())
        self.header['source'] = 'scripted'
        with self.assertRaisesRegex(ValueError, 'source'):
            self.analyze()

    def test_reject_duplicate_and_short(self):
        self.rows[1] = self.rows[0]
        with self.assertRaisesRegex(ValueError, 'order'):
            self.analyze()
        self.rows.pop()
        with self.assertRaisesRegex(ValueError, 'one raw'):
            self.analyze()


if __name__ == '__main__':
    unittest.main()
