#!/bin/sh
# Usage: pending-hook.sh AGENT; the hook event arrives on standard input.
# The controller writes one marker per provider session while the commander's input waits for it;
# without one that this event names, nothing else starts.
agent=$1
set -- "${XDG_RUNTIME_DIR:-/nonexistent}"/agent-company/pending/*
[ -e "$1" ] || exit 0
event=$(cat)
for marker do
  case "$event" in *"\"${marker##*/}\""*)
    printf '%s' "$event" | sh "${0%/*}/context-hook.sh" "$agent"
    exit 0 ;;
  esac
done
exit 0
