#!/usr/bin/env python3
"""Audit: which handwritten tests alone catch the translated-rule mutants?

For each candidate test that asserts on a translated function output, apply
mutants of the rules it references and run the candidate test alone and the
owning compare alone. Solo kill = candidate fails while its compare passes.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import mutation as M

CANDIDATES = {
    # (spec, rule) pairs: rule names repeat across specs (e.g. journal
    # contains its own `due`); audit must apply only the owning spec's
    # mutants.
    "issues-check": {
        "file": "crates/ac-cli/src/issues/tests.rs",
        "tests": ["draft_facts_rejects_duplicate_acceptance_and_wrong_column"],
        "rules": [("issues", "check")],
    },
    "landing-allowed": {
        "file": "crates/ac-cli/src/workspace/landing/tests.rs",
        "tests": ["sha_test_failure_retries_without_rerun_and_red_waits"],
        "rules": [
            ("journal", "rerun_allowed"),
            ("journal", "conflict_resume_allowed"),
            ("journal", "review_allowed"),
        ],
    },
    "seat-act": {
        "file": "crates/ac-cli/src/workspace/worker/seat_tests.rs",
        # Retired after measurement (solo_kills 0): the two seat_act
        # tests were deleted. Kept in CANDIDATES history only.
        "tests": [],
        "rules": [("journal", "seat_act")],
    },
    "schedule-emitted": {
        "file": "crates/ac-cli/src/workspace/schedule/model_tests.rs",
        # Retired after measurement (solo_kills 0): the model_tests file
        # was deleted together with its mod declaration.
        "tests": [],
        "rules": [
            ("workspace/schedule", "due"),
            ("workspace/schedule", "should_start"),
            ("workspace/schedule", "uncertain"),
            ("workspace/schedule", "next_due"),
        ],
    },
}


def test_path(root: str, fn: str) -> str:
    out = subprocess.check_output(
        ["cargo", "test", "--locked", "--lib", "--", "--list"],
        cwd=root,
        text=True,
    )
    for line in out.splitlines():
        if line.strip().endswith(f"::{fn}: test") or line.strip().endswith(f"::{fn}"):
            return line.strip().removesuffix(": test")
    raise SystemExit(f"test fn not found: {fn}")


def main() -> int:
    root = M.repo_root()
    items_by_rule = {}
    for it in M.build_items(root, None, None):
        items_by_rule.setdefault(
            (it["rule"]["spec"], it["rule"]["rule"]), []
        ).append(it)
    rules = M.enumerate_rules(root) + [M.PROVIDER]
    by_rule = {(r["spec"], r["rule"]): r for r in rules}
    result = {}
    for name, cand in CANDIDATES.items():
        kills = 0
        probes = 0
        for tn in cand["tests"]:
            tpath = test_path(root, tn)
            for rnd in cand["rules"]:
                rule = by_rule[rnd]
                rel = rule["file"]
                for it in items_by_rule.get(rnd, []):
                    text = open(os.path.join(root, rel)).read()
                    open(os.path.join(root, rel), "w").write(
                        text[: it["start"]] + it["mutated"] + text[it["end"] :]
                    )
                    probes += 1
                    try:
                        cand_res = M.run_test(root, tpath, 120)
                        comp_res = M.run_test(root, rule["test"], 120)
                    finally:
                        M.restore(root, rel)
                    solo = cand_res == "FAILED" and comp_res == "passed"
                    if solo:
                        kills += 1
                    print(
                        f"{name} {tn} {rnd}:{it['kind']} cand={cand_res} "
                        f"compare={comp_res} solo={solo}",
                        flush=True,
                    )
        result[name] = {"solo_kills": kills, "probes": probes}
    with open(os.path.join(os.path.dirname(__file__), "audit-result.json"), "w") as f:
        json.dump(result, f, indent=2)
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
