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
  find crates/*/src crates/*/Cargo.toml -type f \( -name '*.rs' -o -name '*.sql' -o -name Cargo.toml \) -print0 > "$generation/paths"
  LC_ALL=C sort -z "$generation/paths" > "$generation/sorted-paths"
  xargs -0 "$@" < "$generation/sorted-paths"
  "$@" vendor/overlord/src/file_state/input_box/row.rs .codex/context-hook.sh .codex/pending-hook.sh .codex/build-context-hook.sh Makefile Cargo.toml Cargo.lock rust-toolchain.toml
}
hash_sources "$@" > "$generation/before"
# Each change to dependencies or features leaves another copy of the crate's build output; drop
# them all once the build directory passes six gibibytes, at the cost of one fuller rebuild.
if [ -d target ] && [ "$(du -sm target | cut -f1)" -gt 6144 ]; then cargo clean -p ac-cli >/dev/null 2>&1 || :; fi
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
python3 -c 'import os, sys; os.replace(sys.argv[1], sys.argv[2])' "$tmp" .tools/context-current
# In-flight hooks finish within seconds, and sessions cite a generation's path in recovery text.
# Keep the three newest generations; an older one becomes a link to the selected one, so a cited
# path still runs, and all but the thirty newest links are removed.
ls -1dt .tools/context-generations/gen.* | while IFS= read -r old; do
  [ -L "$old" ] && { links=$((${links:-0} + 1)); [ "$links" -le 30 ] || rm "$old"; continue; }
  kept=$((${kept:-0} + 1))
  [ "$kept" -le 3 ] && continue
  chmod -R u+w "$old" && rm -r "$old" && ln -s ../context-current "$old" || echo "Old hook generation $old was not removed." >&2
done
