#!/bin/sh
set -eu
mkdir -p .tools/context-generations
exec 9>.tools/context-build.lock
flock -x 9
if command -v sha256sum >/dev/null 2>&1; then
  set -- sha256sum
else
  set -- shasum -a 256
fi
current=$(readlink .tools/context-current 2>/dev/null || :)
case "$current" in
  context-generations/gen.*) current_name=${current#context-generations/} ;;
  *) current_name= ;;
esac
case "$current_name" in */*|*..*) current_name= ;; esac
if [ -n "$current_name" ] && [ -x ".tools/$current/ac-context" ] && "$@" -c ".tools/$current/source.manifest" >/dev/null 2>&1 && "$@" -c ".tools/$current/binary.manifest" >/dev/null 2>&1; then
  exit 0
fi
generation=$(mktemp -d .tools/context-generations/gen.XXXXXXXX)
hash_sources() {
  find crates/ac-cli/src -type f \( -name '*.rs' -o -name '*.sql' \) -print0 > "$generation/paths"
  LC_ALL=C sort -z "$generation/paths" > "$generation/sorted-paths"
  xargs -0 "$@" < "$generation/sorted-paths"
  "$@" .codex/context-hook.sh .codex/build-context-hook.sh Makefile Cargo.toml Cargo.lock rust-toolchain.toml crates/ac-cli/Cargo.toml
}
hash_sources "$@" > "$generation/before"
cargo build --locked --bin ac
cp target/debug/ac "$generation/ac-context"
if command -v strip >/dev/null 2>&1; then strip "$generation/ac-context"; fi
hash_sources "$@" > "$generation/after"
cmp -s "$generation/before" "$generation/after" || { echo 'Hook sources changed during build; retry make context-hook-build.' >&2; exit 1; }
cat "$generation/after" > "$generation/source.manifest"
"$@" "$generation/ac-context" > "$generation/binary.manifest"
chmod 0555 "$generation/ac-context"
chmod 0444 "$generation/source.manifest" "$generation/binary.manifest"
chmod 0555 "$generation"
tmp=".tools/.context-current-$$"
ln -s "context-generations/${generation##*/}" "$tmp"
mv -Tf "$tmp" .tools/context-current
# In-flight hooks finish within seconds and sessions cite a generation in recovery text for a while;
# week-old generations other than the selected one and its predecessor serve neither.
find .tools/context-generations -mindepth 1 -maxdepth 1 -type d -name 'gen.*' -mtime +7 ! -name "${generation##*/}" ! -name "${current_name:-.}" -exec chmod -R u+w {} + -exec rm -r {} + || echo 'Old hook generations were not removed.' >&2
