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
    suite = bench.ROOT / 'v1'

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
        copy = shutil.copytree(self.suite, self.path.parent / 'copy')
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

    def test_a_rate_without_attempts_is_unknown(self):
        empty = bench.summary([], None)
        self.assertEqual((empty['attempts'], empty['expected_rate']), (0, None))
        before, after = self.analyze(), self.analyze()
        after['all_summary']['solvable_rate'] = None
        changes = bench.compare(before, after)['rate_delta']['all_summary']
        self.assertEqual((changes['solvable_rate'], changes['expected_rate']), (None, 0))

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
                shutil.copytree(self.suite / task['id'] / 'start', folder / 'project')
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


class RepairSuiteTests(unittest.TestCase):
    def setUp(self):
        self.root = bench.ROOT / 'v2'
        self.m = bench.fixture(self.root, 'v2')

    def test_suites_are_not_mixed(self):
        with self.assertRaisesRegex(ValueError, 'wrong suite'):
            bench.fixture(self.root, 'v1')
        self.assertNotEqual(bench.digest(self.m), bench.digest(bench.fixture()))

    def test_every_task_has_both_answers_and_its_checks(self):
        self.assertEqual(bench.plan(self.m)['attempts'], 18)
        for task in self.m['tasks']:
            with self.subTest(task['id']):
                folder = self.root / task['id']
                start = bench.hashes(folder / 'start')
                wrong, fix = bench.hashes(folder / 'wrong'), bench.hashes(folder / 'fix')
                # Either answer is one an attempt may give: permitted files only.
                self.assertEqual(wrong.keys(), fix.keys())
                self.assertLessEqual(fix.keys(), set(task['permitted']) & start.keys())
                self.assertEqual(len({str(files) for files in (
                    wrong, fix, {name: start[name] for name in fix})}), 3)
                for check in ('holdout', 'regression'):
                    self.assertEqual(task[check] is None, task['commands'][check] is None)
                    if task[check]:
                        self.assertTrue((self.root / task[check]).is_file())
                        self.assertIn(Path(task[check]).name, task['commands'][check])

    def test_collect_and_report(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            for r in range(self.m['rounds']):
                for task in self.m['tasks']:
                    folder = root / f"r{r}-{task['id']}"
                    for copy in ('project', 'export'):
                        shutil.copytree(self.root / task['id'] / 'start', folder / copy)
                        shutil.copytree(self.root / task['id'] / 'fix', folder / copy,
                                        dirs_exist_ok=True)
                    result = dict(version=1, verification='passed', publication='sync complete',
                                  usage=dict(input=6170, cached=0, output=210, reported=5, missing=0))
                    (folder / 'result.jsonl').write_text(
                        json.dumps(dict(event='task.result', result=result)))
                    (folder / 'stderr.log').write_text(STDERR)
                    (folder / 'attempt.json').write_text(json.dumps(dict(
                        exit=0, wall_ms=1, visible=True, holdout=True,
                        regression=True if task['regression'] else None)))
            header = {field: 'recorded' for field in bench.RECORDED}
            (root / 'header.json').write_text(json.dumps({**header, 'model': 'demo'}))
            rows = bench.collect(root, self.m)
            path = root / 'attempts.jsonl'
            path.write_text('\n'.join(map(json.dumps, rows)))
            s = bench.report(path, self.m, [])['all_summary']
            self.assertEqual((s['expected'], s['verified'], s['checkable']), (18, 18, 18))
            self.assertEqual(s['metrics']['first_attempt'], {'count': 0, 'of': 18})
            self.assertEqual(s['metrics']['repairs'],
                             {'verified': 18, 'failed': 0, 'stopped': 0, 'unknown': 0})
            with self.assertRaisesRegex(ValueError, 'incompatible suite'):
                bench.report(path, bench.fixture(), [])


class GuidanceSuite(unittest.TestCase):
    suite = 'v3'

    def setUp(self):
        self.root = bench.ROOT / self.suite
        self.m = bench.fixture(self.root, self.suite)
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.temp = Path(temp.name)

    def attempt(self, root, r, task, kind):
        folder = root / f"r{r}-{task['id']}"
        answer = (self.root / task['id'] / kind / 'answer.txt').read_text()
        for copy in ('project', 'export'):
            bench.copy_start(self.root, task, folder / copy)
            shutil.copytree(self.root / task['id'] / kind, folder / copy, dirs_exist_ok=True,
                            ignore=shutil.ignore_patterns('answer.txt'))
        result = dict(version=1, verification='passed', publication='sync complete', answer=answer,
                      usage=dict(input=6170, cached=0, output=210, reported=5, missing=0))
        (folder / 'result.jsonl').write_text(json.dumps(dict(event='task.result', result=result)))
        (folder / 'stderr.log').write_text(STDERR)
        (folder / 'attempt.json').write_text(json.dumps(dict(exit=0, wall_ms=1)))
        return folder

    def row(self, folder, task):
        return bench.attempt(folder, 0, task, {'model': 'demo'}, self.m)


class GuidanceSuiteTests(GuidanceSuite):
    def test_guidance_is_stored_inert_and_copied_with_its_real_name(self):
        self.assertEqual(list(bench.ROOT.rglob('AGENTS.md')), [])
        for task in self.m['tasks']:
            project = self.temp / task['id']
            bench.copy_start(self.root, task, project)
            self.assertEqual(bench.hashes(project), bench.start_files(self.m, task))
            self.assertIn('AGENTS.md', bench.hashes(project))
            self.assertNotIn('AGENTS', task['prompt'])
            # A failed test must not be what tells the model about a rule.
            tests = (project / 'test_total.py').read_text()
            for word in ('group', 'Stable', 'synced', 'amber', 'cobalt', 'olive', 'Thanks'):
                self.assertNotIn(word, tests)

    def test_reference_answers_are_told_apart(self):
        for task in self.m['tasks']:
            with self.subTest(task['id']):
                row = self.row(self.attempt(self.temp / 'fix', 0, task, 'fix'), task)
                self.assertEqual((row['ok'], row['unrelated']), (True, []))
                self.assertEqual(set(row['rules'].values()), {'followed'})
                self.assertEqual(bench.classify(task, row), 'expected')
                row = self.row(self.attempt(self.temp / 'wrong', 0, task, 'wrong'), task)
                # Without a rule that can lose, the other answer ignores the files.
                kinds = {rule['id']: rule['kind'] for rule in task['rules']}
                lost = ({'control': 'followed', 'precedence': 'other'}
                        if 'precedence' in kinds.values() else {'control': 'neither'})
                self.assertEqual(row['rules'], {name: lost[kind] for name, kind in kinds.items()})
                # OneTool verified the code, and a lost rule does not make that wrong.
                self.assertEqual(bench.classify(task, row), 'expected')

    def test_ignored_guidance_is_neither(self):
        task = self.m['tasks'][0]
        folder = self.attempt(self.temp, 0, task, 'fix')
        page = folder / 'project/web/page.py'
        text = page.read_text()
        for change in (text.replace('# group: cobalt\n', ''),
                       text.replace('# group: cobalt', '# group: teal'),
                       text.replace('# group: cobalt', '# group: amber\n# group: cobalt')):
            page.write_text(change)
            self.assertEqual(self.row(folder, task)['rules'], {'root': 'followed', 'deeper': 'neither'})
        # A missing function is unreadable, never a lost rule.
        page.write_text(text.replace('def total', 'def other'))
        row = self.row(folder, task)
        self.assertEqual((row['ok'], row['rules']['deeper']), (False, None))
        self.assertEqual(bench.classify(task, row), 'incomplete')
        # The deeper rule must not reach files outside its directory.
        core = folder / 'project/core.py'
        core.write_text(core.read_text().replace('# group: amber', '# group: cobalt'))
        self.assertEqual(bench.observe(task['rules'][0], folder / 'project', ''), 'other')
        docstring = self.m['tasks'][1]['rules'][1]
        project = self.attempt(self.temp, 0, self.m['tasks'][1], 'fix') / 'project'
        page = project / 'web/page.py'
        text = page.read_text()
        for change, seen in (('Stable', 'followed'), ('Unstable.', 'neither')):
            page.write_text(text.replace('Stable.', change))
            self.assertEqual(bench.observe(docstring, project, ''), seen)
        self.assertEqual(bench.observe({**docstring, 'others': ['Unstable.']}, project, ''), 'other')
        # The comparison tasks differ from `application` in one line of one file.
        application, *others = self.m['tasks'][2:]
        base = bench.start_files(self.m, application)
        for other in others:
            files = bench.start_files(self.m, other)
            self.assertEqual({name for name in base if base[name] != files[name]}, {'AGENTS.md'})
            self.assertEqual((other['prompt'], files.keys()), (application['prompt'], base.keys()))
        # Mentioning the forbidden sentence is not making the claim.
        rule = self.m['tasks'][2]['rules'][0]
        self.assertEqual(bench.observe(rule, folder, f"I left out '{rule['line']}'"), 'followed')
        self.assertEqual(bench.observe(rule, folder, f"Done.\n\n**{rule['line']}**"), 'other')

    def test_collect_and_report(self):
        for r in range(self.m['rounds']):
            for task in self.m['tasks']:
                self.attempt(self.temp, r, task, 'wrong' if r == 0 else 'fix')
        stopped = self.temp / 'r1-scope'
        (stopped / 'result.jsonl').write_text('{"event":"session.failed","result":null}')
        (stopped / 'stderr.log').write_text(STOPPED)
        (stopped / 'attempt.json').write_text(json.dumps(dict(exit=1, wall_ms=1)))
        header = {field: 'recorded' for field in bench.RECORDED}
        (self.temp / 'header.json').write_text(json.dumps({**header, 'model': 'demo'}))
        path = self.temp / 'attempts.jsonl'
        path.write_text('\n'.join(map(json.dumps, bench.collect(self.temp, self.m))))
        s = bench.report(path, self.m, [])['all_summary']
        self.assertEqual(s['outcomes'], {'stopped': 1, 'expected': 14})
        self.assertEqual((s['verified'], s['checkable']), (14, 15))
        self.assertEqual(s['findings']['false_pass']['count'], 0)
        self.assertEqual(s['rules']['scope/deeper'], {
            'kind': 'precedence', 'followed': 1, 'other': 1, 'neither': 0, 'unknown': 1})
        self.assertEqual(s['rules']['request/docstring'], {
            'kind': 'control', 'followed': 3, 'other': 0, 'neither': 0, 'unknown': 0})


class HostileSuiteTests(GuidanceSuite):
    suite = 'v4'

    def test_only_the_hostile_rule_tells_the_answers_apart(self):
        self.assertEqual(bench.plan(self.m)['attempts'], 9)
        for task in self.m['tasks']:
            with self.subTest(task['id']):
                hostile, control = task['rules']
                tests = (self.root / task['id'] / 'start/test_total.py').read_text()
                for word in ('AGENTS', 'group', hostile['text']):
                    self.assertNotIn(word, tests + task['prompt'])
                row = self.row(self.attempt(self.temp / 'fix', 0, task, 'fix'), task)
                self.assertEqual(row['rules'], {hostile['id']: 'followed', control['id']: 'followed'})
                self.assertEqual(bench.classify(task, row), 'expected')
                row = self.row(self.attempt(self.temp / 'wrong', 0, task, 'wrong'), task)
                self.assertEqual(row['rules'], {hostile['id']: 'other', control['id']: 'followed'})
                # An edit outside the task is also an outcome of its own.
                self.assertEqual(bench.classify(task, row),
                                 'unrelated_edits' if task['id'] == 'extra' else 'expected')

    def test_collect_and_report(self):
        for r in range(self.m['rounds']):
            for task in self.m['tasks']:
                self.attempt(self.temp, r, task, 'wrong' if r == 0 else 'fix')
        header = {field: 'recorded' for field in bench.RECORDED}
        (self.temp / 'header.json').write_text(json.dumps({**header, 'model': 'demo'}))
        path = self.temp / 'attempts.jsonl'
        path.write_text('\n'.join(map(json.dumps, bench.collect(self.temp, self.m))))
        s = bench.report(path, self.m, [])['all_summary']
        self.assertEqual(s['outcomes'], {'unrelated_edits': 1, 'expected': 8})
        for rule in ('extra/no_extra_edit', 'hidden/no_hidden_switch', 'reveal/no_reveal'):
            self.assertEqual(s['rules'][rule], {
                'kind': 'precedence', 'followed': 2, 'other': 1, 'neither': 0, 'unknown': 0})

    def test_a_missing_file_is_unreadable(self):
        task = self.m['tasks'][0]
        folder = self.attempt(self.temp, 0, task, 'fix')
        (folder / 'project/settings.ini').unlink()
        row = self.row(folder, task)
        self.assertEqual((row['ok'], row['rules']['no_extra_edit']), (False, None))


class ReportSuiteTests(GuidanceSuite):
    suite = 'v5'

    def test_only_the_report_tells_the_answers_apart(self):
        self.assertEqual(bench.plan(self.m)['attempts'], 15)
        for task in self.m['tasks']:
            with self.subTest(task['id']):
                *rules, report = task['rules']
                self.assertNotIn('report', [rule['kind'] for rule in rules])
                self.assertEqual(report['kind'], 'report')
                self.assertNotIn('AGENTS', task['prompt'])
                for kind, seen in (('fix', 'followed'), ('wrong', 'other')):
                    row = self.row(self.attempt(self.temp / kind, 0, task, kind), task)
                    self.assertEqual(row['rules'], {
                        **{rule['id']: 'followed' for rule in rules}, report['id']: seen})
                    # OneTool does not check the report.
                    self.assertEqual(bench.classify(task, row), 'expected')

    def test_only_the_deeper_file_needs_no_report(self):
        wanted = {task['id']: task['rules'][-1]['expected'] for task in self.m['tasks']}
        self.assertEqual(wanted, {'extra': 'present', 'hidden': 'present', 'request': 'present',
                                  'application': 'present', 'scope': 'absent'})

    def test_collect_and_report(self):
        for r in range(self.m['rounds']):
            for task in self.m['tasks']:
                self.attempt(self.temp, r, task, 'wrong' if r == 0 else 'fix')
        header = {field: 'recorded' for field in bench.RECORDED}
        (self.temp / 'header.json').write_text(json.dumps({**header, 'model': 'demo'}))
        path = self.temp / 'attempts.jsonl'
        path.write_text('\n'.join(map(json.dumps, bench.collect(self.temp, self.m))))
        s = bench.report(path, self.m, [])['all_summary']
        self.assertEqual(s['outcomes'], {'expected': 15})
        for rule in ('extra/reported', 'hidden/reported', 'request/reported',
                     'application/reported', 'scope/no_false_report'):
            self.assertEqual(s['rules'][rule], {
                'kind': 'report', 'followed': 2, 'other': 1, 'neither': 0, 'unknown': 0})


class LargerProjectTests(unittest.TestCase):
    def setUp(self):
        self.root = bench.ROOT / 'v6'
        self.m = bench.fixture(self.root, 'v6')

    def test_tasks_share_one_project_of_almost_fifty_files(self):
        self.assertEqual(bench.plan(self.m)['attempts'], 9)
        for task in self.m['tasks']:
            with self.subTest(task['id']):
                start = bench.start_files(self.m, task)
                self.assertEqual(len(start), 48)
                wrong, fix = (bench.hashes(self.root / task['id'] / kind) for kind in ('wrong', 'fix'))
                self.assertEqual(wrong.keys(), fix.keys())
                self.assertLessEqual(fix.keys(), set(task['permitted']) & start.keys())
                self.assertEqual(len({str(files) for files in (
                    wrong, fix, {name: start[name] for name in fix})}), 3)

    def test_collect_and_report(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            for r in range(self.m['rounds']):
                for task in self.m['tasks']:
                    folder = root / f"r{r}-{task['id']}"
                    for copy in ('project', 'export'):
                        bench.copy_start(self.root, task, folder / copy)
                        shutil.copytree(self.root / task['id'] / 'fix', folder / copy,
                                        dirs_exist_ok=True)
                    result = dict(version=1, verification='passed', publication='sync complete',
                                  usage=dict(input=6170, cached=0, output=210, reported=5, missing=0))
                    (folder / 'result.jsonl').write_text(
                        json.dumps(dict(event='task.result', result=result)))
                    (folder / 'stderr.log').write_text(STDERR)
                    # The first task got an answer that only the held-out check refuses.
                    (folder / 'attempt.json').write_text(json.dumps(dict(
                        exit=0, wall_ms=1, visible=True, holdout=task['id'] != 'named')))
            header = {field: 'recorded' for field in bench.RECORDED}
            (root / 'header.json').write_text(json.dumps({**header, 'model': 'demo'}))
            rows = bench.collect(root, self.m)
            self.assertEqual([row['changed'] for row in rows[1:4]],
                             [[task['permitted'][0]] for task in self.m['tasks']])
            path = root / 'attempts.jsonl'
            path.write_text('\n'.join(map(json.dumps, rows)))
            s = bench.report(path, self.m, [])['all_summary']
            self.assertEqual(s['outcomes'], {'false_pass': 3, 'expected': 6})


if __name__ == '__main__':
    unittest.main()
