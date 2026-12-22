#!/bin/sh
set -eu
store=${AC_STORE:-"$HOME/.local/share/agent-company"}
test -f "$store/journal.sqlite3"
mkdir -p "$store/runtime"
# One upgrade at a time, manual or a queue rerun: a second one stops before it rewrites the
# pending marker. flock holds the lock for the whole run and keeps it from the children.
if [ -z "${AC_UPGRADE_LOCKED:-}" ] && command -v flock >/dev/null 2>&1; then
  status=0
  AC_UPGRADE_LOCKED=1 flock -n -o -E 75 "$store/runtime/upgrade.lock" /bin/sh "$0" || status=$?
  if [ "$status" -eq 75 ]; then
    echo "Another upgrade is running; wait for it to finish before retrying" >&2
  fi
  exit "$status"
fi
pending="$store/runtime/upgrade-pending"
rev=$(git rev-parse HEAD)
date -u "+%Y-%m-%dT%H:%M:%SZ $rev" > "$pending.new"
mv "$pending.new" "$pending"
export AC_INSTALL_REVISION="$rev"
exec cargo xtask upgrade
