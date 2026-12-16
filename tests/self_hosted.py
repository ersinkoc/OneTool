"""Run and validate one full native/v1 report on a dedicated acceptance runner."""
import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

import native


# This exact snapshot predates rust-toolchain.toml. Never fall back for other commits.
HISTORICAL = 'db9d9668cb51dbcec8ee97fa6e8b4ffb416ddb1c'
TARGETS = {
    'macos-intel': native.platform_row('Darwin', 'x86_64', 'x86_64-apple-darwin'),
    'macos-arm64': native.platform_row('Darwin', 'arm64', 'aarch64-apple-darwin'),
    'windows-arm64': native.platform_row('Windows', 'ARM64', 'x86_64-pc-windows-msvc'),
}


def unique_fields(pairs):
    fields = dict(pairs)
    if len(fields) != len(pairs):
        raise ValueError('duplicate report field')
    return fields


def reviewed_sha(revision, allowed):
    if not re.fullmatch('[0-9a-f]{40}', revision) or revision != allowed:
        raise ValueError('expected the reviewed full commit SHA')
    return revision


def rust_channel(revision):
    if revision == HISTORICAL:
        return '1.99.1'
    if not re.fullmatch('[0-9a-f]{40}', revision):
        raise ValueError('invalid candidate SHA')
    # Read the candidate commit, not the driver tree or an untracked local file.
    try:
        source = native.run('git', 'cat-file', 'blob', revision + ':rust-toolchain.toml')
    except subprocess.CalledProcessError:
        raise ValueError('missing committed rust-toolchain.toml') from None
    # Keep the Python 3.9 standard-library contract. Accept only the repository's
    # single-table format; fail closed on other TOML layouts or duplicate keys.
    lines = [line.partition('#')[0].strip() for line in source.splitlines()]
    lines = [line for line in lines if line]
    fields = {}
    if not lines or lines[0] != '[toolchain]':
        raise ValueError('expected [toolchain] in rust-toolchain.toml')
    for line in lines[1:]:
        key, _, value = line.partition('=')
        key, value = key.strip(), value.strip()
        if key in fields or key not in ('channel', 'profile', 'components'):
            raise ValueError('unexpected or duplicate toolchain setting')
        if key == 'components':
            if not re.fullmatch(r'\[ *"[a-z0-9_-]+"(?: *, *"[a-z0-9_-]+")* *\]', value):
                raise ValueError('invalid toolchain components')
        elif not re.fullmatch(r'"[a-z0-9.-]+"', value):
            raise ValueError('invalid toolchain setting')
        fields[key] = value
    channel = fields.get('channel', '').strip('"')
    if not re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+', channel):
        raise ValueError('expected exact Rust version in rust-toolchain.toml')
    return channel


def toolchain(case, revision):
    check_checkout(revision)
    return rust_channel(revision) + '-' + TARGETS[case]['target']


def check_host(row, case, revision):
    if case not in TARGETS or any(row.get(k) != v for k, v in TARGETS[case].items()):
        raise ValueError('host, binary or execution mode does not match the selected runner')
    if row.get('wsl') is not False or not re.fullmatch(
            'rustc ' + re.escape(rust_channel(revision)) + r' \([0-9a-f]+ [0-9]{4}-[0-9]{2}-[0-9]{2}\)',
            str(row.get('rust'))):
        raise ValueError('expected native host and pinned Rust toolchain')
    release = row.get('os_release')
    if not isinstance(release, str) or not re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+', release):
        raise ValueError('missing or invalid OS release')
    if case == 'windows-arm64' and (not release.startswith('10.0.') or int(release.split('.')[2]) < 22000):
        raise ValueError('expected Windows 11 on Arm')


def _validate_result(text, case, revision, *, full):
    if len(text) > 8192 or len(text.splitlines()) != 1:
        raise ValueError('expected one bounded JSON record')
    row = json.loads(text, object_pairs_hook=unique_fields)
    if not isinstance(row, dict) or not re.fullmatch('[0-9a-f]{40}', revision):
        raise ValueError('invalid report or expected revision')
    check_host(row, case, revision)
    expected = dict(TARGETS[case], fixture='native/v1', revision=revision,
                    build='passed', installer='passed', cli='passed',
                    scope='full' if full else 'host', docker='passed' if full else 'not_run')
    other = {'dirty', 'wsl', 'os_release', 'rust', 'sha256', 'tests'}
    if full:
        other.update(('engine', 'images'))
    if (row.keys() != expected.keys() | other or row['dirty'] is not False
            or any(row[key] != value for key, value in expected.items())):
        raise ValueError('expected clean results for the requested scope and commit')
    if not isinstance(row['sha256'], str) or not re.fullmatch('[0-9a-f]{64}', row['sha256']):
        raise ValueError('invalid binary digest')
    counts = {suite: len(names) for suite, names in native.CLI.items()}
    if full:
        counts['docker'] = len(native.DOCKER)
    if row['tests'] != counts or any(type(n) is not int for n in row['tests'].values()):
        raise ValueError('missing or inconsistent test counts')
    return row


def validate_host(text, case, revision):
    return _validate_result(text, case, revision, full=False)


def validate(text, case, revision):
    row = _validate_result(text, case, revision, full=True)
    platform = 'linux/amd64' if row['host_arch'] == 'x86_64' else 'linux/arm64'
    if (not isinstance(row['engine'], str)
            or not re.fullmatch(platform + r' [0-9]+\.[0-9]+\.[0-9]+[-+.a-zA-Z0-9]*', row['engine'])
            or row['images'] != dict.fromkeys(native.pinned_images(), platform)):
        raise ValueError('unexpected Docker engine or image pins/platforms')
    return row


def check_checkout(revision, *, command=None):
    command = command or native.run
    if (not re.fullmatch('[0-9a-f]{40}', revision) or command('git', 'rev-parse', 'HEAD') != revision
            or command('git', 'status', '--porcelain', '--untracked-files=all')):
        raise ValueError('expected clean checkout at the dispatched SHA')


def check_engine(*, command=None):
    command = command or native.run
    if os.getenv('DOCKER_HOST') or os.getenv('DOCKER_DEFAULT_PLATFORM'):
        raise ValueError('use a local Docker context without host or platform overrides')
    endpoint = command('docker', 'context', 'inspect', '--format', '{{.Endpoints.docker.Host}}')
    if not (endpoint.startswith('unix:///') or re.fullmatch(r'npipe:////[.]/pipe/[a-zA-Z0-9_-]+', endpoint)):
        raise ValueError('local Docker engine required')
    return endpoint


def collect(case, revision):
    check_checkout(revision)
    check_host(native.detect_host(), case, revision)
    check_engine()
    return run_driver(case, revision, full=True)


def failure_stage(output, revision, full):
    # The candidate prints a partial record even on failure. Never echo it or
    # treat it as acceptance evidence; only report a known phase in sequence.
    if len(output) > 8192 or len(output.splitlines()) != 1:
        return 'unknown'
    try:
        row = json.loads(output.decode('utf-8'), object_pairs_hook=unique_fields)
    except (ValueError, RecursionError):
        return 'unknown'
    if (not isinstance(row, dict) or row.get('fixture') != 'native/v1'
            or row.get('revision') != revision or row.get('scope') != ('full' if full else 'host')):
        return 'unknown'
    stages = ('build', 'installer', 'cli', 'docker')
    for index, stage in enumerate(stages):
        status = row.get(stage)
        if status == 'passed':
            continue
        if (stage != 'docker' or full) and (status == 'failed' or (stage == 'docker' and status == 'unavailable')):
            if not all(row.get(later) == 'not_run' for later in stages[index + 1:]):
                return 'unknown'
            if stage == 'cli':
                # The candidate records each suite only after checking all its results.
                counts = row.get('tests')
                if counts == {}:
                    return 'cli/doctor'
                if counts == {'doctor': len(native.CLI['doctor'])} and type(counts['doctor']) is int:
                    return 'cli/prepare'
                return 'unknown'
            return stage
        break
    return 'unknown'


def installer_stage(stream):
    # Only the final candidate-generated exception can refine the stage. Never
    # forward child text (including paths and Actions commands) to the log.
    limit = 4096
    size = stream.seek(0, os.SEEK_END)
    stream.seek(max(0, size - limit))
    lines = stream.read(limit).splitlines()
    if not lines:
        return 'installer'
    error = lines.pop()
    for shell in ('pwsh', 'powershell.exe'):
        if error == f'Acceptance failed: incomplete installer checks: {shell}'.encode():
            return f'installer/{shell}'
        # native.run(*args) passes a tuple. Python versions differ on whether
        # the command repr itself is quoted. Also accept the earlier list form.
        command = (f"'{shell}', '-NoProfile', '-NonInteractive', '-File', "
                   "'tests/install.ps1', '-Binary', ").encode()
        if not re.match(rb"Acceptance failed: Command '?[\[(]" + re.escape(command), error):
            continue
        stage = f'installer/{shell}'
        if b'timed out after' in error:
            return stage + '/timeout'
        # Only a single, exact phase from the failing fixture can label the
        # diagnostic. Older candidates have no marker. Never echo free text.
        prefix = b'ONETOOL_INSTALL_PHASE='
        markers = [line[len(prefix):] for line in lines if line.startswith(prefix)]
        if len(markers) == 1 and re.fullmatch(
                rb'setup|quick-start|preflight|install|reinstall|path-denied|checksum|cleanup|'
                rb'lock-(?:first|replace|changed|appeared|permanent|swap|displaced)|'
                rb'lock-changed-leftover-(?:stage|swap|image|other)|'
                rb'lock-changed-(?:launch|retry|swap|reader|accepted|output|user-path|process-path|'
                rb'destination|rejection|residue|enumeration|leftover|pending-timeout|unexpected-entry)|'
                rb'residue-control', markers[0]):
            stage += '/' + markers[0].decode('ascii')
        detail = re.sub(rb'\x1b\[[0-9;]*m', b'', b' '.join(lines))
        for pattern, reason in (
            (rb'PSSecurityException|running scripts is disabled', 'policy'),
            (rb'Could not start the verified x64 binary|Unexpected binary version', 'startup'),
            (rb'SHA-256 mismatch', 'checksum'),
            (rb'Get-FileHash|Import-Module', 'module'),
            (rb'Quick start|Incorrect PATH|Old copy wins|first and unique|Not discoverable', 'path'),
            (rb'used by another process|sharing violation', 'file-lock'),
            (rb'Access to the path|Access is denied', 'access'),
        ):
            if re.search(pattern, detail, re.I):
                if reason in ('access', 'file-lock'):
                    # Disambiguate fixture teardown from staging or replacement.
                    for token, operation in ((b'Remove-Item', 'cleanup'), (b'Copy-Item', 'copy'),
                                             (b'Set-Content', 'write'), (b'New-Item', 'create'),
                                             (b'CreateDirectory', 'mkdir'), (b'Get-Content', 'read'),
                                             (b'Replace', 'replace'), (b'Move', 'move'), (b'Delete', 'delete')):
                        if token in detail:
                            return f'{stage}/{reason}/{operation}'
                return f'{stage}/{reason}'
        return stage
    return 'installer'


def run_driver(case, revision, *, full, checkout_command=None):
    command = [sys.executable, '-B', 'tests/native.py']
    if not full:
        command.append('--host-only')
    # --expect deliberately excludes emulation. Windows Arm is checked above and in the report.
    if case != 'windows-arm64':
        command.extend(['--expect', TARGETS[case]['asset']])
    # On hosted Macs TMPDIR is visible read-only to the VM; keep the build outside it.
    with tempfile.TemporaryDirectory(dir=os.getenv('RUNNER_TEMP')) as output:
        # Never consume a shared runner's previous build. Keep raw child logs out of Actions.
        with tempfile.TemporaryFile(dir=output) as diagnostic:
            process = subprocess.run(command, env=dict(os.environ, CARGO_TARGET_DIR=output),
                                     stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                     stderr=diagnostic if case == 'windows-arm64' else subprocess.DEVNULL,
                                     timeout=3300)
            if process.returncode:
                stage = failure_stage(process.stdout, revision, full)
                if case == 'windows-arm64' and stage == 'installer':
                    stage = installer_stage(diagnostic)
                print(f'native/v1 failure stage: {stage}', file=sys.stderr)
                process.check_returncode()
        validator = validate if full else validate_host
        row = validator(process.stdout.decode('utf-8'), case, revision)
        binary = 'onetool.exe' if case == 'windows-arm64' else 'onetool'
        path = Path(output) / row['target'] / 'release' / binary
        if hashlib.sha256(path.read_bytes()).hexdigest() != row['sha256']:
            raise ValueError('binary hash does not match the acceptance report')
    check_checkout(revision, command=checkout_command)
    return row


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('case', choices=TARGETS)
    args = parser.parse_args()
    try:
        revision = reviewed_sha(os.environ.get('GITHUB_SHA', ''), os.getenv('ONETOOL_NATIVE_SHA'))
        os.environ['RUSTUP_TOOLCHAIN'] = toolchain(args.case, revision)
        row = collect(args.case, revision)
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        print(f'Full acceptance failed: {error}', file=sys.stderr)
        return 1
    print(json.dumps(row, sort_keys=True))
    return 0


if __name__ == '__main__':
    sys.exit(main())
