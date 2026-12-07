#!/bin/sh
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
if [ -z "$name" ] || [ ! -x "$generation/ac-context" ] || ! hash_check "$generation/binary.manifest"; then
  printf '%s\n' '{"systemMessage":"Agent Company context hook is unavailable or its executable failed verification; this input may not be captured. Run make context-hook-build to restore it."}'
  exit 0
fi
if ! hash_check "$generation/source.manifest"; then
  if [ "$("$generation/ac-context" conversations codex-hook-version 2>/dev/null || :)" != 2 ]; then
    printf '%s\n' '{"systemMessage":"The last verified context hook cannot report a stale build; input and recovery may be incomplete. Run make context-hook-build."}'
    exit 0
  fi
  if output=$(AC_CONTEXT_SOURCE_STALE=1 "$generation/ac-context" conversations codex-hook 2>/dev/null); then
    printf '%s\n' "$output"
  else
    printf '%s\n' '{"systemMessage":"The last verified context hook failed while sources have changed; this input may not be captured. Run make context-hook-build."}'
  fi
  exit 0
fi
exec "$generation/ac-context" conversations codex-hook
