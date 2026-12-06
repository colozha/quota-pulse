#!/usr/bin/env python3
"""Build a locked, offline RPM in a rootless Fedora 44 container."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tomllib

ROOT = Path(__file__).resolve().parent.parent
IMAGE = 'localhost/quota-pulse-rpm:44'

def run(*args, **kwargs):
    return subprocess.run(args, cwd=ROOT, check=True, **kwargs)

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--release', type=int, default=3)
    parser.add_argument('--reuse-image', action='store_true')
    args = parser.parse_args()
    if args.release < 1:
        parser.error('release must be positive')
    cargo = shutil.which('cargo') or str(Path.home() / '.cargo/bin/cargo')
    version = tomllib.loads((ROOT / 'Cargo.toml').read_text())['package']['version']
    name = f'quota-pulse-{version}'
    work = ROOT / 'target/rpm'
    source = work / name
    if source.exists():
        shutil.rmtree(source)
    source.mkdir(parents=True)
    # Explicit allowlist: no target files, credentials, logs, or personal configuration.
    for entry in ['src', 'tests', 'assets', 'packaging', 'Cargo.toml', 'Cargo.lock', 'LICENSE', 'README.md']:
        src, dst = ROOT / entry, source / entry
        if src.is_dir():
            shutil.copytree(src, dst, ignore=shutil.ignore_patterns('__pycache__', '*.log'))
        else:
            shutil.copy2(src, dst)
    result = run(cargo, 'vendor', '--locked', str(source / 'vendor'), stdout=subprocess.PIPE, text=True)
    # cargo vendor prints an absolute path; the source archive must remain relocatable.
    config = result.stdout.replace(str(source / 'vendor'), 'vendor')
    (source / '.cargo').mkdir()
    (source / '.cargo/config.toml').write_text(config)
    metadata = json.loads(run(cargo, 'metadata', '--locked', '--offline', '--format-version', '1', stdout=subprocess.PIPE, text=True).stdout)
    licenses = source / 'THIRD_PARTY_LICENSES'
    licenses.mkdir()
    manifest = []
    for package in metadata['packages']:
        if not package['source']:
            continue
        identifier = f"{package['name']}-{package['version']}"
        manifest.append(f"{identifier}: {package['license']}")
        directory = Path(package['manifest_path']).parent
        for license_file in directory.rglob('*'):
            if license_file.is_file() and license_file.name.upper().startswith(('LICENSE', 'COPYING', 'NOTICE', 'UNLICENSE')):
                dest = licenses / identifier / license_file.relative_to(directory)
                dest.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(license_file, dest)
    (licenses / 'DEPENDENCIES.txt').write_text('\n'.join(sorted(manifest)) + '\n')
    top = work / f'rpmbuild-{args.release}'
    for directory in ['SOURCES', 'SPECS', 'BUILD', 'BUILDROOT', 'RPMS', 'SRPMS']:
        (top / directory).mkdir(parents=True, exist_ok=True)
    archive = top / 'SOURCES' / f'{name}.tar.gz'
    with tarfile.open(archive, 'w:gz') as tar:
        tar.add(source, arcname=name)
    shutil.copy2(ROOT / 'packaging/quota-pulse.spec', top / 'SPECS')
    if not args.reuse_image:
        run('podman', 'build', '-t', IMAGE, '-f', 'packaging/rpm/Containerfile', '.')
    run('podman', 'run', '--rm', '--network=none', '--userns=keep-id', '-v', f'{top}:/rpmbuild:Z', IMAGE,
        'rpmbuild', '-ba', '--define', '_topdir /rpmbuild', '--define', f'quota_release {args.release}', '/rpmbuild/SPECS/quota-pulse.spec')
    dist = ROOT / 'dist'
    dist.mkdir(exist_ok=True)
    for rpm in list((top / 'RPMS').rglob('*.rpm')) + list((top / 'SRPMS').glob('*.rpm')):
        shutil.copy2(rpm, dist / rpm.name)
    files = sorted(dist.glob('*.rpm'))
    (dist / 'SHA256SUMS').write_text(''.join(f'{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n' for p in files))
    print(f'RPM, SRPM, and SHA256SUMS: {dist}')

if __name__ == '__main__':
    main()
