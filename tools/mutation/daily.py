"""Run the committed mutation suite in an exclusively claimed checkout."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--ac", default="ac")
    parser.add_argument("--publish", action="store_true")
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    if args.publish:
        endpoint = os.environ["AC_WORKSPACE_ENDPOINT"]
        credential = os.environ["AC_SESSION_CREDENTIAL"]

    slot = json.loads(subprocess.check_output([
        args.ac, "slot", "claim", ".", "daily-mutation",
        "--ref", "refs/heads/main" if args.publish else "HEAD",
    ]))
    try:
        tree = slot["tree"]
        subprocess.run(["make", "formal"], cwd=tree, check=True)
        with tempfile.TemporaryDirectory(dir=output) as run:
            request = Path(run) / "mutation-observe.json"
            result = subprocess.run([
                sys.executable, "tools/mutation/mutation.py", "--check-clean",
                "--report", output / "mutation-report.json", "--observe", request,
            ], cwd=tree)
            if not request.exists():
                return result.returncode or 1
            current = request.replace(output / request.name)
            if args.publish:
                applied = subprocess.run([
                    args.ac, "workspace", "apply", endpoint, credential, current,
                ])
                if applied.returncode:
                    return applied.returncode
            return result.returncode
    finally:
        subprocess.run([args.ac, "slot", "release", slot["token"], "--discard"], check=True)


if __name__ == "__main__":
    raise SystemExit(main())
