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
#   GH_TOKEN      actions:read token, for that lookup
#
# Outputs (appended to $GITHUB_OUTPUT when set, printed as JSON on stdout):
#   profile=full|docs-only
#   run=true|false      false skips every heavy job (draft PR, duplicate push)
#   skip=true|false     true when a green pull_request run already covers the SHA
set -eu

emit() {
    profile="$1"; run="$2"; skip="$3"; reason="$4"
    if [ -n "${GITHUB_OUTPUT:-}" ]; then
        printf 'profile=%s\nrun=%s\nskip=%s\nreason=%s\n' "$profile" "$run" "$skip" "$reason" >> "$GITHUB_OUTPUT"
    fi
    printf '{"profile": "%s", "run": %s, "skip": %s, "reason": "%s"}\n' "$profile" "$run" "$skip" "$reason"
}

CI_EVENT="${CI_EVENT:-}"
CI_DRAFT="${CI_DRAFT:-false}"
CI_BASE_SHA="${CI_BASE_SHA:-}"
CI_HEAD_SHA="${CI_HEAD_SHA:-}"

# Draft pull requests run nothing: nothing merges from a draft.
if [ "$CI_EVENT" = "pull_request" ] && [ "$CI_DRAFT" = "true" ]; then
    emit full false false draft_pull_request
    exit 0
fi

# A main push whose tree a green pull_request run already verified is not
# run twice. The push SHA is the merge commit on main, which differs from
# the PR head SHA, so the lookup joins through merge_commit_sha first.
# Any unknown state here is fail-closed (run).
if [ "$CI_EVENT" = "push" ]; then
    if [ -n "${GH_TOKEN:-}" ] && [ -n "${GITHUB_REPOSITORY:-}" ]; then
        prs=$(gh api "repos/${GITHUB_REPOSITORY}/pulls?state=closed&sort=updated&direction=desc&per_page=30" 2>/dev/null || echo '')
        pr_head=$(printf '%s' "$prs" | jq -r --arg sha "$CI_HEAD_SHA" '.[] | select(.merge_commit_sha == $sha) | .head.sha' 2>/dev/null | head -1 || echo '')
        if [ -n "$pr_head" ]; then
            runs=$(gh api "repos/${GITHUB_REPOSITORY}/actions/runs?head_sha=${pr_head}&event=pull_request&status=completed&per_page=20" 2>/dev/null || echo '')
            if [ -n "$runs" ]; then
                if printf '%s' "$runs" | jq -e '.workflow_runs[] | select(.conclusion == "success")' >/dev/null 2>&1; then
                    emit full false true pull_request_already_verified
                    exit 0
                fi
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
