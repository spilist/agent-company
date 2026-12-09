#!/bin/sh
# Usage: context-hook.sh [codex|claude]; the hook event arrives on standard input.
provider=${1:-codex}
root=$(CDPATH= cd -P "$(dirname "$0")/.." && pwd -P) || exit 2
cd "$root" || exit 2
target=$(readlink .tools/context-current 2>/dev/null || :)
case "$target" in
  context-generations/gen.*) name=${target#context-generations/} ;;
  *) name= ;;
esac
case "$name" in */*|*..*) name= ;; esac
generation=".tools/context-generations/$name"
if command -v sha256sum >/dev/null 2>&1; then
  hash_check() { sha256sum -c "$1" >/dev/null 2>&1; }
else
  hash_check() { shasum -a 256 -c "$1" >/dev/null 2>&1; }
fi
# The executable is hashed once per generation: a marker records the size, time and inode it and its
# manifest had when the hash last matched, and any difference hashes again.
binary_verified() {
  stamp=$(stat -c '%s %y %i' "$generation/ac-context" "$generation/binary.manifest" 2>/dev/null) ||
    stamp=$(stat -f '%z %m %i' "$generation/ac-context" "$generation/binary.manifest" 2>/dev/null) || stamp=
  [ -n "$stamp" ] && [ "$name $stamp" = "$(cat .tools/context-verified 2>/dev/null)" ] && return 0
  hash_check "$generation/binary.manifest" || return 1
  [ -z "$stamp" ] || printf '%s\n' "$name $stamp" > .tools/context-verified 2>/dev/null || :
}
if [ -z "$name" ] || [ ! -x "$generation/ac-context" ] || ! binary_verified; then
  printf '%s\n' '{"systemMessage":"Agent Company context hook is unavailable or its executable failed verification; this input may not be captured. Run make context-hook-build to restore it."}'
  exit 0
fi
if ! hash_check "$generation/source.manifest"; then
  if [ "$("$generation/ac-context" conversations context-hook-version 2>/dev/null || :)" != 3 ]; then
    printf '%s\n' '{"systemMessage":"The last verified context hook cannot report a stale build; input and recovery may be incomplete. Run make context-hook-build."}'
    exit 0
  fi
  if output=$(AC_CONTEXT_SOURCE_STALE=1 "$generation/ac-context" conversations context-hook "$provider" 2>/dev/null); then
    printf '%s\n' "$output"
  else
    printf '%s\n' '{"systemMessage":"The last verified context hook failed while sources have changed; this input may not be captured. Run make context-hook-build."}'
  fi
  exit 0
fi
# A failed hook must not block or discard the prompt: Claude Code discards a prompt whose hook exits 2.
"$generation/ac-context" conversations context-hook "$provider" && exit 0
printf '%s\n' '{"systemMessage":"Agent Company context hook failed; this input may not be captured."}'
exit 0
