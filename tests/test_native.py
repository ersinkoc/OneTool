"""Offline contract tests for the platform evidence used by CI."""
import unittest
from unittest.mock import patch

import native


class MatrixTests(unittest.TestCase):
    def test_release_targets(self):
        for system, arch, triple in [
            ('Linux', 'x86_64', 'x86_64-unknown-linux-gnu'),
            ('Linux', 'arm64', 'aarch64-unknown-linux-gnu'),
            ('Darwin', 'arm64', 'aarch64-apple-darwin'),
            ('Darwin', 'x86_64', 'x86_64-apple-darwin'),
            ('Windows', 'AMD64', 'x86_64-pc-windows-msvc'),
        ]:
            with self.subTest(triple=triple):
                row = native.platform_row(system, arch, triple)
                self.assertEqual(row['execution'], 'native')
                self.assertEqual(row['host_arch'], row['binary_arch'])

    def test_windows_arm_is_not_a_native_x64_pass(self):
        row = native.platform_row('Windows', 'ARM64', 'x86_64-pc-windows-msvc')
        self.assertEqual(row['execution'], 'x64-emulation')
        self.assertEqual(row['asset'], 'onetool-windows-x86_64.exe')
        self.assertNotEqual(row['host_arch'], row['binary_arch'])

    def test_no_cross_build_or_unknown_target_credit(self):
        for system, arch, triple in [
            ('Darwin', 'arm64', 'x86_64-apple-darwin'),
            ('Windows', 'ARM64', 'aarch64-pc-windows-msvc'),
            ('Linux', 'x86_64', 'x86_64-unknown-linux-musl'),
            ('Linux', 'i686', 'i686-unknown-linux-gnu'),
            ('Linux', 'x86_64', 'x86_64-apple-darwin'),
        ]:
            with self.subTest(triple=triple), self.assertRaises(ValueError):
                native.platform_row(system, arch, triple)

    def test_no_empty_ignored_or_partial_pass(self):
        passed = 'test first ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 8 filtered out; finished in 0.1s'
        self.assertEqual(native.check_results(passed, ['first']), 1)
        for log in ['', passed.splitlines()[0], passed.replace('1 passed', '0 passed'),
                    passed.replace('0 ignored', '1 ignored'), passed.replace('first', 'second'),
                    passed.split('8 filtered')[0], passed + '\n' + passed]:
            with self.assertRaises(ValueError):
                native.check_results(log, ['first'])

    def test_container_architecture_is_independent(self):
        with patch.object(native, 'run', side_effect=['linux/amd64', 'linux/arm64']):
            with self.assertRaises(ValueError):
                native.inspect_images(['debian', 'rust'], 'x86_64')
        with patch.object(native, 'run', return_value='linux/arm64'):
            self.assertEqual(native.inspect_images(['rust'], 'aarch64'), {'rust': 'linux/arm64'})


if __name__ == '__main__':
    unittest.main()
