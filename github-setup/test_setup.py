"""Local smoke test, no GitHub connection. Run with python -B github-setup/test_setup.py."""
import contextlib
import io
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
from unittest.mock import patch
import setup as s


class SetupTest(unittest.TestCase):
    def test_setup(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            root = home / 'repo'
            shutil.copytree(s.HERE, root / 'github-setup')
            with patch.object(s, 'ROOT', root), patch.object(s, 'HERE', root / 'github-setup'), \
                    patch.object(Path, 'home', return_value=home), patch.object(s, 'api', self.fake), \
                    patch.object(s.subprocess, 'check_output', return_value='git@github.com:ersinkoc/OneTool.git'):
                self.exercise(root)

    def fake(self, path='', method='GET', body=None, missing=False):
        if method == 'GET':
            return self.db[path]
        self.writes.append(path)
        if path == '/rulesets':
            return {'id': 12}
        if not path:
            self.db[path].update(body)
        else:
            self.db[path] = body or {'enabled': True}

    def invoke(self, *args):
        with patch.object(sys, 'argv', ['setup.py', *args]), contextlib.redirect_stdout(io.StringIO()):
            s.main()

    def exercise(self, root):
        readme = root / 'README.md'
        readme.write_bytes(b'# OneTool\r\n\r\nhello\r\n')
        release = root / '.github/workflows/release.yml'
        release.parent.mkdir(parents=True)
        release.write_text('keep')
        ci = release.with_name('ci.yml')
        repo = dict(s.SETTINGS, full_name=s.REPO, permissions={'admin': True},
                    default_branch='main', archived=False, description='old')
        run = {'head_sha': 'abc', 'id': 5, 'conclusion': 'failure'}
        self.db = {
            '': repo, '/topics': {'names': ['other']}, '/private-vulnerability-reporting': {'enabled': False},
            '/vulnerability-alerts': None, '/automated-security-fixes': {'enabled': False},
            '/rulesets?per_page=100': [], '/branches/main': {'commit': {'sha': 'abc'}},
            '/actions/workflows/ci.yml/runs?branch=main&event=push&per_page=1': {'workflow_runs': [run]},
            '/actions/runs/5/jobs': {'jobs': [{'name': 'OneTool checks', 'conclusion': 'success'}]}}
        self.writes = []
        self.invoke()
        self.assertFalse(self.writes or (root / '.github/CODEOWNERS').exists())
        self.invoke('--apply')
        self.assertFalse(ci.exists())
        self.assertNotIn(b'![CI]', readme.read_bytes())
        ci.write_text('name: OneTool CI')
        self.assertEqual(len(self.writes), 5)
        self.assertEqual(release.read_text(), 'keep')
        self.assertIn('other', self.db['/topics']['names'])
        self.assertTrue(list(Path.home().rglob('before.json')))
        self.writes.clear()
        self.invoke('--apply')
        self.assertEqual(readme.read_bytes().count(b'![CI]'), 1)
        with self.assertRaises(SystemExit):
            self.invoke('--protect-main', '--apply')
        self.assertFalse(self.writes)
        run['conclusion'] = 'success'
        self.invoke('--protect-main', '--apply')
        self.assertEqual(self.writes, ['/rulesets'])


if __name__ == '__main__':
    unittest.main()
