#!/bin/sh
# Classify the CI verification scope for the current event, fail-closed.
# Ported from ceal's .github/actions/ci-scope (read-only; ceal code never runs
# here). AC-specific: only plain Markdown under docs/, AGENTS.md and README.md
# count as docs-only, and only when no executable surface names them.
#
# Environment:
#   CI_EVENT      github.event_name (pull_request | push)
#   CI_DRAFT      pull_request.draft ("true" | "false")
#   CI_BASE_SHA   base commit for the diff (pull_request.base.sha | event.before)
#   CI_HEAD_SHA   head commit for the diff (pull_request.head.sha | github.sha)
#   GITHUB_OUTPUT output file, when running under GitHub Actions
#   GITHUB_REPOSITORY owner/repo slug, for the push PR-proof lookup
#   GH_TOKEN      actions+statuses read token, for that lookup
#   CI_CURRENT_TREE override of the checked-out tree hash (tests only)
#
# Outputs (appended to $GITHUB_OUTPUT when set, printed as JSON on stdout):
#   profile=full|docs-only
#   run=true|false      false skips every heavy job (draft PR, duplicate push)
#   skip=true|false     true when a green pull_request run already verified
#                       the exact merged tree (pull_request_tree_verified)
#   seed=true|false     true only on a skipped push whose before..head diff
#                       touches a Lean cache input; the narrow lean-seed job
#                       then saves the new main cache (full pushes already
#                       seed via formal, so seed stays false there)
#   tree=<hash>         tree hash of the checked-out commit under test
set -eu

emit() {
    profile="$1"; run="$2"; skip="$3"; reason="$4"; seed="${5:-false}"
    if [ -n "${GITHUB_OUTPUT:-}" ]; then
        printf 'profile=%s\nrun=%s\nskip=%s\nreason=%s\nseed=%s\ntree=%s\n' "$profile" "$run" "$skip" "$reason" "$seed" "$current_tree" >> "$GITHUB_OUTPUT"
    fi
    printf '{"profile": "%s", "run": %s, "skip": %s, "reason": "%s", "seed": %s, "tree": "%s"}\n' "$profile" "$run" "$skip" "$reason" "$seed" "$current_tree"
}

# Whether a pushed path feeds the Lean cache key in
# .github/actions/verify-setup/action.yml (the 9 hashFiles patterns).
# Shell case patterns use * which also matches /, so a match over-triggers
# (extra seed build, safe). Both glob depths are listed explicitly so a
# zero-directory spec/ path (src/spec/*.lean) still matches.
is_lean_input() {
    case "$1" in
        lean-toolchain) return 0 ;;
        crates/ac-cli/src/spec/*.lean) return 0 ;;
        crates/ac-cli/src/*/spec/*.lean) return 0 ;;
        crates/ac-cli/src/*/spec/lakefile.toml) return 0 ;;
        crates/ac-cli/src/*/spec/lakefile.lean) return 0 ;;
        crates/ac-cli/src/*/spec/lake-manifest.json) return 0 ;;
        crates/ac-cli/spec/*.lean) return 0 ;;
        crates/ac-cli/spec/lakefile.toml) return 0 ;;
        crates/ac-cli/spec/lake-manifest.json) return 0 ;;
    esac
    return 1
}

# Whether before..head changed any Lean cache input. Uses a diff without
# rename detection so a rename away from a Lean file still lists the old
# Lean path. Failure to compute leaves seed=true; unknown stays full CI.
touch_lean_input() {
    raw=$(git diff --name-only -z --diff-filter=ACDMRT "${CI_BASE_SHA}..${CI_HEAD_SHA}" 2>/dev/null) || return 1
    ls_paths=$(printf '%s' "$raw" | tr '\0' '\n')
    printf '%s\n' "$ls_paths" | while IFS= read -r p; do
        if is_lean_input "$p"; then
            printf '%s\n' "$p"
            break
        fi
    done
}

CI_EVENT="${CI_EVENT:-}"
CI_DRAFT="${CI_DRAFT:-false}"
CI_BASE_SHA="${CI_BASE_SHA:-}"
CI_HEAD_SHA="${CI_HEAD_SHA:-}"
if [ -n "${CI_CURRENT_TREE:-}" ]; then
    current_tree="$CI_CURRENT_TREE"
else
    current_tree=$(git rev-parse --verify 'HEAD^{tree}' 2>/dev/null || echo '')
fi

# Draft pull requests run nothing: nothing merges from a draft.
if [ "$CI_EVENT" = "pull_request" ] && [ "$CI_DRAFT" = "true" ]; then
    emit full false false draft_pull_request
    exit 0
fi

# A main push is skipped only when the merged tree on main is the exact
# tree a green pull_request run verified. The push SHA is the merge commit
# on main, which differs from the PR head SHA, so the lookup joins through
# merge_commit_sha first. The verified tree is the ci-verified-tree commit
# status the successful pull_request Verify run recorded on the PR head
# (see verify.yml); the latest Verify run must be that successful run.
# Any unknown state, a differing tree, or a missing proof is fail-closed
# (run). This replaces the old head-SHA-only skip, which let consecutive
# merges slip through unverified when a later merge changed the tree.
if [ "$CI_EVENT" = "push" ]; then
    if [ -n "${GH_TOKEN:-}" ] && [ -n "${GITHUB_REPOSITORY:-}" ]; then
        prs=$(gh api "repos/${GITHUB_REPOSITORY}/pulls?state=closed&sort=updated&direction=desc&per_page=30" 2>/dev/null || echo '')
        pr_head=$(printf '%s' "$prs" | jq -r --arg sha "$CI_HEAD_SHA" '.[] | select(.merge_commit_sha == $sha) | .head.sha' 2>/dev/null | head -1 || echo '')
        if [ -n "$pr_head" ]; then
            runs=$(gh api "repos/${GITHUB_REPOSITORY}/actions/runs?head_sha=${pr_head}&event=pull_request&status=completed&per_page=20" 2>/dev/null || echo '')
            latest_conclusion=$(printf '%s' "$runs" | jq -r '(.workflow_runs // []) | map(select(.name == "Verify")) | sort_by(.created_at) | reverse | .[0].conclusion // empty' 2>/dev/null | head -1 || echo '')
            if [ "$latest_conclusion" = "success" ]; then
                statuses=$(gh api "repos/${GITHUB_REPOSITORY}/commits/${pr_head}/statuses?per_page=100" 2>/dev/null || echo '')
                verified_tree=$(printf '%s' "$statuses" | jq -r 'sort_by(.created_at) | reverse | .[] | select(.context == "ci-verified-tree") | .description' 2>/dev/null | head -1 || echo '')
                if [ -n "$current_tree" ] && [ -n "$verified_tree" ] && [ "$current_tree" = "$verified_tree" ]; then
                    # Skipped push: seed main only when this merge changed
                    # a Lean cache input. Unknown diff is fail-closed as
                    # seed=true (one extra build) rather than a stale main.
                    if touch_out=$(touch_lean_input); then
                        if [ -n "$touch_out" ]; then seed=true; else seed=false; fi
                    else
                        seed=true
                    fi
                    emit full false true pull_request_tree_verified "$seed"
                    exit 0
                fi
                echo 'ci-scope: merged tree differs from the verified tree (or proof is missing); running full CI' >&2
            fi
        fi
    else
        echo 'ci-scope: no token for the pull_request proof lookup; running full CI' >&2
    fi
fi

# Fail-closed scope classification on base..head.
fail() { emit full true false "$1"; exit 0; }

case "$CI_BASE_SHA" in
    ''|*/*) fail missing_or_invalid_revision ;;
esac
case "$CI_HEAD_SHA" in
    ''|*/*) fail missing_or_invalid_revision ;;
esac
case "$CI_BASE_SHA" in
    *[!0-9a-fA-F]*) fail missing_or_invalid_revision ;;
    0000000000000000000000000000000000000000) fail initial_or_zero_revision ;;
esac
case "$CI_HEAD_SHA" in
    *[!0-9a-fA-F]*) fail missing_or_invalid_revision ;;
    0000000000000000000000000000000000000000) fail initial_or_zero_revision ;;
esac
[ "$(git rev-parse --verify --quiet "${CI_BASE_SHA}^{commit}" >/dev/null && echo ok)" = ok ] || fail revision_unavailable
[ "$(git rev-parse --verify --quiet "${CI_HEAD_SHA}^{commit}" >/dev/null && echo ok)" = ok ] || fail revision_unavailable
git merge-base --is-ancestor "$CI_BASE_SHA" "$CI_HEAD_SHA" 2>/dev/null || fail base_not_ancestor

paths=$(git diff --name-only -z --find-renames --diff-filter=ACDMRT "${CI_BASE_SHA}..${CI_HEAD_SHA}" 2>/dev/null | tr '\0' '\n')
[ -n "$paths" ] || fail empty_change_set

docs_only=1
flag="$(mktemp)"
printf '%s\n' "$paths" | while IFS= read -r path; do
    case "$path" in
        AGENTS.md|README.md) ;;
        docs/*.md) ;;
        *)
            printf '0' > "$flag"
            break
            ;;
    esac
    # Executable surface: a path under fixtures/prompts/skills/specs/tests,
    # or a .spec/.test/.fixture payload, is never plain documentation.
    case "/$path/" in
        */fixtures/*|*/prompts/*|*/skills/*|*/specs/*|*/tests/*)
            printf '0' > "$flag"
            break
            ;;
    esac
    case "$path" in
        *.spec.md|*.spec.json|*.test.md|*.test.json|*.fixture.md|*.fixture.json)
            printf '0' > "$flag"
            break
            ;;
    esac
    # A document named by a non-Markdown source at HEAD gates full CI too
    # (e.g. docs/Company Vocabulary.yaml read by the Rust CLI).
    if git grep -q -F -e "$path" "$CI_HEAD_SHA" -- ':!*.md' 2>/dev/null; then
        printf '0' > "$flag"
        break
    fi
done
[ "$(cat "$flag" 2>/dev/null || echo '')" = 0 ] && docs_only=0
rm -f "$flag"

if [ "$docs_only" = 1 ]; then
    emit docs-only true false plain_docs_only
else
    emit full true false execution_or_contract_surface
fi
