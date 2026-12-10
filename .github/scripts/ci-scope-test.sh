#!/bin/sh
# Self-test for .github/scripts/ci-scope.sh (POSIX sh, no network).
# Mocks `gh` to replay the efaaf3f consecutive-merge incident:
# two pull requests touched the same generated files, each pull_request
# run verified the merge it saw, and the old head-SHA-only skip then let
# the later merged tree through unverified. The tree-aware skip must run
# when the merged tree differs from the verified tree and skip only when
# they are the same.
set -eu

ROOT=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT INT TERM

# --- mock gh ---
MOCKBIN="$TMP/bin"
mkdir -p "$MOCKBIN"
cat > "$MOCKBIN/gh" <<'MOCK'
#!/bin/sh
case "$2" in
  *"/pulls?"*)
    printf '[{"merge_commit_sha":"%s","head":{"sha":"%s"}}]' "$MOCK_MERGE_SHA" "$MOCK_PR_HEAD"
    ;;
  *"/actions/runs?"*)
    if [ -n "${MOCK_RUNS_JSON:-}" ]; then
      printf '%s' "$MOCK_RUNS_JSON"
    elif [ -n "${MOCK_RUN_CONCLUSION:-}" ]; then
      printf '{"workflow_runs":[{"name":"Verify","conclusion":"%s","created_at":"2026-12-11T00:00:00Z","id":123}]}' "$MOCK_RUN_CONCLUSION"
    else
      printf '{"workflow_runs":[]}'
    fi
    ;;
  *"/statuses"*)
    if [ -n "${MOCK_VERIFIED_TREE:-}" ]; then
      printf '[{"context":"ci-verified-tree","description":"%s","created_at":"2026-12-11T00:00:00Z"}]' "$MOCK_VERIFIED_TREE"
    else
      printf '[]'
    fi
    ;;
  *)
    printf ''
    ;;
esac
MOCK
chmod +x "$MOCKBIN/gh"

# --- git fixture: base with code, then a code head and a docs head ---
REPO_GIT="$TMP/repo"
mkdir -p "$REPO_GIT/src"
git init -q "$REPO_GIT"
git -C "$REPO_GIT" config user.email test@example.com
git -C "$REPO_GIT" config user.name test
git -C "$REPO_GIT" config commit.gpgsign false
printf 'int main(void){return 0;}\n' > "$REPO_GIT/src/code.rs"
git -C "$REPO_GIT" add .
git -C "$REPO_GIT" commit -q -m base
BASE_SHA=$(git -C "$REPO_GIT" rev-parse HEAD)
printf 'int main(void){return 1;}\n' > "$REPO_GIT/src/code.rs"
git -C "$REPO_GIT" add .
git -C "$REPO_GIT" commit -q -m code
CODE_HEAD=$(git -C "$REPO_GIT" rev-parse HEAD)
git -C "$REPO_GIT" checkout -q "$BASE_SHA"
mkdir -p "$REPO_GIT/docs"
printf '# Only\n' > "$REPO_GIT/docs/only.md"
git -C "$REPO_GIT" add .
git -C "$REPO_GIT" commit -q -m docs
DOCS_HEAD=$(git -C "$REPO_GIT" rev-parse HEAD)

OUT="$TMP/out"

run_scope() {
  # args: event draft base head tree
  event="$1"; draft="$2"; base="$3"; head="$4"; tree="$5"
  : > "$OUT"
  (cd "$REPO_GIT" && \
    PATH="$MOCKBIN:$PATH" \
    CI_EVENT="$event" CI_DRAFT="$draft" CI_BASE_SHA="$base" CI_HEAD_SHA="$head" \
    GITHUB_REPOSITORY="owner/repo" GITHUB_OUTPUT="$OUT" \
    GH_TOKEN=test MOCK_MERGE_SHA="${MOCK_MERGE_SHA:-}" MOCK_PR_HEAD="${MOCK_PR_HEAD:-}" \
    MOCK_RUN_CONCLUSION="${MOCK_RUN_CONCLUSION:-}" MOCK_RUNS_JSON="${MOCK_RUNS_JSON:-}" \
    MOCK_VERIFIED_TREE="${MOCK_VERIFIED_TREE:-}" \
    CI_CURRENT_TREE="$tree" sh "$ROOT/.github/scripts/ci-scope.sh" >"$TMP/stdout" 2>"$TMP/stderr") || true
}

check() {
  name="$1"; want="$2"
  if grep -q "^$want\$" "$OUT"; then
    printf 'ok %s\n' "$name"
  else
    echo "FAIL $name: wanted '$want'" >&2
    echo '--- GITHUB_OUTPUT ---' >&2
    cat "$OUT" >&2
    echo '--- stdout ---' >&2
    cat "$TMP/stdout" >&2
    echo '--- stderr ---' >&2
    cat "$TMP/stderr" >&2
    exit 1
  fi
}

# 1. draft pull requests run nothing
MOCK_MERGE_SHA=''; MOCK_PR_HEAD=''; MOCK_RUN_CONCLUSION=''; MOCK_RUNS_JSON=''; MOCK_VERIFIED_TREE=''
run_scope pull_request true "$BASE_SHA" "$CODE_HEAD" tree-draft
check draft_pull_request run=false

# 2. code pull request runs full and advertises its tree
run_scope pull_request false "$BASE_SHA" "$CODE_HEAD" tree-pr-code
check pr_code_runs run=true
check pr_code_profile profile=full
check pr_code_tree tree=tree-pr-code

# 3. docs-only pull request runs docs only
run_scope pull_request false "$BASE_SHA" "$DOCS_HEAD" tree-pr-docs
check pr_docs_runs run=true
check pr_docs_profile profile=docs-only

# 4. push with the same tree as verified skips (no duplicate run)
MOCK_MERGE_SHA="$CODE_HEAD"; MOCK_PR_HEAD="$CODE_HEAD"
MOCK_RUN_CONCLUSION=success; MOCK_RUNS_JSON=''
MOCK_VERIFIED_TREE=same-tree-hash
run_scope push false "$BASE_SHA" "$CODE_HEAD" same-tree-hash
check push_same_tree_run run=false
check push_same_tree_skip skip=true
grep -q '^reason=pull_request_tree_verified$' "$OUT" && printf 'ok push_same_tree_reason\n' || { echo "FAIL push_same_tree_reason" >&2; cat "$OUT" >&2; exit 1; }

# 5. push with a differing tree runs (efaaf3f consecutive-merge replay:
# the second merge changed workspace/board/generated.rs and wiki/generated.rs
# after the pull_request run saw its tree, so the push must not skip)
MOCK_VERIFIED_TREE=stale-merge-tree
run_scope push false "$BASE_SHA" "$CODE_HEAD" fresh-merge-tree
check push_differing_tree_run run=true
check push_differing_tree_skip skip=false

# 6. push without a verified-tree proof runs (fail-closed)
MOCK_VERIFIED_TREE=''
run_scope push false "$BASE_SHA" "$CODE_HEAD" fresh-merge-tree
check push_missing_proof_run run=true

# 7. push whose latest Verify run failed runs, even if an older run passed
# (old code skipped on any success; the tree must come from the latest run)
MOCK_RUNS_JSON='{"workflow_runs":[{"name":"Verify","conclusion":"success","created_at":"2026-12-11T00:00:00Z","id":1},{"name":"Verify","conclusion":"failure","created_at":"2026-12-11T01:00:00Z","id":2}]}'
MOCK_VERIFIED_TREE=same-tree-hash
run_scope push false "$BASE_SHA" "$CODE_HEAD" same-tree-hash
check push_latest_failed_run run=true
MOCK_RUNS_JSON=''

# 8. push with no pull_request runs at all runs (fail-closed)
MOCK_RUN_CONCLUSION=''; MOCK_VERIFIED_TREE=same-tree-hash
run_scope push false "$BASE_SHA" "$CODE_HEAD" same-tree-hash
check push_no_runs_run run=true

printf 'all ci-scope tests passed\n'
