import json
from decimal import Decimal
from pathlib import Path
import shutil
import tempfile
import unittest

import benchmark as bench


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
