#!/bin/sh
set -eu
store=${AC_STORE:-"$HOME/.local/share/agent-company"}
test -f "$store/journal.sqlite3"
mkdir -p "$store/runtime"
pending="$store/runtime/upgrade-pending"
rev=$(git rev-parse HEAD)
date -u "+%Y-%m-%dT%H:%M:%SZ $rev" > "$pending.new"
mv "$pending.new" "$pending"
export AC_INSTALL_REVISION="$rev"
exec cargo xtask upgrade
