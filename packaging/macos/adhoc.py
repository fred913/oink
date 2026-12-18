"""Verify locally signed Mac code and the app a DMG user would copy."""
import os
from pathlib import Path
import subprocess
import tempfile

from macos_launch_smoke import launch_smoke
from macos_registration import temporary_registrations
from provenance import digest


def verify_code(path):
    subprocess.run(['codesign', '--verify', '--strict', '--deep', path], check=True)
    details = subprocess.run(['codesign', '-dvv', path], capture_output=True, text=True, check=True).stderr
    if ('Signature=adhoc' not in details.splitlines() or 'runtime' not in details
            or any(line.startswith('Authority=') for line in details.splitlines())):
        raise RuntimeError(f'Expected ad-hoc hardened runtime signature on {path.name}')


def verify_image(image, original, identity, arch, components):
    from content import verify_app

    subprocess.run(['hdiutil', 'verify', image], check=True)
    with tempfile.TemporaryDirectory(prefix='oink-copy-', suffix='.noindex') as directory:
        root = Path(directory)
        mount = root / 'volume'
        app = root / original.name
        subprocess.run(['hdiutil', 'attach', image, '-readonly', '-nobrowse', '-mountpoint', mount], check=True)
        try:
            if os.readlink(mount / 'Applications') != '/Applications':
                raise RuntimeError('DMG Applications link is incorrect')
            subprocess.run(['ditto', mount / original.name, app], check=True)
        finally:
            subprocess.run(['hdiutil', 'detach', mount], check=True)
        if verify_app(app, identity, arch, ad_hoc=True) != components:
            raise RuntimeError('DMG component inventory changed')
        for name in (identity['metadata_file'], 'report-manifest.json'):
            relative = Path('Contents/Resources') / name
            if digest(app / relative) != digest(original / relative):
                raise RuntimeError('DMG metadata changed: ' + name)
        extensions = [(identity['macos']['file_provider_bundle'], identity['macos']['file_provider_id']),
                      ('OinkFinderSync.appex', identity['bundle_id'] + '.findersync')]
        with temporary_registrations(app, extensions):
            launch_smoke(app / 'Contents/MacOS' / identity['binaries']['backend'], seconds=10)
        print('DMG verified including Applications link, copied app signatures, architecture and startup.')
