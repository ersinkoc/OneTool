"""Stage pinned x86_64 macOS Docker tooling for a single hosted job."""
import hashlib
import os
import platform
import subprocess
import tarfile
import tempfile
from pathlib import Path


# Release archives, not Homebrew formulae. Check the publishers' digests again
# when updating these pins. The QEMU distribution includes its dylibs and EFI.
PACKAGES = {
    'colima': ('https://github.com/abiosoft/colima/releases/download/v0.10.3/colima-Darwin-x86_64',
               '3082737fe8a98afda11cba7d9a20b6e56fe80c6153464beda04bec630758770b'),
    'docker': ('https://download.docker.com/mac/static/stable/x86_64/docker-29.10.2.tgz',
               '9c6e016313cca6e838e902a8506e3da2aed0ebcbe0f1d40ca483e65e5523a14d'),
    'lima': ('https://github.com/lima-vm/lima/releases/download/v2.3.1/lima-2.3.1-Darwin-x86_64.tar.gz',
             '56a2c9f6a78267d333ebd48da3e254898dc5dce81eb16757e8908404de909baf'),
    'qemu': ('https://github.com/rancher-sandbox/rancher-desktop-qemu/releases/download/'
             'v9.2.0.rd2/qemu-9.2.0.rd2-darwin-x86_64.tar.gz',
             'c25f85aa32993b1974705a21515890a66a72f773d2f1a01758c207d827ace47d'),
}


def download(url, path):
    subprocess.run(['/usr/bin/curl', '-qfsSL', '--proto', '=https', '--proto-redir', '=https',
                    '--max-filesize', '67108864', '--connect-timeout', '15', '--max-time', '150',
                    '--output', path, url], check=True, timeout=160, stdin=subprocess.DEVNULL)


def stage(root):
    with tempfile.TemporaryDirectory(dir=root) as temp:
        cache = Path(temp)
        for name, (url, digest) in PACKAGES.items():
            path = cache / name
            download(url, path)
            if hashlib.sha256(path.read_bytes()).hexdigest() != digest:
                raise ValueError(f'{name} SHA-256 mismatch')

        # All four pins must match before opening any archive. Preserve QEMU's
        # relative library links, but never permit a link outside its tree.
        for name in ('docker', 'lima', 'qemu'):
            with tarfile.open(cache / name, 'r:gz') as archive:
                archive.extractall(root / name, filter='data')
        tools = root / 'bin'
        tools.mkdir()
        (cache / 'colima').rename(tools / 'colima')
        (root / 'docker/docker/docker').rename(tools / 'docker')
        # Keep limactl and QEMU at their original paths for resource lookup.
        for directory, names in [(tools, ('colima', 'docker')),
                                 (root / 'lima/bin', ('limactl',)),
                                 (root / 'qemu/bin', ('qemu-img', 'qemu-system-x86_64'))]:
            for name in names:
                tool = directory / name
                if tool.is_symlink():
                    raise ValueError(f'{name} is not an Intel macOS executable')
                with tool.open('rb') as binary:
                    if binary.read(8) != bytes.fromhex('cffaedfe07000001'):
                        raise ValueError(f'{name} is not an Intel macOS executable')
                tool.chmod(0o700)
    return tools, root / 'lima/bin', root / 'qemu/bin'


def main():
    if (os.getenv('RUNNER_ENVIRONMENT') != 'github-hosted' or os.getenv('RUNNER_ARCH') != 'X64'
            or platform.system() != 'Darwin' or platform.machine() != 'x86_64'):
        raise ValueError('expected a hosted Intel Mac')
    root = Path(tempfile.mkdtemp(prefix='intel-docker-', dir=os.environ['RUNNER_TEMP']))
    paths = stage(root)
    # Only publish the private directories to subsequent steps on this runner.
    with open(os.environ['GITHUB_PATH'], 'a', encoding='utf-8') as output:
        for path in paths:
            print(path, file=output)


if __name__ == '__main__':
    main()
