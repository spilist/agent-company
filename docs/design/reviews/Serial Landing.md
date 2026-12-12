The [ac queue](../../Landing.md#automatic-queue-handoff) serializes integration before publication through confirmed installation.
An installation lock alone permits the next PR to finish review against an obsolete main.

## Evidence

A replay of the two parents of PR #285 with Git merge-tree produced the actual merged tree `84576e34`.
The same operation on `d4f32eac` and `922847d` found three conflicts.
A moved base alone cannot distinguish those outcomes.
The manual verifier correctly refuses an event for an older base.
At the original revision `86ada1f0`, [supervisor](../../../crates/ac-cli/src/workspace/landing/supervisor.rs) iterated every report at line 184.
The [generic provider](../../../crates/ac-cli/src/workspace/landing/github_provider.rs) could start its internal reviewer before publication at line 454, published the report unchanged and looked up workflow conclusions for that tip.
The [concurrent PR fixture](../../../crates/ac-cli/src/workspace/command_test/builtin_github_test.rs) at line 512 expressly expected concurrent PRs.
That contract remains available to other repositories.

| Surface | Missing observation | Check |
|---|---|---|
| Worker handoff | A worker PR already consumed the first review | Explicit queue launch instructions and one public handoff row with passing gate |
| Supervisor | Two in-flight PRs preceded one installation | Check the remote branch count and second parent pair across restart |
| Review | A new integration could inherit approval for the report | Ask for the integrated head even on interaction-only changes |
| Installer | A green push could describe the previous merge | Hold through the exact push, primary checkout, successful unit and installed revision |

The [server fixture](../../../crates/ac-cli/src/workspace/command_test/serial_queue.rs) uses Git, a local bare repository and two reports forked from the same base.
The GitHub double loses creation and merge replies.
After restarting the controller, a late blocker and then the old green push leave the hold intact without requesting repair.
The fixture supplies the matching push and checks both installations, the second integration's parents and the absence of a worker repair.
The older manual report stays out.
GitHub, systemd and build commands are doubles.
Live service qualification remains with main on first use.
An earlier fixture removed the evidence of a merge before installation, correctly leaving it unconfirmed.
A thirty-second polling interval also exceeded the fixture wait across multiple passes.
The supervisor now checks progress at five-second intervals or on workspace changes.
The first suite run exposed two fixture errors.
The test Git wrapper shadowed the upgrade fixture's common-directory response, so it now dispatches on the queue fixture environment.
The simulated unit ran the entire installer inside the launcher's two-second budget and the supervisor observed an unknown unit.
The double now starts the job in its own process group as the service manager does.
The test still requires the new runtime revision.

Running the first activation example in an ordinary Bash shell with a pending merge reached a simulated service restart.
The revised example runs its checks in a subshell.
In a disposable repository a pending merge, red hold, pending installation, dirty checkout, worker branch, different settings path or existing provider each returned failure with unchanged settings and no restart.
A space in either saved path also broke a second Bash shell after a simulated restart.
The block now rejects both paths before writing and the second shell loads the unchanged file.
In the clean case the block requested a restart and the second shell read both exact paths.

## Rule placement

| Rule | Owner | Boundary observation |
|---|---|---|
| Eligible handoff, first or active report, held attempt and repair | [Landing.lean](../../../crates/ac-cli/src/journal/spec/Landing.lean) | The supervisor reads report order and the gate table under the writer transaction |
| Second publication waits for the first install | [SerialLanding.tla](../../../crates/ac-cli/src/journal/spec/SerialLanding.tla) | The early-publication variant violates OneTurn |
| Integration identity and conflict | [Git adapter](../../../crates/ac-cli/src/workspace/landing/serial.rs) | Git supplies the merge result and exit status, object IDs and clean checkout |
| Publication and lost responses | [Publisher](../../../crates/ac-cli/src/workspace/landing/github_publish.rs) | The branch and creation marker use a digest of report and base, with a reproducible integration commit |
| Verify, review, approval, pictures and readback | [Manual landing](<Manual Landing.md>) and Landing.lean | The API and filesystem supply exact event, receipt, pixels, parents and tree |
| Installation through restart | [Installer](../../../crates/ac-cli/src/workspace/landing/installer.rs) | The detached unit rechecks the database fence and checkout and the supervisor reads the unit and runtime revision |

The controller is the sole authorized writer to main.
The GitHub merge request pins the head only.
A race with another writer can leave a merge on main that fails readback and requires reconciliation.
Still captures do not exercise interactions.
The worker must classify those effects and main must provide the grounds and decision.
