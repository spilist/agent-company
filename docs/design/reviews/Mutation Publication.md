[Daily mutation checking](<../Mutation Checking.md>) requires a fresh board reading for each completed run, including a finding that fails the service.

## Failure and detection

At `932b8933`, calling the reporter with empty enumeration and `--observe` raised `TypeError: observe_request() missing 1 required positional argument: 'date'`.
The caller at `mutation.py:597` missed the parameter added at line 449.
Even supplying two dates returned the same key at line 500, so changing the caller alone would still reuse a request identity.
The service at lines 11–12 applied a shared filename after any runner exit and accepted status 1.
A transient user oneshot with that same `SuccessExitStatus` and `exit 1` reported success.
The service and `Makefile:236` also invoked the mutator in the caller’s checkout, where `mutation.py:421` writes before running Cargo.
Restoration cannot protect a reader during that interval.

| Surface | Gap | Smallest check |
|---|---|---|
| Per-change verification, `Makefile:238` | Daily command intentionally excluded | Probe the actual report caller separately with two different outcomes |
| Service, `deploy/agent-company-mutation.service:11` | Runner success and successful publication were conflated | Require a failed unit and a visible finding together |
| Manual and scheduled callers | Neither verified the working directory | Observe the active mutation in a claimed tree and inspect the caller’s checkout |

Both callers now share the launcher.
Manual runs end before workspace apply.
The separate audit is a manual diagnostic for test attribution and remains outside the timer.

## Qualification

The probe ran in slot scratch with a temporary HOME and a PATH containing only a fixture bin directory, `/usr/bin` and `/bin`.
It used a one-rule Git fixture, stub case lists and Cargo outcomes, real slot claims, the Python launcher and runner, and a disposable loopback workspace with one registered reporter.
Transient user oneshots exercised the launcher under flock.

- An unregistered survivor named `journal::provider_kind:bool` appeared in `ac workspace look` and systemd reported status 1.
- A second run within the same second used a different key and exited 0. The same workspace showed three healthy readings and removed the survivor.
- A build error marked the report for attention. Removing a spec then failed before publication and left the previous request and board timestamps unchanged.
- Failed apply and simulated release failure both returned nonzero. Manual success left the board unchanged.
- The fixture observed the mutant only in the claimed tree, found a clean source checkout and confirmed release after every run.

These probes cover publication and process behavior.
They do not establish a full daily run on the installed timer or the completeness of the test audit.

## Runtime replacement

At `e8a8bc58`, the service started through `current`, but `mutation/daily.rs:62` saved the resolved executable for later commands.
The [upgrader](../../../crates/ac-cli/src/workspace/upgrade.rs) switches the link and keeps the previous release (lines 248 and 294), so a second upgrade can remove that executable.
The [launcher](../../../crates/ac-cli/src/mutation/daily.rs) needs a callable path at both apply and release (lines 40 and 91).
The earlier publication probe kept the executable in place.
The smallest additional check was to retire it after claim and inspect both child calls.
The manual Cargo launcher uses a checkout build outside release cleanup, and the timer only starts the service.

An isolated probe used the unit’s expanded arguments, compiled daily launcher and generated outcome functions with Cargo, slot and workspace doubles.
Each case had a temporary HOME in slot scratch and PATH limited to the fixture directory, `/usr/bin` and `/bin`.
After two link switches and removal of the starting executable, both files survived but neither child ran and the launcher returned `No such file or directory`.
With the service passing `--ac`, the latest release received one fresh request and one discard of the claimed token.
A switch between apply and release selected the newer executable for release.
Without a switch both calls stayed on the original version.

A failed runner with a fresh finding still published once.
A stale request and a failed formal build each skipped publication.
Each case attempted one release with the original token, including when apply failed.
Every failure, including a failed release, returned nonzero.
These observations cover command dispatch with compatible doubles and exclude live upgrades and board delivery.
