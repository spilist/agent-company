---
profile: design
---

A new user on a new machine must set up the same per-machine values without hunting for where each one is written.
Without one file and one check, a tailnet change is a hunt through `workspace.env`, overlord, other machines' worker prompts and hand-written docs, and a drifted setting is silence.
The consumer is the commander adding a machine or changing the tailnet account; the constraint is that only per-machine inputs may be asked at first install, and no real account change or other machine's re-login may run during the work.

## Existing practice

The legacy runtime (`~/.cache/ceal-orchestration`, read only) keeps per-machine settings as exports inside its runner script (`seats/run.sh:24-42`), with no single settings file and no check; a config change there is an edit to that script.
ceal (`~/codes/ceal`) uses systemd `EnvironmentFile` (`systemd/ceal-demo-table-daily.service:15`, `artifact/ceal-provisioning-worker.service:9`); ac already does the same for its workspace (`deploy/agent-company-workspace.service:7` reads `~/.config/agent-company/workspace.env`).
This design takes the ceal pattern: one env file per machine, owned by `ac workspace init`, from which the rest is derived.

## Inventory

Every per-user/per-machine value this repository names, with each write site counted. Values live on machines and inside this repository; one place must hold each input.

| Value | Write sites |
|---|---|
| Tailnet (MagicDNS) suffix, e.g. `tailb7cd23.ts.net` | Defined in `docs/Install.md:14`; embedded in `ENDPOINT` at `docs/Install.md:15`, overlord serve URL at `docs/Install.md:69`, peer drop-in lines at `docs/Install.md:87,91,94`, `AC_ORIGIN` via `web/Workspace.md:196` and `AC_OVERLORD_PAGE` at `web/Workspace.md:248` |
| Commander Tailscale login | `docs/Install.md:61` (`OVERLORD_ALLOWED_LOGINS`), `docs/Install.md:64` (definition), `web/Workspace.md:202` (`AC_COMMANDER_LOGIN`), read at `crates/ac-cli/src/workspace/server.rs:83` |
| Workspace `ENDPOINT` per worker | `docs/Install.md:15` (definition), `docs/Install.md:223` (worker prompt template), each live slot's `.worker/prompt.txt`, `web/Workspace.md:66,73-75` |
| overlord peer address per machine | `docs/Install.md:87,91-94` drop-in text, written by hand on each machine |
| Machine → usable CLIs and account | `docs/Install.md:141-146`; line `docs/Install.md:150` says "Where this table lives for later machines is not decided; this page keeps it until a configuration file exists" |
| Workspace host env keys (`AC_STORE`, `AC_ASSETS`, `AC_BIND`, `AC_ORIGIN`) | Written by `ac workspace upgrade` (`crates/ac-cli/src/workspace/upgrade.rs`), default path in `Makefile:57`, read by `deploy/agent-company-workspace.service:7` |
| Watch endpoint env (`AC_WORKSPACE_ENDPOINT`) | `web/Workspace.md:179` watch env files `~/.config/agent-company/watch/NAME.env` |
| Workspace overlord address and machine names (`AC_OVERLORD`, `MACHINE`, `MAIN`) | Read at `crates/ac-cli/src/workspace/server.rs:91,127` and `web/Workspace.md:114` (`AC_OVERLORD`); machine names are the tailnet host names printed by `tailscale status --json` and spelled in `docs/Install.md:87,91-94` drop-in lines |

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| `ac workspace init` owns one `workspace.env` per machine: it asks only the per-machine inputs, derives the rest, and `--check` names each mismatch with its fix | One place to change, one place to ask, one check that speaks; overlord files and other machines are outside this repository, so it emits their exact apply text instead of editing them | The end picture S10 asks for a machine's settings file; the onboarding decision `55e02f5c` asks for an `ac init`-like command; the onboarding walk's "What `ac init` would do" (`docs/design/qualification/Onboarding Walk.md:93-104`) already described this command and said it was not built |
| A TOML settings file separate from `workspace.env` | Cleaner types, but a second file per machine and a second write site for the same inputs | `workspace.env` is already the one file the service reads; a second file recreates the drift this task removes |
| A general config framework with profiles and inheritance | Flexible for many settings, but no current need: the inputs are a fixed small list and each has one derive rule | The commander asked for one easy place for the named family, not a framework; a field table keeps extension to one row per field |

## Smaller alternative

Considered: a documentation-only change that lists every write site and leaves the change manual.
Dropped because a list cannot derive, check or ask; conditions 2 to 4 need a command that touches the file.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| One settings file per machine holds each per-machine input once; derived values are computed from it and never stored as inputs | Handwritten | File and environment I/O and the derivation table are outside any model; no decision, transition or selection rule is introduced | `workspace/settings.rs` unit tests over parse, derive and check; a process test that changes the tailnet value in a temporary file and observes consistent derived output |
| A missing or mismatched setting is reported with where it is written and the exact fix | Handwritten | The sources of truth (`tailscale status --json`, loopback overlord, the file itself) are outside the model | The same tests, including a missing file and a missing key |

## Recommendation

Build `ac workspace init` with a field table (one row per field, so a new setting is one row) that writes each machine's `workspace.env`, derives origin, endpoint, peer and allowed-login text from it, and checks it against `tailscale status --json` and the local overlord.
Applying a change to another machine stays manual by design: init emits the exact drop-in text and ENDPOINT line, and the commander applies them, because condition 4 forbids touching other machines.
`CLIS` and `ACCOUNT` are checked for presence only; whether the named CLI is installed and logged in is still the "Check the machine" block of `docs/Install.md`.
The assumption most likely to change it: if overlord learns to read ac's settings file, the emitted drop-in text goes away.
Original request: task `ws-work-easy-settings-20261211`, commander terminal quote 2026-12-11 on switching the tailnet account, end picture `3c5c0b99` S10, onboarding decision `55e02f5c`.

## Acceptance

In a temporary directory: changing only the tailnet value in the settings file changes every derived value consistently; deleting a key makes `--check` name the key, its file and the exact fix; `ac docs check --profile design docs/design` passes.
