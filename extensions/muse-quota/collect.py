#!/usr/bin/env python3
"""Translate Muse's local allowance observation to an Overlord quota account."""
import json
import math
import subprocess


def unavailable():
    return {"id": "muse:local", "provider": "muse", "updated_at": 0,
            "windows": [], "error": "Muse usage unavailable"}


def convert(usage):
    try:
        allowance = usage["allowance"]
        observed = allowance["asOfMs"]
        if isinstance(observed, bool) or not isinstance(observed, int) or observed <= 0:
            return unavailable()
        windows = []
        for name in ("window", "weekly"):
            window = allowance[name]
            used = window["usedPercent"]
            reset = window["resetsAtMs"]
            if (isinstance(used, bool) or not isinstance(used, (int, float))
                    or not math.isfinite(used) or not 0 <= used <= 100
                    or isinstance(reset, bool) or not isinstance(reset, int) or reset <= 0):
                return unavailable()
            windows.append({"label": name, "remaining": 100 - used, "resets_at": reset // 1000})
        return {"id": "muse:local", "provider": "muse", "updated_at": observed,
                "windows": windows, "error": None}
    except (KeyError, TypeError, ValueError, OverflowError):
        return unavailable()


def collect():
    try:
        result = subprocess.run(["muse", "usage", "--json"], capture_output=True,
                                text=True, timeout=30, check=True)
        return convert(json.loads(result.stdout))
    except (OSError, UnicodeError, subprocess.SubprocessError, ValueError):
        return unavailable()


if __name__ == "__main__":
    print(json.dumps(collect(), allow_nan=False))
