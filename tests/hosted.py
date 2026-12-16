"""GitHub-hosted acceptance for a reviewed candidate, historical row or Windows main probe."""
import argparse
import json
import os
import subprocess
import sys
from pathlib import Path

import native
import self_hosted as evidence


REVISION = evidence.HISTORICAL
RUNNERS = {
    'macos-intel': ('macOS', 'X64', 'linux/amd64'),
    'macos-arm64': ('macOS', 'ARM64', 'linux/arm64'),
    'windows-arm64': ('Windows', 'ARM64', 'linux/arm64'),
}


class PrerequisiteError(ValueError):
    """Fixed diagnostic safe for the public job log."""


def windows_command(*args, timeout=60):
    # WinError 2 can omit the executable. Label the actual invocation, not a
    # separate PATH lookup or an exception that may contain private arguments.
    step = {
        ('git', 'rev-parse'): 'git/revision', ('git', 'status'): 'git/status',
        ('pwsh', '-NoProfile'): 'pwsh/architecture', ('rustc', '-vV'): 'rustc/version',
        ('docker', 'context'): 'docker/context', ('docker', 'version'): 'docker/version',
    }.get(args[:2], 'prerequisite')
    if args[:2] == ('docker', 'pull'):
        step = 'docker/pull/debian' if args[2].startswith('debian@') else 'docker/pull/rust'
    try:
        return native.run(*args, timeout=timeout, stderr=subprocess.DEVNULL)
    except FileNotFoundError:
        reason = 'not-found'
    except PermissionError:
        reason = 'access-denied'
    except subprocess.TimeoutExpired:
        reason = 'timeout'
    except subprocess.CalledProcessError:
        reason = 'nonzero'
    except OSError:
        reason = 'os-error'
    raise PrerequisiteError(f'{step}/{reason}')


def prepare_engine(case):
    # Check the job-local endpoint *before* any image pulls. No remote service,
    # default platform override or proxy for the bind-mounted /input fixture.
    windows = case == 'windows-arm64'
    command = windows_command if windows else native.run
    try:
        endpoint = evidence.check_engine(command=command)
    except PrerequisiteError:
        raise
    except ValueError:
        if not windows:
            raise
        raise PrerequisiteError('docker/context/rejected') from None
    if windows:
        if endpoint not in ('npipe:////./pipe/docker_engine', 'npipe:////./pipe/dockerDesktopLinuxEngine'):
            raise PrerequisiteError('docker/context/rejected')
    elif endpoint != 'unix://' + str(Path.home() / '.colima/default/docker.sock'):
        raise ValueError('expected the job-local Colima socket')
    platform = RUNNERS[case][2]
    if command('docker', 'version', '--format', '{{.Server.Os}}/{{.Server.Arch}}') != platform:
        raise ValueError('docker/version/wrong-platform' if windows else 'wrong Docker OS or architecture')
    try:
        images = native.pinned_images()
    except (OSError, ValueError):
        if not windows:
            raise
        raise PrerequisiteError('docker/image-pins/unavailable') from None
    for image in images:
        command('docker', 'pull', image, timeout=900)


def select_revision(case, scope, *, windows_main=False, candidate_sha=''):
    if scope != 'full' and not (scope == 'host' and case == 'windows-arm64'):
        raise ValueError('only Windows Arm has a separate host-only probe')
    if (os.getenv('RUNNER_ENVIRONMENT') != 'github-hosted' or
            (os.getenv('RUNNER_OS'), os.getenv('RUNNER_ARCH')) != RUNNERS[case][:2]):
        raise ValueError('unexpected runner environment')
    if candidate_sha:
        if windows_main or os.getenv('GITHUB_REF') != 'refs/heads/main':
            raise ValueError('candidate requires a separate main dispatch')
        return evidence.reviewed_sha(candidate_sha, os.getenv('ONETOOL_NATIVE_CANDIDATE_SHA'))
    if windows_main:
        if case != 'windows-arm64' or os.getenv('GITHUB_REF') != 'refs/heads/main':
            raise ValueError('installer verification requires Windows Arm on main')
        return evidence.reviewed_sha(os.environ.get('GITHUB_SHA', ''), os.getenv('ONETOOL_NATIVE_CANDIDATE_SHA'))
    return REVISION


def collect(case, scope, *, windows_main=False, candidate_sha=''):
    revision = select_revision(case, scope, windows_main=windows_main, candidate_sha=candidate_sha)
    command = windows_command if case == 'windows-arm64' else native.run
    evidence.check_checkout(revision, command=command)
    evidence.check_host(native.detect_host(command=command), case, revision)
    if scope == 'full':
        prepare_engine(case)
    # Re-check after provisioning. The candidate runs its own unmodified driver.
    evidence.check_checkout(revision, command=command)
    return evidence.run_driver(case, revision, full=scope == 'full', checkout_command=command)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('case', choices=RUNNERS)
    parser.add_argument('scope', choices=('full', 'host'))
    parser.add_argument('--windows-main', action='store_true', help='test the dispatched installer revision')
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--print-revision', action='store_true', help='resolve the reviewed checkout before fetching it')
    mode.add_argument('--print-toolchain', action='store_true', help='verify the checkout and print the Rust host pin')
    args = parser.parse_args()
    options = dict(windows_main=args.windows_main or os.getenv('WINDOWS_MAIN') == 'true',
                   candidate_sha=os.getenv('CANDIDATE_SHA', ''))
    stage = 'driver'
    try:
        if args.print_revision or args.print_toolchain:
            revision = select_revision(args.case, args.scope, **options)
            print(revision if args.print_revision else evidence.toolchain(args.case, revision))
            return 0
        row = collect(args.case, args.scope, **options)
        stage = 'report'
        text = json.dumps(row, sort_keys=True)
        if not os.getenv('RUNNER_TEMP'):
            raise PrerequisiteError('report/missing-runner-temp')
        with (Path(os.environ['RUNNER_TEMP']) / 'native.json').open('x', encoding='utf-8') as file:
            print(text, file=file)
        print(text)
        print('native_exit=0')
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        detail = error
        if args.case == 'windows-arm64':
            if isinstance(error, OSError):
                detail = f'{stage}/io-error'
            elif isinstance(error, subprocess.SubprocessError):
                detail = 'driver/timeout' if isinstance(error, subprocess.TimeoutExpired) else 'driver/failed'
        print(f'{args.case} ({args.scope}): no accepted report: {detail}', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
