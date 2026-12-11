#!/bin/sh
# Delete superseded Actions caches so usage stays below the 10GB quota.
# Safe by ordering, not by age: a restore resolves its key then its
# restore-key prefix to the most recent matching entry, so keeping the
# newest entries per prefix is enough and every older entry is surplus
# for any future run. In-flight runs are therefore not harmed by deleting
# older entries. Open pull requests keep their caches (their run may
# restore them again); closed pull-request caches are never needed again.
#
# Keeps:
#   refs/heads/main lean-*           newest 2 by created_at
#   refs/heads/main verify-*         newest 1 by created_at
#   refs/pull/N/merge (open PR)      all
# Deletes everything else in those groups, logging id/key/ref/bytes.
# Requires actions: write (cache delete). Never widens verify.yml's
# contents: read; this runs only in prune.yml.
set -eu

GH_REPO="${GITHUB_REPOSITORY:-spilist/agent-company}"
GH_TOKEN="${GH_TOKEN:-${GITHUB_TOKEN:-}}"
if [ -z "$GH_TOKEN" ]; then
    echo 'prune-caches: missing token' >&2
    exit 1
fi

usage() {
    gh api "repos/${GH_REPO}/actions/cache/usage" --jq '.active_caches_size_in_bytes, .active_caches_count' 2>/dev/null | tr '\n' ' ' || true
}

printf 'usage before: %s\n' "$(usage)"
printf 'cache count before: %s\n' "$(gh api "repos/${GH_REPO}/actions/caches?per_page=100" --jq '.total_count' 2>/dev/null || echo '?')"

# Collect caches once. per_page=100 covers the current inventory; paginate
# if it ever grows past one page.
caches_json=$(gh api "repos/${GH_REPO}/actions/caches?per_page=100" 2>/dev/null)
total=$(printf '%s' "$caches_json" | jq -r '.total_count // 0')
page=1
while [ "$total" -gt 100 ] && [ "$page" -le 10 ]; do
    page=$((page + 1))
    more=$(gh api "repos/${GH_REPO}/actions/caches?per_page=100&page=${page}" 2>/dev/null || printf '%s' '{"actions_caches":[]}')
    caches_json=$(printf '%s' "$caches_json" | jq --argjson more "$(printf '%s' "$more" | jq -c '.actions_caches // []' 2>/dev/null || printf '%s' '[]')" '.actions_caches += $more')
done

pr_state() {
    # arg: PR number; prints open|closed|unknown
    gh api "repos/${GH_REPO}/pulls/$1" --jq '.state' 2>/dev/null || echo unknown
}

# Deletable main entries for one prefix: sorted newest first, skipping
# the newest $keep. Output lines are "id key ref size created_at".
deletable_main() {
    prefix="$1"; keep="$2"
    printf '%s' "$caches_json" | jq -r --arg p "$prefix" --argjson k "$keep" '
        .actions_caches
        | map(select(.ref == "refs/heads/main" and (.key | startswith($p))))
        | sort_by(.created_at) | reverse
        | .[$k:] | .[] | "\(.id) \(.key) \(.ref) \(.size_in_bytes) \(.created_at)"
    ' 2>/dev/null || true
}

# refs/pull/* entries: delete when the PR is closed.
printf '%s' "$caches_json" | jq -r '.actions_caches[] | select(.ref | startswith("refs/pull/")) | "\(.id) \(.key) \(.ref) \(.size_in_bytes) \(.created_at)"' 2>/dev/null | while IFS=' ' read -r cid ckey cref csize ccreated; do
    prnum=$(printf '%s' "$cref" | sed 's#^refs/pull/\([0-9][0-9]*\)/merge$#\1#')
    if [ "$prnum" = "$cref" ]; then
        echo "keep ${cid} ${cref}: unparseable pull ref"
        continue
    fi
    state=$(pr_state "$prnum")
    if [ "$state" = "closed" ]; then
        echo "delete ${cid} ${ckey} ${cref} ${csize} (pr ${prnum} closed)"
        gh api -X DELETE "repos/${GH_REPO}/actions/caches/${cid}" >/dev/null 2>&1 && printf 'deleted %s\n' "$cid" || echo "failed to delete ${cid}" >&2
    else
        echo "keep ${cid} ${ckey} ${cref} (${state})"
    fi
done

# Superseded main entries (temp file keeps the loop in this shell).
tmp=$(mktemp)
{
    deletable_main 'lean-' 2
    deletable_main 'verify-' 1
} > "$tmp"
while IFS=' ' read -r cid ckey cref csize ccreated; do
    [ -n "$cid" ] || continue
    echo "delete ${cid} ${ckey} ${cref} ${csize} (superseded)"
    gh api -X DELETE "repos/${GH_REPO}/actions/caches/${cid}" >/dev/null 2>&1 && printf 'deleted %s\n' "$cid" || echo "failed to delete ${cid}" >&2
done < "$tmp"
rm -f "$tmp"

printf 'usage after: %s\n' "$(usage)"
printf 'cache count after: %s\n' "$(gh api "repos/${GH_REPO}/actions/caches?per_page=100" --jq '.total_count' 2>/dev/null || echo '?')"
printf 'prune done\n'
