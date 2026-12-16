"""Offline contract tests for the platform evidence used by CI."""
import hashlib
import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path, PurePosixPath
from unittest.mock import patch

import hosted
import native
import self_hosted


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

    @patch.dict(os.environ, {'DOCKER_HOST': '', 'DOCKER_DEFAULT_PLATFORM': ''})
    @patch.object(native, 'detect_host')
    @patch.object(native, 'run')
    @patch.object(subprocess, 'run')
    def test_nonlocal_named_pipe_never_launches_driver(self, launch, run, host):
        rev = hosted.REVISION
        host.return_value = FullReportTests().report('windows-arm64')
        run.side_effect = [rev, '', 'npipe:////./pipe/../../remote']
        with self.assertRaisesRegex(ValueError, 'local Docker'):
            self_hosted.collect('windows-arm64', rev)
        launch.assert_not_called()

    def test_container_architecture_is_independent(self):
        with patch.object(native, 'run', side_effect=['linux/amd64', 'linux/arm64']):
            with self.assertRaises(ValueError):
                native.inspect_images(['debian', 'rust'], 'x86_64')
        with patch.object(native, 'run', return_value='linux/arm64'):
            self.assertEqual(native.inspect_images(['rust'], 'aarch64'), {'rust': 'linux/arm64'})


class FullReportTests(unittest.TestCase):
    revision = hosted.REVISION

    def test_candidate_pin_comes_from_the_requested_commit_not_the_report(self):
        sha = 'a' * 40
        case = 'windows-arm64'
        historical = self.report(case)
        current = dict(historical, revision=sha, rust='rustc 1.100.1 (abc1234 2026-12-01)')
        with patch.object(native, 'run', return_value='[toolchain]\nchannel = "1.100.1"') as git:
            self.assertEqual(self_hosted.validate(json.dumps(current), case, sha), current)
            git.assert_called_once_with('git', 'cat-file', 'blob', sha + ':rust-toolchain.toml')
            for row, expected in [(historical, sha), (current, self.revision),
                                  (dict(current, rust=historical['rust']), sha),
                                  (dict(historical, rust=current['rust']), self.revision)]:
                with self.subTest(row=row['revision'], expected=expected), self.assertRaises(ValueError):
                    self_hosted.validate(json.dumps(row), case, expected)
            host = dict(current, scope='host', docker='not_run', tests={'doctor': 1, 'prepare': 2})
            del host['images'], host['engine']
            self.assertEqual(self_hosted.validate_host(json.dumps(host), case, sha), host)
            with self.assertRaises(ValueError):
                self_hosted.validate(json.dumps(host), case, sha)
            with self.assertRaises(ValueError):
                self_hosted.validate_host(json.dumps(dict(host, rust=historical['rust'])), case, sha)

    def report(self, case='macos-intel'):
        system, machine, target, platform = {
            'macos-intel': ('Darwin', 'x86_64', 'x86_64-apple-darwin', 'linux/amd64'),
            'macos-arm64': ('Darwin', 'arm64', 'aarch64-apple-darwin', 'linux/arm64'),
            'windows-arm64': ('Windows', 'ARM64', 'x86_64-pc-windows-msvc', 'linux/arm64'),
        }[case]
        return dict(native.platform_row(system, machine, target), fixture='native/v1',
                    scope='full', dirty=False, wsl=False, revision=self.revision, sha256='b' * 64,
                    rust='rustc 1.99.1 (58cf8f9c3 2026-10-13)',
                    os_release='10.0.26300' if system == 'Windows' else '24.6.0',
                    build='passed', installer='passed', cli='passed', docker='passed',
                    tests={'doctor': 1, 'prepare': 2, 'docker': 3}, engine=platform + ' 29.10.1',
                    images=dict.fromkeys(native.pinned_images(), platform))

    def test_only_the_requested_full_row_counts(self):
        for case in ('macos-intel', 'macos-arm64', 'windows-arm64'):
            row = self.report(case)
            self.assertEqual(self_hosted.validate(json.dumps(row), case, self.revision), row)
            for key in row:
                with self.subTest(case=case, missing=key), self.assertRaises(ValueError):
                    self_hosted.validate(json.dumps({k: v for k, v in row.items() if k != key}),
                                         case, self.revision)
            other = 'macos-arm64' if case == 'macos-intel' else 'macos-intel'
            with self.assertRaises(ValueError):
                self_hosted.validate(json.dumps(row), other, self.revision)

    def test_invalid_framing_or_conflicting_values(self):
        text = json.dumps(self.report())
        for raw in ('', 'null', '[]', text[:-1], text + '\n' + text, 'log\n' + text,
                    '{"dirty":true,' + text[1:], text.replace('"doctor": 1', '"doctor": 0,"doctor": 1')):
            with self.assertRaises(ValueError):
                self_hosted.validate(raw, 'macos-intel', self.revision)

    def test_incomplete_or_stale_evidence(self):
        row = self.report()
        for field, value in [('revision', 'c' * 40), ('sha256', 'z' * 64), ('dirty', True),
                             ('dirty', 0), ('wsl', True), ('scope', 'host'), ('fixture', 'native/v2'),
                             ('rust', 'rustc 1.99.10'), ('docker', 'unavailable'), ('cli', 'not_run'),
                             ('installer', 'failed'), ('build', 'failed'), ('extra', 'untrusted'),
                             ('engine', 'linux/arm64 29.10.1'), ('images', {}),
                             ('images', dict.fromkeys(row['images'], 'linux/arm64')),
                             ('images', {'rust:latest': 'linux/amd64', 'debian:latest': 'linux/amd64'}),
                             ('tests', dict(row['tests'], doctor=True)), ('tests', dict(row['tests'], docker=2)),
                             ('tests', {'docker': 3, 'prepare': 2})]:
            with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                self_hosted.validate(json.dumps({**row, field: value}), 'macos-intel', self.revision)

    def test_windows_arm_needs_windows_11_x64_emulation_and_arm_engine(self):
        for change in (dict(host_arch='x86_64', execution='native'), dict(binary_arch='aarch64'),
                       dict(os_release='10.0.19045'), dict(execution='native'),
                       dict(engine='linux/amd64 29.10.1'), dict(target='aarch64-pc-windows-msvc')):
            with self.subTest(change=change), self.assertRaises(ValueError):
                self_hosted.validate(json.dumps({**self.report('windows-arm64'), **change}),
                                     'windows-arm64', self.revision)


    def test_windows_host_observation_cannot_prove_docker(self):
        full = self.report('windows-arm64')
        host = dict(full, scope='host', docker='not_run', tests={'doctor': 1, 'prepare': 2})
        del host['images'], host['engine']
        with self.assertRaises(ValueError):
            self_hosted.validate(json.dumps(host), 'windows-arm64', self.revision)
        self.assertEqual(self_hosted.validate_host(json.dumps(host), 'windows-arm64', self.revision), host)
        for change in (full, dict(docker='passed'), dict(tests={'doctor': 1}),
                       dict(host_arch='x86_64'), dict(execution='native'), dict(dirty=True),
                       dict(revision='c' * 40), dict(images={}), dict(cli='failed')):
            with self.subTest(change=change), self.assertRaises(ValueError):
                self_hosted.validate_host(json.dumps(dict(host, **change)), 'windows-arm64', self.revision)

    def test_refuse_dirty_or_wrong_revision_before_build(self):
        for responses in (['c' * 40], [self.revision, ' M tests/native.py']):
            with patch.object(native, 'run', side_effect=responses), self.assertRaises(ValueError):
                self_hosted.collect('macos-intel', self.revision)

    @patch.dict(os.environ, {'DOCKER_HOST': '', 'DOCKER_DEFAULT_PLATFORM': ''})
    @patch.object(native, 'detect_host')
    @patch.object(native, 'run')
    @patch.object(subprocess, 'run')
    def test_wrong_host_or_remote_engine_never_launches_driver(self, launch, run, host):
        run.side_effect = [self.revision, '']
        host.return_value = self.report('macos-arm64')
        with self.assertRaisesRegex(ValueError, 'selected runner'):
            self_hosted.collect('windows-arm64', self.revision)
        run.side_effect = [self.revision, '', 'tcp://example.invalid:2376']
        with self.assertRaisesRegex(ValueError, 'local Docker'):
            self_hosted.collect('macos-arm64', self.revision)
        launch.assert_not_called()

    @patch.dict(os.environ, {'DOCKER_HOST': '', 'DOCKER_DEFAULT_PLATFORM': ''})
    @patch.object(native, 'detect_host')
    @patch.object(native, 'run')
    @patch.object(subprocess, 'run')
    def test_driver_exit_hash_and_final_checkout_are_required(self, launch, run, host):
        def produce(command, *, env, **kwargs):
            self.assertNotIn('--host-only', command)
            if case == 'windows-arm64':
                self.assertNotIn('--expect', command)
            else:
                self.assertEqual(command[-2:], ['--expect', row['asset']])
            binary = Path(env['CARGO_TARGET_DIR']) / row['target'] / 'release'
            binary.mkdir(parents=True)
            name = 'onetool.exe' if case == 'windows-arm64' else 'onetool'
            (binary / name).write_bytes(b'local build')
            return subprocess.CompletedProcess(command, code, stdout=json.dumps(row).encode())

        launch.side_effect = produce
        for case in ('macos-intel', 'macos-arm64', 'windows-arm64'):
            row = self.report(case)
            row['sha256'] = hashlib.sha256(b'local build').hexdigest()
            host.return_value = row
            start = [self.revision, '', 'unix:///var/run/docker.sock']
            run.side_effect = start + [self.revision, '']
            code = 0
            self.assertEqual(self_hosted.collect(case, self.revision), row)
            run.side_effect = start + [self.revision, '?? changed']
            with self.assertRaisesRegex(ValueError, 'clean checkout'):
                self_hosted.collect(case, self.revision)
            run.side_effect = start
            code = 1
            with self.assertRaises(subprocess.CalledProcessError):
                self_hosted.collect(case, self.revision)
            run.side_effect = start
            code = 0
            row['sha256'] = 'f' * 64
            with self.assertRaisesRegex(ValueError, 'binary hash'):
                self_hosted.collect(case, self.revision)


class IntelToolsTests(unittest.TestCase):
    def test_bad_last_digest_prevents_all_extraction(self):
        import intel_tools
        good = hashlib.sha256(b'verified').hexdigest()
        pins = {name: (name, good) for name in intel_tools.PACKAGES}

        def download(name, path):
            path.write_bytes(b'changed' if name == 'qemu' else b'verified')

        with tempfile.TemporaryDirectory() as root, patch.object(intel_tools, 'PACKAGES', pins), \
                patch.object(intel_tools, 'download', download), patch('tarfile.open') as extract:
            with self.assertRaisesRegex(ValueError, 'qemu SHA-256 mismatch'):
                intel_tools.stage(Path(root))
            extract.assert_not_called()
            self.assertEqual(list(Path(root).iterdir()), [])

    def test_verified_archives_stage_intel_tools_only(self):
        import intel_tools
        import tarfile

        def archive(*names):
            data = io.BytesIO()
            with tarfile.open(fileobj=data, mode='w:gz') as package:
                for name in names:
                    entry = tarfile.TarInfo(name)
                    entry.size = len(header)
                    package.addfile(entry, io.BytesIO(header))
            return data.getvalue()

        header = bytes.fromhex('cffaedfe07000001')
        payloads = dict(colima=header, docker=archive('docker/docker'), lima=archive('./bin/limactl'),
                        qemu=archive('bin/qemu-system-x86_64', 'bin/qemu-img'))
        for binary in (header, bytes.fromhex('cffaedfe0c000001')):
            payloads['colima'] = binary
            pins = {k: (k, hashlib.sha256(v).hexdigest()) for k, v in payloads.items()}
            with tempfile.TemporaryDirectory() as root, patch.object(intel_tools, 'PACKAGES', pins), \
                    patch.object(intel_tools, 'download', lambda key, path: path.write_bytes(payloads[key])):
                if binary != header:
                    with self.assertRaisesRegex(ValueError, 'Intel macOS executable'):
                        intel_tools.stage(Path(root))
                else:
                    tools, lima, qemu = intel_tools.stage(Path(root))
                    for path in (tools/'docker', tools/'colima', lima/'limactl', qemu/'qemu-system-x86_64', qemu/'qemu-img'):
                        self.assertEqual(path.read_bytes(), header)

    def test_only_intel_hosted_runner_can_provision(self):
        import intel_tools
        with patch.object(intel_tools, 'download') as download, patch('platform.system', return_value='Darwin'):
            for mode, arch in [('self-hosted', 'X64'), ('github-hosted', 'ARM64')]:
                with patch.dict(os.environ, RUNNER_ENVIRONMENT=mode, RUNNER_ARCH=arch), \
                        self.assertRaisesRegex(ValueError, 'hosted Intel Mac'):
                    intel_tools.main()
            download.assert_not_called()


class HostedTests(unittest.TestCase):
    @patch.dict(os.environ, RUNNER_ENVIRONMENT='github-hosted', RUNNER_OS='Windows', RUNNER_ARCH='ARM64',
                DOCKER_HOST='', DOCKER_DEFAULT_PLATFORM='', RUSTC='private/rustc.exe')
    @patch.object(sys, 'argv', ['hosted.py', 'windows-arm64', 'full'])
    @patch('platform.system', return_value='Windows')
    @patch('platform.version', return_value='10.0.26200')
    @patch.object(sys, 'getwindowsversion', create=True)
    @patch.object(self_hosted, 'run_driver')
    def test_windows_prerequisite_failure_is_specific_and_private(self, driver, version, _os, _system):
        version.return_value.build = 26200
        rust = 'rustc 1.99.1 (58cf8f9c3 2026-10-13)\nhost: x86_64-pc-windows-msvc'
        replies = [hosted.REVISION, '', 'Arm64', rust, 'npipe:////./pipe/docker_engine', 'linux/arm64', '', '']
        pulls = ['docker/pull/' + pin.split('@')[0] for pin in native.pinned_images()]
        steps = ['git/revision', 'git/status', 'pwsh/architecture', 'rustc/version',
                 'docker/context', 'docker/version', *pulls]
        private = 'private/path\n::error::private'
        failures = [(i, FileNotFoundError(private), step + '/not-found') for i, step in enumerate(steps)]
        failures.extend([
            (4, PermissionError(private), 'docker/context/access-denied'),
            (4, 'ssh://private', 'docker/context/rejected'),
            (4, 'npipe:////./pipe/private', 'docker/context/rejected'),
            (5, 'linux/amd64', 'docker/version/wrong-platform'),
            (5, subprocess.TimeoutExpired(private, 60), 'docker/version/timeout'),
            (6, subprocess.CalledProcessError(1, private, stderr=private), pulls[0] + '/nonzero'),
        ])
        for index, failure, label in failures:
            with self.subTest(label=label), tempfile.TemporaryDirectory() as output, \
                    patch.dict(os.environ, RUNNER_TEMP=output), \
                    patch('sys.stderr', new_callable=io.StringIO) as log, \
                    patch('sys.stdout', new_callable=io.StringIO) as out:
                responses = [subprocess.CompletedProcess([], 0, stdout=s.encode()) for s in replies[:index]]
                responses.append(subprocess.CompletedProcess([], 0, stdout=failure.encode())
                                 if isinstance(failure, str) else failure)
                with patch.object(subprocess, 'run', side_effect=responses) as launch:
                    self.assertEqual(hosted.main(), 1)
                self.assertEqual(log.getvalue(), f'windows-arm64 (full): no accepted report: {label}\n')
                self.assertEqual(out.getvalue(), '')
                self.assertEqual(list(Path(output).iterdir()), [])
                self.assertEqual(launch.call_count, index + 1)
                self.assertEqual(launch.call_args.kwargs['stderr'], subprocess.DEVNULL)
                driver.assert_not_called()

    @patch.dict(os.environ, RUNNER_ENVIRONMENT='github-hosted', RUNNER_OS='Windows', RUNNER_ARCH='ARM64',
                DOCKER_HOST='', DOCKER_DEFAULT_PLATFORM='')
    @patch.object(sys, 'argv', ['hosted.py', 'windows-arm64', 'full'])
    @patch.object(native, 'detect_host')
    @patch.object(native, 'run')
    @patch.object(self_hosted, 'run_driver')
    def test_windows_missing_files_are_not_mislabeled_as_missing_commands(self, driver, run, host):
        host.return_value = FullReportTests().report('windows-arm64')
        checkout = [hosted.REVISION, '']
        ready = checkout + ['npipe:////./pipe/dockerDesktopLinuxEngine', 'linux/arm64', '', ''] + checkout
        with tempfile.TemporaryDirectory() as output, patch.dict(os.environ, RUNNER_TEMP=output):
            for label in ('docker/image-pins/unavailable', 'driver/io-error', 'report/io-error'):
                run.side_effect = ready
                driver.side_effect = FileNotFoundError('private') if label.startswith('driver/') else None
                driver.return_value = host.return_value
                with self.subTest(label=label), patch('sys.stderr', new_callable=io.StringIO) as log, \
                        patch('sys.stdout', new_callable=io.StringIO) as out, \
                        patch.object(native, 'pinned_images', return_value=native.pinned_images(),
                                     side_effect=FileNotFoundError('private') if label.startswith('docker/') else None), \
                        patch.object(Path, 'open', side_effect=FileNotFoundError('private')):
                    self.assertEqual(hosted.main(), 1)
                    self.assertEqual(log.getvalue(), f'windows-arm64 (full): no accepted report: {label}\n')
                    self.assertEqual(out.getvalue(), '')
                    self.assertEqual(list(Path(output).iterdir()), [])

    @patch.dict(os.environ, RUNNER_ENVIRONMENT='github-hosted', RUNNER_OS='Windows', RUNNER_ARCH='ARM64',
                DOCKER_HOST='', DOCKER_DEFAULT_PLATFORM='')
    @patch.object(sys, 'argv', ['hosted.py', 'windows-arm64', 'full'])
    @patch.object(native, 'detect_host')
    @patch.object(native, 'run')
    def test_final_git_failure_blocks_an_otherwise_valid_windows_report(self, run, host):
        row = dict(FullReportTests().report('windows-arm64'), revision=hosted.REVISION,
                   sha256=hashlib.sha256(b'local build').hexdigest())
        host.return_value = row
        checkout = [hosted.REVISION, '']
        ready = checkout + ['npipe:////./pipe/docker_engine', 'linux/arm64', '', ''] + checkout

        def candidate(command, *, env, **kwargs):
            binary = Path(env['CARGO_TARGET_DIR']) / row['target'] / 'release' / 'onetool.exe'
            binary.parent.mkdir(parents=True)
            binary.write_bytes(b'local build')
            return subprocess.CompletedProcess(command, 0, stdout=json.dumps(row).encode())

        for status in ('', FileNotFoundError('private')):
            with self.subTest(clean=status == ''), tempfile.TemporaryDirectory() as output, \
                    patch.dict(os.environ, RUNNER_TEMP=output), patch.object(subprocess, 'run', side_effect=candidate), \
                    patch('sys.stderr', new_callable=io.StringIO) as log, patch('sys.stdout', new_callable=io.StringIO) as out:
                run.side_effect = ready + [hosted.REVISION, status]
                result = hosted.main()
                report = Path(output) / 'native.json'
                if status == '':
                    self.assertEqual(result, 0)
                    self.assertEqual(log.getvalue(), '')
                    text = report.read_text(encoding='utf-8')
                    self.assertEqual(json.loads(text), row)
                    self.assertEqual(out.getvalue(), text + 'native_exit=0\n')
                else:
                    self.assertEqual(result, 1)
                    self.assertEqual(log.getvalue(), 'windows-arm64 (full): no accepted report: git/status/not-found\n')
                    self.assertEqual(out.getvalue(), '')
                    self.assertFalse(report.exists())

    @patch.object(subprocess, 'run')
    def test_failed_driver_reports_only_a_bounded_stage(self, launch):
        case = 'windows-arm64'
        row = dict(FullReportTests().report(case), revision=hosted.REVISION, scope='host',
                   installer='failed', cli='not_run', docker='not_run', tests={})
        del row['engine'], row['images']
        text = json.dumps(row).encode()
        for output, stage in [(text, 'installer'), (text.replace(b'failed', b'private'), 'unknown'),
                              (text + b'\n' + text, 'unknown'), (b'private', 'unknown'),
                              (text + b' ' * 8192, 'unknown')]:
            launch.return_value = subprocess.CompletedProcess(['native.py'], 1, stdout=output)
            with self.subTest(stage=stage), patch('sys.stderr', new_callable=io.StringIO) as log:
                with self.assertRaises(subprocess.CalledProcessError):
                    self_hosted.run_driver(case, hosted.REVISION, full=False)
                self.assertEqual(log.getvalue(), f'native/v1 failure stage: {stage}\n')

    def test_windows_failure_identifies_cli_suite_without_exposing_logs(self):
        row = dict(FullReportTests().report('windows-arm64'), revision=hosted.REVISION,
                   scope='host', docker='not_run', cli='failed')
        del row['engine'], row['images']
        for counts, expected in [({}, 'cli/doctor'), ({'doctor': 1}, 'cli/prepare'),
                                 ({'doctor': True}, 'unknown'), ({'prepare': 2}, 'unknown')]:
            record = json.dumps(dict(row, tests=counts)).encode()
            self.assertEqual(self_hosted.failure_stage(record, hosted.REVISION, False), expected)

    def test_installer_reports_candidate_tuple_and_fixed_reason_only(self):
        # native.run(*args) passes a tuple to subprocess.run, including a Path.
        for shell in ('pwsh', 'powershell.exe'):
            args = (shell, '-NoProfile', '-NonInteractive', '-File', 'tests/install.ps1',
                    '-Binary', Path('private path/onetool-windows-x86_64.exe'))
            error = subprocess.CalledProcessError(1, args)
            for detail, suffix in [(b'PSSecurityException', '/policy'),
                                   (b'Could not start the verified x64 binary', '/startup'),
                                   (b'SHA-256 mismatch', '/checksum'),
                                   (b'132 | Remove-Item -LiteralPath $root\nAccess to the path private is denied',
                                    '/access/cleanup'),
                                   (b'Exception calling "Replace" with "3" argument(s): Access is denied',
                                    '/access/replace'),
                                   (b'Access to the path ::error::private is denied', '/access'),
                                   (b'::error::private', '')]:
                with self.subTest(shell=shell, detail=detail):
                    stream = io.BytesIO(detail + f'\r\nAcceptance failed: {error}\r\n'.encode())
                    self.assertEqual(self_hosted.installer_stage(stream), f'installer/{shell}{suffix}')

    def test_windows_lock_diagnostics_distinguish_installer_and_fixture(self):
        for shell in ('pwsh', 'powershell.exe'):
            args = (shell, '-NoProfile', '-NonInteractive', '-File', 'tests/install.ps1',
                    '-Binary', Path('private path/onetool-windows-x86_64.exe'))
            end = f'Acceptance failed: {subprocess.CalledProcessError(1, args)}\r\n'.encode()
            for phase in ('quick-start', 'reinstall', 'lock-changed', 'lock-permanent', 'cleanup'):
                with self.subTest(phase=phase, shell=shell):
                    log = (f'ONETOOL_INSTALL_PHASE={phase}\r\n'
                           'private file used by another process\r\n').encode()
                    self.assertEqual(self_hosted.installer_stage(io.BytesIO(log + end)),
                                     f'installer/{shell}/{phase}/file-lock')
            for bad in (b'ONETOOL_INSTALL_PHASE=lock-changed::private',
                        b'ONETOOL_INSTALL_PHASE=not-a-case',
                        b'ONETOOL_INSTALL_PHASE=quick-start\nONETOOL_INSTALL_PHASE=lock-first'):
                log = bad + b'\nsharing violation\n' + end
                self.assertEqual(self_hosted.installer_stage(io.BytesIO(log)), f'installer/{shell}/file-lock')

    def test_changed_lock_reports_only_known_assertions(self):
        for shell in ('pwsh', 'powershell.exe'):
            args = (shell, '-NoProfile', '-NonInteractive', '-File', 'tests/install.ps1',
                    '-Binary', Path('private path/onetool-windows-x86_64.exe'))
            end = f'Acceptance failed: {subprocess.CalledProcessError(1, args)}\r\n'.encode()
            for reason in ('launch', 'retry', 'swap', 'reader', 'accepted', 'output', 'user-path',
                           'process-path', 'destination', 'rejection', 'residue', 'enumeration',
                           'leftover', 'pending-timeout', 'unexpected-entry'):
                marker = f'ONETOOL_INSTALL_PHASE=lock-changed-{reason}\r\n'.encode()
                with self.subTest(reason=reason, shell=shell):
                    stream = io.BytesIO(marker + b'private detail\r\n' + end)
                    self.assertEqual(self_hosted.installer_stage(stream),
                                     f'installer/{shell}/lock-changed-{reason}')
            control = io.BytesIO(b'ONETOOL_INSTALL_PHASE=residue-control\r\n' + end)
            self.assertEqual(self_hosted.installer_stage(control), f'installer/{shell}/residue-control')
            for invalid in (b'lock-changed-unknown', b'lock-changed-residue::private',
                            b'lock-changed-reader\r\nONETOOL_INSTALL_PHASE=lock-changed-swap'):
                stream = io.BytesIO(b'ONETOOL_INSTALL_PHASE=' + invalid + b'\r\n' + end)
                self.assertEqual(self_hosted.installer_stage(stream), f'installer/{shell}')

    def test_readable_residue_reports_only_fixed_origin_labels(self):
        for shell in ('pwsh', 'powershell.exe'):
            args = (shell, '-NoProfile', '-NonInteractive', '-File', 'tests/install.ps1',
                    '-Binary', Path('private path/onetool-windows-x86_64.exe'))
            end = f'Acceptance failed: {subprocess.CalledProcessError(1, args)}\r\n'.encode()
            for origin in ('stage', 'swap', 'image', 'other'):
                phase = f'lock-changed-leftover-{origin}'
                marker = f'ONETOOL_INSTALL_PHASE={phase}\r\n'.encode()
                stream = io.BytesIO(marker + b'private path ::error::private\r\n' + end)
                self.assertEqual(self_hosted.installer_stage(stream), f'installer/{shell}/{phase}')
                for invalid in (marker + marker, marker.rstrip() + b'-private\r\n'):
                    self.assertEqual(self_hosted.installer_stage(io.BytesIO(invalid + end)),
                                     f'installer/{shell}')

    def test_windows_installer_diagnostic_does_not_publish_partial_evidence(self):
        row = dict(FullReportTests().report('windows-arm64'), revision=hosted.REVISION,
                   scope='host', installer='failed', cli='not_run', docker='not_run', tests={})
        del row['engine'], row['images']

        def fail(command, **kwargs):
            stream = kwargs['stderr']
            if hasattr(stream, 'write'):
                stream.write(b'private' * 2000 + b'\n' + message)
            return subprocess.CompletedProcess(command, 1, stdout=json.dumps(row).encode())

        with tempfile.TemporaryDirectory() as output, patch.dict(os.environ, RUNNER_TEMP=output), \
                patch.object(hosted.evidence, 'check_checkout'), patch.object(hosted.evidence, 'check_host'), \
                patch.object(native, 'detect_host'), patch.object(subprocess, 'run', side_effect=fail), \
                patch.dict(os.environ, RUNNER_ENVIRONMENT='github-hosted', RUNNER_OS='Windows', RUNNER_ARCH='ARM64'), \
                patch.object(sys, 'argv', ['hosted.py', 'windows-arm64', 'host']):
            for message, stage in [
                (b"Acceptance failed: Command '['powershell.exe', '-NoProfile', '-NonInteractive', '-File', "
                 b"'tests/install.ps1', '-Binary', 'private']' returned non-zero exit status 1.\r\n", 'installer/powershell.exe'),
                (b'ONETOOL_INSTALL_PHASE=lock-swap\nprivate sharing violation\n'
                 b"Acceptance failed: Command '('pwsh', '-NoProfile', '-NonInteractive', '-File', "
                 b"'tests/install.ps1', '-Binary', 'private')' returned non-zero exit status 1.\r\n",
                 'installer/pwsh/lock-swap/file-lock'),
                (b'ONETOOL_INSTALL_PHASE=lock-changed-leftover-image\n::error::private\n'
                 b"Acceptance failed: Command '('pwsh', '-NoProfile', '-NonInteractive', '-File', "
                 b"'tests/install.ps1', '-Binary', 'private')' returned non-zero exit status 1.\r\n",
                 'installer/pwsh/lock-changed-leftover-image'),
                (b'Acceptance failed: incomplete installer checks: pwsh\n', 'installer/pwsh'),
                (b'Acceptance failed: incomplete installer checks: pwsh::private', 'installer'),
                (b'::error::private', 'installer'),
            ]:
                with patch('sys.stderr', new_callable=io.StringIO) as log, patch('sys.stdout', new_callable=io.StringIO) as out:
                    self.assertEqual(hosted.main(), 1)
                    self.assertIn(f'native/v1 failure stage: {stage}\n', log.getvalue())
                    self.assertNotIn('private', log.getvalue())
                    self.assertEqual(out.getvalue(), '')
                    self.assertEqual(list(Path(output).iterdir()), [])

    def test_local_invocation_cannot_write_hosted_evidence(self):
        with tempfile.TemporaryDirectory() as output:
            process = subprocess.run(
                [sys.executable, '-B', str(Path(__file__).with_name('hosted.py')), 'windows-arm64', 'host'],
                env=dict(os.environ, RUNNER_ENVIRONMENT='self-hosted', RUNNER_TEMP=output),
                capture_output=True, timeout=15)
            self.assertEqual(process.returncode, 1)
            self.assertIn(b'unexpected runner environment', process.stderr)
            self.assertEqual(process.stdout, b'')
            self.assertFalse((Path(output) / 'native.json').exists())

    @patch.dict(os.environ, RUNNER_ENVIRONMENT='github-hosted', RUNNER_OS='Windows', RUNNER_ARCH='ARM64')
    @patch.object(native, 'detect_host')
    @patch.object(native, 'run')
    @patch.object(self_hosted, 'run_driver')
    def test_candidate_not_dispatch_and_no_full_downgrade(self, driver, run, host):
        candidate = 'db9d9668cb51dbcec8ee97fa6e8b4ffb416ddb1c'
        host.return_value = FullReportTests().report('windows-arm64')
        run.side_effect = ['b' * 40]
        with self.assertRaisesRegex(ValueError, 'clean checkout'):
            hosted.collect('windows-arm64', 'host')
        with patch.object(hosted, 'prepare_engine', side_effect=FileNotFoundError('docker')):
            run.side_effect = [candidate, '']
            with self.assertRaises(FileNotFoundError):
                hosted.collect('windows-arm64', 'full')
            driver.assert_not_called()
            run.side_effect = [candidate, '', candidate, '']
            hosted.collect('windows-arm64', 'host')
            driver.assert_called_once_with('windows-arm64', candidate, full=False,
                                           checkout_command=hosted.windows_command)

    @patch.dict(os.environ, RUNNER_ENVIRONMENT='github-hosted', RUNNER_OS='Windows', RUNNER_ARCH='ARM64',
                GITHUB_REF='refs/heads/main', GITHUB_SHA='a' * 40, ONETOOL_NATIVE_CANDIDATE_SHA='a' * 40)
    def test_windows_main_probe_is_bound_to_dispatch_not_historical_candidate(self):
        pin = '[toolchain]\nchannel = "1.100.1"'
        row = dict(FullReportTests().report('windows-arm64'), rust='rustc 1.100.1 (abc1234 2026-12-01)')
        with patch.object(native, 'detect_host', return_value=row), \
                patch.object(native, 'run') as run, patch.object(self_hosted, 'run_driver') as driver:
            run.side_effect = [hosted.REVISION]
            with self.assertRaisesRegex(ValueError, 'clean checkout'):
                hosted.collect('windows-arm64', 'host', windows_main=True)
            driver.assert_not_called()
            run.side_effect = ['a' * 40, '', pin, 'a' * 40, '']
            hosted.collect('windows-arm64', 'host', windows_main=True)
            driver.assert_called_once_with('windows-arm64', 'a' * 40, full=False,
                                           checkout_command=hosted.windows_command)
            driver.reset_mock()
            with patch.dict(os.environ, GITHUB_REF='refs/heads/other'), self.assertRaises(ValueError):
                hosted.collect('windows-arm64', 'host', windows_main=True)
            with patch.dict(os.environ, GITHUB_SHA=''), self.assertRaises(ValueError):
                hosted.collect('windows-arm64', 'host', windows_main=True)
            with patch.object(hosted, 'prepare_engine', side_effect=FileNotFoundError('docker')):
                run.side_effect = ['a' * 40, '', pin]
                with self.assertRaises(FileNotFoundError):
                    hosted.collect('windows-arm64', 'full', windows_main=True)
            driver.assert_not_called()

    @patch.dict(os.environ, RUNNER_ENVIRONMENT='github-hosted', RUNNER_OS='Windows', RUNNER_ARCH='ARM64',
                GITHUB_REF='refs/heads/main', GITHUB_SHA='d' * 40, ONETOOL_NATIVE_CANDIDATE_SHA='a' * 40,
                WINDOWS_MAIN='false', CANDIDATE_SHA='a' * 40)
    def test_candidate_workflow_resolves_before_checkout_and_pins_x64_rust(self):
        sha = 'a' * 40
        argv = ['hosted.py', 'windows-arm64', 'host']
        with patch.object(sys, 'argv', argv + ['--print-revision']), patch.object(native, 'run') as git, \
                patch('sys.stdout', new_callable=io.StringIO) as out:
            self.assertEqual(hosted.main(), 0)
            self.assertEqual(out.getvalue(), sha + '\n')
            git.assert_not_called()
        with patch.object(sys, 'argv', argv + ['--print-toolchain']), \
                patch.object(native, 'run', side_effect=[sha, '', '[toolchain]\nchannel = "1.100.1"']), \
                patch('sys.stdout', new_callable=io.StringIO) as out:
            self.assertEqual(hosted.main(), 0)
            self.assertEqual(out.getvalue(), '1.100.1-x86_64-pc-windows-msvc\n')
        for responses in (['d' * 40], [sha, ' M rust-toolchain.toml']):
            with patch.object(native, 'run', side_effect=responses), self.assertRaisesRegex(ValueError, 'clean'):
                self_hosted.toolchain('windows-arm64', sha)
        with patch.object(native, 'run') as git:
            for requested in ('main', 'a' * 7, 'b' * 40, sha + '\n'):
                with self.assertRaises(ValueError):
                    hosted.collect('windows-arm64', 'host', candidate_sha=requested)
            with self.assertRaises(ValueError):
                hosted.collect('windows-arm64', 'host', windows_main=True, candidate_sha=sha)
            with patch.dict(os.environ, ONETOOL_NATIVE_CANDIDATE_SHA=''), self.assertRaises(ValueError):
                hosted.collect('windows-arm64', 'host', candidate_sha=sha)
            git.assert_not_called()

    def test_only_historical_commit_can_omit_exact_channel(self):
        for text in ('', '[other]\nchannel = "1.100.1"', '[toolchain]\nchannel = "stable"',
                     '[toolchain]\nchannel = "1.100"', '[toolchain]\nchannel = "1.100.1"\nchannel = "1.99.1"'):
            with self.subTest(text=text), patch.object(native, 'run', return_value=text), self.assertRaises(ValueError):
                self_hosted.rust_channel('a' * 40)
        with patch.object(native, 'run', side_effect=subprocess.CalledProcessError(1, 'git')) as git:
            self.assertEqual(self_hosted.rust_channel(hosted.REVISION), '1.99.1')
            git.assert_not_called()
            with self.assertRaisesRegex(ValueError, 'missing committed'):
                self_hosted.rust_channel('a' * 40)

    @patch.dict(os.environ, GITHUB_SHA='a' * 40, ONETOOL_NATIVE_SHA='a' * 40)
    @patch.object(sys, 'argv', ['self_hosted.py', 'macos-arm64'])
    def test_self_hosted_dispatch_and_toolchain_must_match_review(self):
        sha = 'a' * 40
        with patch.object(self_hosted, 'collect', return_value={}) as collect, patch.object(native, 'run') as git, \
                patch('sys.stdout', new_callable=io.StringIO), patch('sys.stderr', new_callable=io.StringIO):
            with patch.dict(os.environ, ONETOOL_NATIVE_SHA='b' * 40):
                self.assertEqual(self_hosted.main(), 1)
            git.assert_not_called()
            collect.assert_not_called()
            git.side_effect = [sha, '', '[toolchain]\nchannel = "1.100.1"']
            self.assertEqual(self_hosted.main(), 0)
            collect.assert_called_once_with('macos-arm64', sha)
            self.assertEqual(os.environ['RUSTUP_TOOLCHAIN'], '1.100.1-aarch64-apple-darwin')

    @patch.dict(os.environ, RUNNER_ENVIRONMENT='github-hosted', RUNNER_OS='macOS', RUNNER_ARCH='X64',
                GITHUB_REF='refs/heads/main', ONETOOL_NATIVE_CANDIDATE_SHA='a' * 40)
    def test_wrong_candidate_compiler_stops_before_provisioning(self):
        sha = 'a' * 40
        row = FullReportTests().report('macos-intel')
        with patch.object(native, 'detect_host', return_value=row), patch.object(hosted, 'prepare_engine') as setup, \
                patch.object(native, 'run') as git, patch.object(self_hosted, 'run_driver') as driver:
            pin = '[toolchain]\nchannel = "1.100.1"'
            git.side_effect = [sha, '', pin]
            with self.assertRaisesRegex(ValueError, 'pinned Rust'):
                hosted.collect('macos-intel', 'full', candidate_sha=sha)
            setup.assert_not_called()
            driver.assert_not_called()
            row['rust'] = 'rustc 1.100.1 (abc1234 2026-12-01)'
            git.side_effect = [sha, '', pin, sha, '']
            hosted.collect('macos-intel', 'full', candidate_sha=sha)
            driver.assert_called_once_with('macos-intel', sha, full=True, checkout_command=native.run)

    @patch.dict(os.environ, RUNNER_ENVIRONMENT='github-hosted', RUNNER_OS='macOS', RUNNER_ARCH='ARM64')
    @patch.object(native, 'run')
    def test_reject_wrong_runner_or_scope_before_checkout(self, run):
        for case, scope in [('windows-arm64', 'full'), ('macos-intel', 'full'), ('macos-arm64', 'host')]:
            with self.assertRaises(ValueError):
                hosted.collect(case, scope)
        with patch.dict(os.environ, RUNNER_ENVIRONMENT='self-hosted'), self.assertRaises(ValueError):
            hosted.collect('macos-arm64', 'full')
        run.assert_not_called()

    @patch.dict(os.environ, DOCKER_HOST='', DOCKER_DEFAULT_PLATFORM='')
    @patch.object(Path, 'home', return_value=PurePosixPath('/Users/runner'))
    @patch.object(native, 'run')
    def test_pull_only_candidate_pins_on_matching_local_engine(self, run, _home):
        mac = 'unix:///Users/runner/.colima/default/docker.sock'
        win = 'npipe:////./pipe/docker_engine'
        for case, socket, platform in [('macos-arm64', mac, 'linux/arm64'),
                                       ('macos-intel', mac, 'linux/amd64'),
                                       ('windows-arm64', win, 'linux/arm64')]:
            for outputs in ([socket, 'windows/amd64'], [mac if socket == win else win],
                            ['ssh://example.invalid'], ['unix:///unknown.sock']):
                run.side_effect = outputs
                with self.assertRaises(ValueError):
                    hosted.prepare_engine(case)
            run.reset_mock()
            run.side_effect = [socket, platform, '', '']
            hosted.prepare_engine(case)
            self.assertEqual([call.args for call in run.call_args_list[2:]],
                             [('docker', 'pull', pin) for pin in native.pinned_images()])


if __name__ == '__main__':
    unittest.main()
