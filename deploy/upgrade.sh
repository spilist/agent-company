#!/bin/sh
# Installs the checked-out revision on this host's workspace: build, stop the running units, back
# up what an upgrade can change, switch the release, start the units again and remove what the
# new state makes useless. Run from a clean checkout.
set -eu
store=${AC_STORE:-$HOME/.local/share/agent-company}
settings=${AC_SETTINGS:-$HOME/.config/agent-company/workspace.env}
runtime=$store/runtime
[ -z "$(git status --porcelain)" ] || { echo 'Commit or discard changes before installing.' >&2; exit 1; }
[ -f "$settings" ] || { echo "No workspace settings at $settings." >&2; exit 1; }
revision=$(git rev-parse HEAD)
cargo build --release --locked -p ac-cli
make workspace-view
release=$runtime/releases/$revision
if [ ! -x "$release/ac" ]; then
  staging=$runtime/releases/.staging-$$
  rm -rf "$staging"
  mkdir -p "$staging"
  cp target/release/ac "$staging/ac"
  cp -r web/dist/workspace "$staging/workspace"
  printf '%s\n' "$revision" > "$staging/revision"
  mv -T "$staging" "$release"
fi
previous=$(readlink "$runtime/current" 2>/dev/null || :)
units=$(systemctl --user list-units --plain --no-legend --state=active 'agent-company-*' | awk '{print $1}')
# shellcheck disable=SC2086
[ -z "$units" ] || systemctl --user stop $units
# The backup holds everything a new build can rewrite. Evidence and source snapshots are written
# once and never changed, and releases and earlier backups are not state.
backup=$store/backups/$(date -u +%Y%m%dT%H%M%SZ)-before-$(printf '%.12s' "$revision")
mkdir -p "$backup/store"
for entry in "$store"/* "$store"/.[!.]*; do
  [ -e "$entry" ] || continue
  case ${entry##*/} in backups|runtime|evidence|sources) ;; *) cp -a "$entry" "$backup/store/" ;; esac
done
printf '%s\n' "$previous" > "$backup/previous-release"
cp "$settings" "$backup/workspace.env"
grep -v '^AC_ASSETS=' "$settings" > "$settings.new"
printf 'AC_ASSETS=%s\n' "$release/workspace" >> "$settings.new"
mv "$settings.new" "$settings"
ln -sfn "$release" "$runtime/current.new"
mv -T "$runtime/current.new" "$runtime/current"
# shellcheck disable=SC2086
[ -z "$units" ] || systemctl --user start $units
# A connector that starts before the controller listens exits and is restarted by its unit, so
# allow that one cycle before judging.
waited=0
while :; do
  failed=
  for unit in $units; do
    systemctl --user is-active --quiet "$unit" || failed="$failed $unit"
  done
  [ -n "$failed" ] && [ "$waited" -lt 30 ] || break
  sleep 2
  waited=$((waited + 2))
done
if [ -n "$failed" ]; then
  echo "Not running after the upgrade:$failed. The backup is $backup and the previous release is $previous." >&2
  exit 1
fi
# Keep the new release and the one it replaced, and the three newest backups made here.
for old in "$runtime"/releases/*; do
  [ "$old" = "$release" ] || [ "$old" = "$previous" ] || rm -rf "$old"
done
find "$store/backups" -mindepth 1 -maxdepth 1 -type d -name '[0-9]*T[0-9]*Z-before-*' | sort -r | tail -n +4 | while IFS= read -r old; do rm -rf "$old"; done
echo "Installed $revision; backup at $backup."
