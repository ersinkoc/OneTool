"""Run one native acceptance row from the repository root; stdout is one JSON record."""
import argparse
import hashlib
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


CLI = {
    'doctor': ['doctor_reports_all_checks_before_login_without_creating_an_account'],
    'prepare': ['reject_missing_lock_unusable_inputs_and_unsafe_destinations',
                'prepare_requires_reviewed_inputs_and_never_overwrites'],
}
DOCKER = ['shell::tests::docker_roundtrip', 'acceptance::coding_workflow',
          'acceptance::four_tools_share_sandbox_and_resume_once']


def run(*args, timeout=60, stderr=None):
    if args[0] in ('cargo', 'rustc'):
        args = (os.environ.get(args[0].upper(), args[0]), *args[1:])
    result = subprocess.run(args, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                            stderr=stderr, timeout=timeout, check=True)
    return result.stdout.decode('utf-8', errors='replace').replace('\r\n', '\n').strip()


def arch(value):
    aliases = {'amd64': 'x86_64', 'x86_64': 'x86_64', 'x64': 'x86_64',
               'arm64': 'aarch64', 'aarch64': 'aarch64'}
    if value.lower() not in aliases:
        raise ValueError('unsupported CPU architecture')
    return aliases[value.lower()]


def platform_row(system, machine, triple):
    host = arch(machine)
    suffix = {'Windows': 'pc-windows-msvc', 'Darwin': 'apple-darwin', 'Linux': 'unknown-linux-gnu'}
    binary = 'x86_64' if system == 'Windows' else host
    if system not in suffix or triple != f'{binary}-{suffix[system]}':
        raise ValueError('unsupported toolchain or non-native target')
    name = 'macos' if system == 'Darwin' else system.lower()
    ext = '.exe' if system == 'Windows' else ''
    return dict(system=name, host_arch=host, binary_arch=binary, target=triple,
                execution='native' if binary == host else 'x64-emulation',
                asset=f'onetool-{name}-{binary}{ext}')


def detect_host(*, command=None):
    command = command or run
    system = platform.system()
    machine = platform.machine()
    if system == 'Windows':
        machine = command('pwsh', '-NoProfile', '-Command',
                          '[Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()')
        if arch(machine) == 'aarch64' and sys.getwindowsversion().build < 22000:
            raise ValueError('Windows 11 required for x64 emulation')
    elif system == 'Darwin' and command('sysctl', '-in', 'sysctl.proc_translated') == '1':
        raise ValueError('run natively, not under Rosetta')
    rust = command('rustc', '-vV')
    triple, = re.findall(r'^host: (\S+)$', rust, re.M)
    row = platform_row(system, machine, triple)
    row.update(rust=rust.splitlines()[0], os_release=platform.version() if system == 'Windows'
               else platform.release(), wsl=system == 'Linux' and 'microsoft' in platform.release().lower())
    return row


def check_results(log, cases):
    # Cargo exits successfully even when an exact filter matched no tests.
    passed = re.findall(r'^test (\S+) \.\.\. ok$', log, re.M)
    summaries = [line for line in log.splitlines() if line.startswith('test result:')]
    expected = f'test result: ok. {len(cases)} passed; 0 failed; 0 ignored; 0 measured; '
    if (not cases or sorted(passed) != sorted(cases) or len(summaries) != 1
            or not re.fullmatch(re.escape(expected) + r'\d+ filtered out; finished in \d+\.\d+s',
                                summaries[0])):
        raise ValueError('missing or inconsistent test results')
    return len(passed)


def pinned_images():
    # The reviewed driver and the candidate can be separate checkouts.
    source = Path('src/shell.rs')
    images = re.findall(r'"((?:rust|debian)@sha256:[0-9a-f]{64})"', source.read_text(encoding='utf-8'))
    if len(images) != 2 or {image.split('@')[0] for image in images} != {'rust', 'debian'}:
        raise ValueError('expected two pinned sandbox images')
    return images


def inspect_images(images, engine):
    platforms = {image: run('docker', 'image', 'inspect', image, '--format',
                            '{{.Os}}/{{.Architecture}}') for image in images}
    for value in platforms.values():
        if not value.startswith('linux/') or arch(value.split('/')[1]) != engine:
            raise ValueError('image does not match Linux engine architecture')
    return platforms


def installer(binary, asset):
    stage = Path('.temp_files')
    stage.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=stage) as directory:
        local = Path(directory).resolve() / asset
        shutil.copy2(binary, local)
        if os.name == 'nt':
            for shell in ('pwsh', 'powershell.exe'):
                output = run(shell, '-NoProfile', '-NonInteractive', '-File',
                             'tests/install.ps1', '-Binary', local, timeout=120)
                if 'Windows installer checks passed.' not in output.splitlines():
                    raise ValueError(f'incomplete installer checks: {shell}')
        elif 'Unix installer checks passed.' not in run('sh', 'tests/install.sh', local,
                                                       timeout=120).splitlines():
            raise ValueError('incomplete Unix installer checks')


def acceptance(row, args):
    row.update(detect_host())
    if args.expect and (row['asset'] != args.expect or row['execution'] != 'native' or row['wsl']):
        raise ValueError('runner does not match the requested native asset')
    row['revision'] = run('git', 'rev-parse', 'HEAD')
    row['dirty'] = bool(run('git', 'status', '--porcelain', '--', 'src', 'tests', 'Cargo.toml',
                            'Cargo.lock', 'README.md', 'install.ps1', 'install.sh', '.github/workflows/ci.yml'))
    flags = ['--release', '--locked', '-j', '1', '--target', row['target']]
    row['build'] = 'failed'
    output = run('cargo', 'build', *flags, '--bin', 'onetool',
                 '--message-format=json-render-diagnostics', timeout=1200)
    artifacts = [json.loads(line) for line in output.splitlines()]
    binary, = [Path(item['executable']) for item in artifacts if item['reason'] == 'compiler-artifact'
               and item['target']['name'] == 'onetool' and item.get('executable')]
    row.update(build='passed', sha256=hashlib.sha256(binary.read_bytes()).hexdigest())
    row['installer'] = 'failed'
    installer(binary, row['asset'])
    row['installer'] = 'passed'
    row['cli'] = 'failed'
    for suite, cases in CLI.items():
        log = run('cargo', 'test', *flags, '--test', suite, '--', '--test-threads=1', timeout=600)
        row['tests'][suite] = check_results(log, cases)
    row['cli'] = 'passed'
    if args.host_only:
        return

    row['docker'] = 'unavailable'
    engine = run('docker', 'version', '--format', '{{.Server.Os}}/{{.Server.Arch}} {{.Server.Version}}')
    row['engine'] = engine
    if not engine.startswith('linux/') or os.getenv('DOCKER_DEFAULT_PLATFORM'):
        raise ValueError('require Linux Docker without a platform override')
    engine_arch = arch(engine.split()[0].split('/')[1])
    if engine_arch != row['host_arch']:
        raise ValueError('engine architecture differs from host')
    row['images'] = inspect_images(pinned_images(), engine_arch)
    row['docker'] = 'failed'
    log = run('cargo', 'test', *flags, '--bin', 'onetool', '--', '--exact', '--test-threads=1',
              *DOCKER, timeout=1200)
    row['tests']['docker'] = check_results(log, DOCKER)
    row['docker'] = 'passed'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--expect', help='require this native asset (no emulation or WSL)')
    parser.add_argument('--host-only', action='store_true', help='installer and CLI only, not Docker evidence')
    args = parser.parse_args()
    row = dict(fixture='native/v1', build='not_run', installer='not_run', cli='not_run',
               docker='not_run', tests={}, scope='host' if args.host_only else 'full')
    try:
        acceptance(row, args)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        print(f'Acceptance failed: {error}', file=sys.stderr)
        return 1
    finally:
        print(json.dumps(row, sort_keys=True))
    return 0


if __name__ == '__main__':
    sys.exit(main())
