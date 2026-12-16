"""GitHub-hosted acceptance for the pinned candidate or an explicit Windows main check."""
import argparse
import json
import os
import subprocess
import sys
from pathlib import Path

import native
import self_hosted as evidence


REVISION = 'db9d9668cb51dbcec8ee97fa6e8b4ffb416ddb1c'
RUNNERS = {
    'macos-intel': ('macOS', 'X64', 'linux/amd64'),
    'macos-arm64': ('macOS', 'ARM64', 'linux/arm64'),
    'windows-arm64': ('Windows', 'ARM64', 'linux/arm64'),
}


def prepare_engine(case):
    # Check the job-local endpoint *before* any image pulls. No remote service,
    # default platform override or proxy for the bind-mounted /input fixture.
    endpoint = evidence.check_engine()
    if case == 'windows-arm64':
        if endpoint not in ('npipe:////./pipe/docker_engine', 'npipe:////./pipe/dockerDesktopLinuxEngine'):
            raise ValueError('Windows requires a local Linux Docker pipe')
    elif endpoint != 'unix://' + str(Path.home() / '.colima/default/docker.sock'):
        raise ValueError('expected the job-local Colima socket')
    platform = RUNNERS[case][2]
    if native.run('docker', 'version', '--format', '{{.Server.Os}}/{{.Server.Arch}}') != platform:
        raise ValueError('wrong Docker OS or architecture')
    for image in native.pinned_images():
        native.run('docker', 'pull', image, timeout=900)


def collect(case, scope, *, windows_main=False):
    if scope != 'full' and not (scope == 'host' and case == 'windows-arm64'):
        raise ValueError('only Windows Arm has a separate host-only probe')
    if (os.getenv('RUNNER_ENVIRONMENT') != 'github-hosted' or
            (os.getenv('RUNNER_OS'), os.getenv('RUNNER_ARCH')) != RUNNERS[case][:2]):
        raise ValueError('unexpected runner environment')
    revision = REVISION
    if windows_main:
        if case != 'windows-arm64' or os.getenv('GITHUB_REF') != 'refs/heads/main':
            raise ValueError('installer verification requires Windows Arm on main')
        revision = os.environ.get('GITHUB_SHA', '')
    evidence.check_checkout(revision)
    evidence.check_host(native.detect_host(), case)
    if scope == 'full':
        prepare_engine(case)
    # Re-check after provisioning. The candidate runs its own unmodified driver.
    evidence.check_checkout(revision)
    return evidence.run_driver(case, revision, full=scope == 'full')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('case', choices=RUNNERS)
    parser.add_argument('scope', choices=('full', 'host'))
    parser.add_argument('--windows-main', action='store_true', help='test the dispatched installer revision')
    args = parser.parse_args()
    try:
        row = collect(args.case, args.scope, windows_main=args.windows_main)
        text = json.dumps(row, sort_keys=True)
        with (Path(os.environ['RUNNER_TEMP']) / 'native.json').open('x', encoding='utf-8') as file:
            print(text, file=file)
        print(text)
        print('native_exit=0')
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        print(f'{args.case} ({args.scope}): no accepted report: {error}', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
