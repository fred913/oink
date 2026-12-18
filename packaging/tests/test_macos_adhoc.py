"""Ad-hoc Mac bundles must stay distinct from the Developer ID release path."""
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / 'packaging/macos'), str(ROOT / 'build-support')]
import adhoc
import content
import signing


class LocalSignatureTests(unittest.TestCase):
    def test_no_shared_app_group(self):
        content.verify_component_groups('backend', {}, None)
        with self.assertRaisesRegex(RuntimeError, 'App Group'):
            content.verify_component_groups('backend', {'com.apple.security.application-groups': ['TEAM.files']}, None)

    def test_ad_hoc_gate_requires_runtime_and_no_authority(self):
        with patch.object(adhoc.subprocess, 'run') as run:
            run.return_value.stderr = 'Signature=adhoc\nflags=0x10002(adhoc,runtime)\n'
            adhoc.verify_code(Path('Oink.app'))
            self.assertIn('--strict', run.call_args_list[0].args[0])
            for details in ('Signature=adhoc\n', 'flags=runtime\n', 'Signature=adhoc\nruntime\nAuthority=test\n'):
                run.return_value.stderr = details
                with self.assertRaisesRegex(RuntimeError, 'ad-hoc'):
                    adhoc.verify_code(Path('Oink.app'))

    def test_developer_id_gate_rejects_ad_hoc(self):
        with patch.object(signing, 'private_run') as run:
            run.return_value.stderr = 'Signature=adhoc\nflags=0x10002(adhoc,runtime)\n'
            with self.assertRaisesRegex(RuntimeError, 'Developer ID'):
                signing.verify_signature(Path('Oink.app'), 'TEAM')

    def test_ad_hoc_cannot_request_notarization(self):
        result = subprocess.run([sys.executable, str(ROOT / 'packaging/macos/build.py'),
                                 '--build', '307009', '--binaries', '.', '--output', '.',
                                 '--source-tree-sha256', '0' * 64, '--tool-cache', '.',
                                 '--ad-hoc', '--notary-profile', 'production'], capture_output=True, text=True)
        self.assertEqual(result.returncode, 2)
        self.assertIn('ad-hoc builds cannot use release signing', result.stderr)
