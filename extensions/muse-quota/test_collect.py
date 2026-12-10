"""Boundary checks for the Muse quota extension."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import collect


class QuotaTest(unittest.TestCase):
    def sample(self):
        return {"allowance": {"asOfMs": 1234000,
                              "window": {"usedPercent": 20, "resetsAtMs": 5000000},
                              "weekly": {"usedPercent": 100, "resetsAtMs": 9000000}}}

    def test_windows_and_observation_timestamp(self):
        account = collect.convert(self.sample())
        self.assertEqual(account["updated_at"], 1234000)
        self.assertEqual(account["windows"], [
            {"label": "window", "remaining": 80, "resets_at": 5000},
            {"label": "weekly", "remaining": 0, "resets_at": 9000}])
        self.assertIsNone(account["error"])

    def test_bad_or_incomplete_observation_stays_unknown(self):
        for bad in ({}, {"allowance": {"asOfMs": 123}},
                    {"allowance": {"asOfMs": 123, "window": {"usedPercent": True}}}):
            self.assertEqual(collect.convert(bad), collect.unavailable())
        bad = self.sample()
        bad["allowance"]["weekly"]["usedPercent"] = float("nan")
        self.assertEqual(collect.convert(bad), collect.unavailable())

    def test_cli_uses_muse_json_and_never_echoes_failure_output(self):
        with tempfile.TemporaryDirectory() as root:
            fake = Path(root) / "muse"
            fake.write_text("#!/bin/sh\n[ \"$1 $2\" = 'usage --json' ] || exit 1\nprintf '%s' '" + json.dumps(self.sample()) + "'\n")
            fake.chmod(0o755)
            env = dict(os.environ, PATH=root + os.pathsep + os.environ["PATH"])
            command = [sys.executable, str(Path(collect.__file__))]
            output = subprocess.run(command, input="{}", capture_output=True, text=True,
                                    env=env, check=True)
            self.assertEqual(json.loads(output.stdout), collect.convert(self.sample()))
            fake.write_text("#!/bin/sh\necho secret >&2\nexit 1\n")
            output = subprocess.run(command, input="{}", capture_output=True, text=True,
                                    env=env, check=True)
            self.assertEqual(json.loads(output.stdout), collect.unavailable())
            self.assertNotIn("secret", output.stdout + output.stderr)


if __name__ == "__main__":
    unittest.main()
