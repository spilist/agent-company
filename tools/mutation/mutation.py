#!/usr/bin/env python3
"""Daily mutation run for translated rules.

For each translated rule (from each spec's `cases`), apply one operator
mutant at a time to the generated Rust body, run the owning compare test,
and record killed / survived. Survivors must match the checked-in registry
or the run fails. The report is published atomically with a marker so a
partial or stale report is never read as green.
"""

from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import uuid

# Mapping: spec domain -> (spec binary, owning compare test filter)
SPECS = {
    "docs": ("crates/ac-cli/src/docs/spec/.lake/build/bin/docspec", "docs"),
    "conversations": (
        "crates/ac-cli/src/conversations/spec/.lake/build/bin/conversationspec",
        "conversations",
    ),
    "issues": (
        "crates/ac-cli/src/issues/spec/.lake/build/bin/issuespec",
        "issues",
    ),
    "company": (
        "crates/ac-cli/src/company/spec/.lake/build/bin/companyspec",
        "company",
    ),
    "journal": (
        "crates/ac-cli/src/journal/spec/.lake/build/bin/journalspec",
        "workspace",
    ),
    "slots": (
        "crates/ac-cli/src/slots/spec/.lake/build/bin/slotspec",
        "slots",
    ),
    "workspace/duty": (
        "crates/ac-cli/src/workspace/duty/spec/.lake/build/bin/dutyspec",
        "workspace::duty",
    ),
    "workspace/schedule": (
        "crates/ac-cli/src/workspace/schedule/spec/.lake/build/bin/schedulespec",
        "workspace::schedule",
    ),
}

# Mapping: cases module prefix -> generated file that holds the rule bodies.
# Several modules from the journal spec live in the workspace crate tree.
MODULE_FILE = {
    "docs": "crates/ac-cli/src/docs/generated.rs",
    "conversations": "crates/ac-cli/src/conversations/generated.rs",
    "issues": "crates/ac-cli/src/issues/generated.rs",
    "company": "crates/ac-cli/src/company/generated.rs",
    "slots": "crates/ac-cli/src/slots/generated.rs",
    "duty": "crates/ac-cli/src/workspace/duty/generated.rs",
    "schedule": "crates/ac-cli/src/workspace/schedule/generated.rs",
    "journal": "crates/ac-cli/src/journal/generated.rs",
    "origin": "crates/ac-cli/src/workspace/source_inventory/generated.rs",
    "board": "crates/ac-cli/src/workspace/board/generated.rs",
    "delivery": "crates/ac-cli/src/workspace/delivery/generated.rs",
    "wiki": "crates/ac-cli/src/workspace/wiki/generated.rs",
    "worker": "crates/ac-cli/src/workspace/worker/generated.rs",
    "landing": "crates/ac-cli/src/workspace/landing/generated.rs",
    "rotation": "crates/ac-cli/src/workspace/worker/rotation_generated.rs",
    "workspace": "crates/ac-cli/src/workspace/generated.rs",
    "promise": "crates/ac-cli/src/workspace/promise_generated.rs",
    "compose": "crates/ac-cli/src/workspace/drafts/generated.rs",
    "repository": "crates/ac-cli/src/workspace/repositories/generated.rs",
}

COMPARE_SUFFIX = "::every_translated_rule_matches_its_lean_definition_on_every_sample"


def repo_root() -> str:
    out = subprocess.check_output(
        ["git", "rev-parse", "--show-toplevel"], text=True
    ).strip()
    return out


def enumerate_rules(root: str):
    rules = []
    for domain, (exe, test_domain) in sorted(SPECS.items()):
        path = os.path.join(root, exe)
        if not os.path.exists(path):
            raise SystemExit(f"spec binary missing: {exe}; run `make formal` first")
        data = json.loads(subprocess.check_output([path, "cases"]).decode())
        for name, _rows in data:
            module, _, rule = name.partition("::")
            if not rule:
                raise SystemExit(f"unexpected case name: {name}")
            rel = MODULE_FILE.get(module)
            if rel is None:
                raise SystemExit(f"no file mapping for module {module}")
            rules.append(
                {
                    "spec": domain,
                    "module": module,
                    "rule": rule,
                    "file": rel,
                    "test": test_domain + COMPARE_SUFFIX,
                }
            )
    return rules


# Provider rule: validated through provider-eval instead of `cases`.
PROVIDER = {
    "spec": "journal",
    "module": "provider",
    "rule": "provider_kind",
    "file": "crates/ac-cli/src/workspace/provider/generated.rs",
    "test": "workspace::model_tests::provider_kind_matches_lean_for_boundaries_and_all_ascii_pairs",
}


def find_body_span(text: str, rust_fn: str) -> tuple[int, int]:
    """Return (start, end) byte offsets of the fn body including braces.

    The body opens on the `pub fn` line in generated output; closing brace
    is found by brace counting outside strings, chars, and comments.
    """
    pat = re.compile(r"(?m)^pub fn " + re.escape(rust_fn) + r"\b")
    m = pat.search(text)
    if m is None:
        raise ValueError(f"fn {rust_fn} not found")
    # Body opens on the same line as the declaration.
    nl = text.find("\n", m.start())
    line = text[m.start() : nl if nl >= 0 else len(text)]
    open_idx = line.find("{")
    if open_idx < 0:
        raise ValueError(f"fn {rust_fn} has no opening brace on decl line")
    depth = 0
    i = m.start() + open_idx
    n = len(text)
    while i < n:
        c = text[i]
        two = text[i : i + 2]
        if two == "//":
            j = text.find("\n", i)
            i = n if j < 0 else j
        elif two == "/*":
            j = text.find("*/", i)
            i = n if j < 0 else j + 2
        elif c == '"':
            i += 1
            while i < n and text[i] != '"':
                if text[i] == "\\":
                    i += 1
                i += 1
            i += 1
        elif c == "'":
            i += 1
            while i < n and text[i] != "'":
                if text[i] == "\\":
                    i += 1
                i += 1
            i += 1
        elif two == 'r"' or (two == "r#" and i + 1 < n and text[i + 1] == "#"):
            # Raw string: r"..." or r#"..."#. Find the matching close.
            hashes = 0
            j = i + 1
            while j < n and text[j] == "#":
                hashes += 1
                j += 1
            if j < n and text[j] == '"':
                close = '"' + "#" * hashes
                k = text.find(close, j + 1)
                i = n if k < 0 else k + len(close)
            else:
                i += 1
        elif c == "{":
            depth += 1
            i += 1
        elif c == "}":
            depth -= 1
            i += 1
            if depth == 0:
                return (m.start() + open_idx, i)
        else:
            i += 1
    raise ValueError(f"fn {rust_fn} body never closes")


# Operators applied inside a rule body, one mutant per class that applies.
# Each transform is semantics-preserving syntactically (same types) so a
# compile break is a genuine invalid-mutant error, never a false kill.
#
# Comparisons are tried longest-first so `<=` becomes `>` and never
# `<`->`>=` glued over its `=`. Arrows (`=>`, `->`) and generic `<` are
# skipped with a scan, since match arms and `Vec<T>` shapes contain them
# and mutating them would only produce invalid Rust.
def cmp_mutant(body: str):
    i = 0
    n = len(body)
    while i < n:
        two = body[i : i + 2]
        if two in ("=>", "->"):
            i += 2
            continue
        for old, new in [("<=", ">"), (">=", "<")]:
            if body.startswith(old, i):
                return body[:i] + new + body[i + 2 :]
        if body[i] == "<" and i > 0 and (
            body[i - 1].isalnum() or body[i - 1] in "_>:" or body[i - 1] in "(&{,|"
        ):
            # Generic argument list, turbofish start `::<`, or block
            # context: generated bodies only, no operator follows.
            i += 1
            continue
        if body[i] == "<":
            return body[:i] + ">=" + body[i + 1 :]
        if body[i] == ">" and not body.startswith("=>", i):
            if i > 0 and (body[i - 1].isalnum() or body[i - 1] in "_>"):
                # Generic close such as `Vec<bool>>`; comparisons are
                # spaced (`a > b`) in generated output.
                i += 1
                continue
            return body[:i] + "<=" + body[i + 1 :]
        i += 1
    return None


def logic_mutant(body: str):
    # Skip `&&`/`||` inside closure patterns such as `|&&x|`, where
    # replacing them breaks syntax. Patterns are `|...|`; a logical
    # operator sits between expressions and never touches `|` on
    # either side except as an operand separator (already spaced).
    i = 0
    while i < len(body) - 1:
        two = body[i : i + 2]
        if two in ("&&", "||"):
            prev_pipe = i > 0 and body[i - 1] == "|"
            nxt_pipe = i + 2 < len(body) and body[i + 2] == "|"
            if prev_pipe or nxt_pipe:
                i += 1
                continue
            return body[:i] + ("||" if two == "&&" else "&&") + body[i + 2 :]
        i += 1
    return None


def operator_mutants(body: str):
    out = []
    if "==" in body:
        out.append(("eq", body.replace("==", "!=", 1)))
    cm = cmp_mutant(body)
    if cm is not None:
        out.append(("cmp", cm))
    lm = logic_mutant(body)
    if lm is not None:
        out.append(("logic", lm))
    if re.search(r"\btrue\b", body):
        out.append(("bool", re.sub(r"\btrue\b", "false", body, count=1)))
    elif re.search(r"\bfalse\b", body):
        out.append(("bool", re.sub(r"\bfalse\b", "true", body, count=1)))
    return out


def mutants_for(rule: dict, text: str):
    body_start, body_end = find_body_span(text, rule["rule"])
    body = text[body_start:body_end]
    out = []
    for kind, mutated in operator_mutants(body):
        out.append({"kind": kind, "mutated_body": mutated})
    return body_start, body_end, out


def run_test(root: str, test_filter: str, timeout: int = 120) -> str:
    cmd = [
        "cargo",
        "test",
        "--locked",
        "-p",
        "ac-cli",
        "--lib",
        test_filter,
        "--",
        "--exact",
    ]
    try:
        p = subprocess.run(
            cmd, cwd=root, capture_output=True, text=True, timeout=timeout
        )
    except subprocess.TimeoutExpired:
        return "error:timeout"
    out = p.stdout + p.stderr
    if p.returncode == 0:
        # A filtered run that matches nothing exits 0 without tests; that is
        # never a kill. Require at least one test to have run.
        results = re.findall(r"test result: \w+\. (\d+) passed", out)
        if not results or all(int(n) == 0 for n in results):
            return "error:no-test-ran"
        return "passed"
    # A test failure prints "error: test failed"; a compiler or cargo error
    # prints error[...] or could not compile. Both need different verdicts.
    if "error: test failed" in out:
        return "FAILED"
    return "error:build"


def restore(root: str, rel: str):
    subprocess.run(["git", "checkout", "--", rel], cwd=root, check=True)


def apply_mutant(root: str, rel: str, start: int, end: int, mutated_body: str):
    path = os.path.join(root, rel)
    text = open(path).read()
    fd, tmp = tempfile.mkstemp(
        dir=os.path.dirname(path), prefix=".mutant-", suffix=".tmp"
    )
    with os.fdopen(fd, "w") as f:
        f.write(text[:start] + mutated_body + text[end:])
    os.replace(tmp, path)


# Dispatch removal: replace the rule's dispatcher arm body with json null.
def dispatcher_mutant(text: str, rule_name: str):
    pat = re.compile(re.escape('"%s"' % rule_name) + r"\s*=>\s*")
    m = pat.search(text)
    if m is None:
        return None
    # Replace up to the arm-terminating comma at depth zero (paren/brace).
    i = m.end()
    paren = 0
    brace = 0
    n = len(text)
    while i < n:
        c = text[i]
        two = text[i : i + 2]
        if two == "//":
            j = text.find("\n", i)
            i = n if j < 0 else j
        elif two == "/*":
            j = text.find("*/", i)
            i = n if j < 0 else j + 2
        elif c == '"':
            i += 1
            while i < n and text[i] != '"':
                if text[i] == "\\":
                    i += 1
                i += 1
            i += 1
        elif c == "(":
            paren += 1
        elif c == ")":
            paren -= 1
        elif c == "{":
            brace += 1
        elif c == "}":
            brace -= 1
        elif c == "," and paren == 0 and brace == 0:
            return (m.end(), i, "serde_json::json!(null)")
        i += 1
    return None


def build_items(root: str, limit: int | None, only_rule: str | None):
    rules = enumerate_rules(root) + [PROVIDER]
    items = []
    files = {}
    for rule in rules:
        if only_rule and rule["rule"] != only_rule:
            continue
        rel = rule["file"]
        if rel not in files:
            files[rel] = open(os.path.join(root, rel)).read()
        text = files[rel]
        try:
            start, end, ops = mutants_for(rule, text)
        except ValueError as e:
            items.append({"rule": rule, "kind": "span-error", "note": str(e)})
            continue
        for op in ops:
            items.append(
                {
                    "rule": rule,
                    "kind": op["kind"],
                    "name": f"{rule['spec']}::{rule['rule']}:{op['kind']}",
                    "mode": "body",
                    "start": start,
                    "end": end,
                    "mutated": op["mutated_body"],
                }
            )
        dm = dispatcher_mutant(text, rule["rule"]) if rule["module"] != "provider" else None
        if dm is not None:
            items.append(
                {
                    "rule": rule,
                    "kind": "dispatch",
                    "name": f"{rule['spec']}::{rule['rule']}:dispatch",
                    "mode": "dispatch",
                    "start": dm[0],
                    "end": dm[1],
                    "mutated": dm[2],
                }
            )
    if limit is not None:
        items = items[:limit]
    return items


def run_all(root: str, items, timeout: int):
    results = []
    survivors = []
    errors = []
    for it in items:
        rule = it["rule"]
        rel = rule["file"]
        try:
            apply_mutant(root, rel, it["start"], it["end"], it["mutated"])
            res = run_test(root, rule["test"], timeout)
        except Exception as e:  # noqa: BLE001 - record, do not crash the fleet
            res = f"error:{e}"
        finally:
            restore(root, rel)
        entry = {"name": it.get("name", rule["rule"] + ":" + it["kind"]), "result": res}
        results.append(entry)
        if res == "passed":
            survivors.append(entry["name"])
        elif res.startswith("error"):
            errors.append(entry)
        print(f"{entry['name']}: {res}", flush=True)
    return results, survivors, errors


def publish_report(path: str, report: dict) -> None:
    body = json.dumps(report, indent=2, sort_keys=True).encode()
    report["sha256"] = hashlib.sha256(body).hexdigest()
    body = (json.dumps(report, indent=2, sort_keys=True) + "\n").encode()
    write_atomic(path, body)


def write_atomic(path: str, body: bytes) -> None:
    d = os.path.dirname(path) or "."
    os.makedirs(d, exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=d, prefix=".mutation-", suffix=".tmp")
    with os.fdopen(fd, "wb") as f:
        f.write(body)
    os.replace(tmp, path)


def observe_request(
    survivors: list, unregistered: list, expected: int, attempted: int, run_id: str, failed: bool
):
    readings = [
        {
            "subject": "mutation survivors",
            "level": "attention" if survivors else "ok",
            "summary": (
                f"{len(survivors)} surviving of {attempted} mutants "
                f"({expected} enumerated)."
            )[:300],
        },
        {
            "subject": "mutation survivors listed",
            "level": "attention" if unregistered else "ok",
            "summary": (
                f"{len(unregistered)} unregistered survivors."
                if unregistered
                else "0 unregistered survivors."
            )[:300],
        },
        {
            "subject": "mutation report",
            "level": "attention" if failed else "ok",
            "summary": (
                f"Attempted {attempted} of {expected} enumerated mutants."
                + (" Check failed. See mutation-report.json and service log." if failed else "")
            )[:300],
        },
    ]
    for name in survivors[:47]:
        readings.append(
            {
                "subject": f"mutant survivor: {name}"[:120],
                "level": "attention",
                "summary": ("Unlisted." if name in unregistered else "Registered.")[:300],
            }
        )
    if len(survivors) > 47:
        readings.append(
            {
                "subject": "mutation survivors overflow",
                "level": "attention",
                "summary": f"Served {len(survivors) - 47} more survivors than 47 shown.",
            }
        )
    if len(readings) > 50:
        readings = readings[:49] + [
            {"subject": "mutation survivors overflow", "level": "attention",
             "summary": "Overflow beyond 50 subjects."}
        ]
    return {
        "key": f"mutation-{run_id}",
        "command": {
            "operation": "observe",
            "valid_seconds": 86400,
            "readings": readings,
        },
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--limit", type=int, default=None)
    ap.add_argument("--only", default=None, help="run one rule only")
    ap.add_argument("--report", default=None)
    ap.add_argument("--observe", default=None, help="write observe request JSON here")
    ap.add_argument("--registry", default=None)
    ap.add_argument("--timeout", type=int, default=120)
    ap.add_argument("--check-clean", action="store_true", help="refuse when tree is dirty")
    args = ap.parse_args()

    root = repo_root()
    if args.check_clean:
        rules_now = enumerate_rules(root)
        files = sorted({r["file"] for r in rules_now} | {PROVIDER["file"]})
        out = subprocess.check_output(
            ["git", "status", "--porcelain", "--"] + files, cwd=root, text=True
        )
        if out.strip():
            print("refusing: generated files are not clean:\n" + out)
            return 1
    registry_path = args.registry or os.path.join(
        os.path.dirname(os.path.abspath(__file__)), "registry.json"
    )
    registry = {"survivors": []}
    if os.path.exists(registry_path):
        registry = json.load(open(registry_path))
    allowed = {}
    invalid_rows = []
    for _entry in registry.get("survivors", []):
        _name = _entry.get("mutant") if isinstance(_entry, dict) else None
        _reason = _entry.get("reason", "") if isinstance(_entry, dict) else ""
        if _name and isinstance(_reason, str) and _reason.strip():
            allowed[_name] = _reason.strip()
        else:
            invalid_rows.append(_entry)

    items = build_items(root, args.limit, args.only)
    span_errors = [it for it in items if it.get("kind") == "span-error"]
    items = [it for it in items if it.get("kind") != "span-error"]
    if span_errors:
        print(f"span errors: {len(span_errors)}", file=sys.stderr)
        for e in span_errors:
            print(f"  {e['rule']['rule']}: {e['note']}")

    started = datetime.datetime.now(datetime.timezone.utc)
    results, survivors, errors = run_all(root, items, args.timeout)
    generated_files = sorted(set(MODULE_FILE.values()) | {PROVIDER["file"]})
    post_status = subprocess.check_output(
        ["git", "status", "--porcelain", "--"] + generated_files, cwd=root, text=True
    )
    if post_status.strip():
        errors.append(
            {
                "name": "tree:generated-residue",
                "result": "error:residue",
                "detail": post_status,
            }
        )
        print("generated files not clean after run:\n" + post_status, file=sys.stderr)
        print(
            "recover with: git checkout -- " + " ".join(generated_files),
            file=sys.stderr,
        )
    ok = [r for r in results if r["result"] in ("FAILED",)]
    span_err_count = len(span_errors)

    report = {
        "version": 1,
        "date": started.isoformat(timespec="seconds"),
        "commit": subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=root, text=True
        ).strip(),
        "expected_count": len(items) + span_err_count,
        "attempted": len(results),
        "mutants": results,
        "survivors": survivors,
        "errors": errors,
        "registry": registry_path,
    }
    if args.report:
        publish_report(args.report, report)

    unregistered = [s for s in survivors if s not in allowed]
    stale_rows = [m for m in allowed if m not in survivors]
    failed = bool(errors or unregistered or stale_rows or span_err_count or invalid_rows)
    if args.observe:
        request = observe_request(
            survivors, unregistered, report["expected_count"], len(results), uuid.uuid4().hex, failed
        )
        write_atomic(args.observe, (json.dumps(request, indent=2) + "\n").encode())
    print(
        f"summary: killed={len(ok)} survived={len(survivors)} "
        f"errors={len(errors)} total={len(results)} unregistered={len(unregistered)}"
    )
    if stale_rows:
        print(f"stale registry rows: {stale_rows}")
    if invalid_rows:
        print(f"invalid registry rows (mutant with a blank reason): {invalid_rows}")
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
