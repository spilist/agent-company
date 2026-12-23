Interactive CLI sessions on hosts are the default execution substrate for all members and delegated work; authorized noninteractive execution remains freely selectable when appropriate.
This draft translates the operator's December 6 correction into a migration boundary for the [operating coverage map](<../Operating Coverage.md>).
It is a proposal for review, not an installed adapter or authorization to retire any legacy writer.
The adapter side of this boundary, session discovery, readiness and input into panes, belongs to Overlord under the [delivery contract](<../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>); the required boundaries below remain what that integration must keep.

## Shared core and provider adapters

The company runtime must support Muse Code, OpenCode, Codex, Claude Code and future providers through provider adapters rather than making one provider the company model.
The shared core owns member and work identity, event occurrences, authority, routing generations, delivery state, uncertainty and evidence; adapters own provider-specific session and process discovery, readiness, input admission, lifecycle and receipt observations.
Host and tmux/SSH transport are distinct from provider behavior and must compose with adapters without assuming that every provider exposes the same native APIs.
Adapters declare supported capabilities and their evidence for the exact adapter and provider versions, execution mode, host and transport; material changes require requalification.
Unsupported or unverified combinations remain unavailable or pending with a visible reason, rather than silently selecting another provider, transport or execution mode.
Adapters report observations and effects but cannot grant authority, change routing or claim that the receiver read a message on its behalf.
The same occurrence has one fenced owner across modes; changing mode cannot implicitly replay an uncertain effect or create a second invocation.
Preserve provider-native behavior where it matters, and reuse common contracts and existing libraries across adapters.
Muse Code has only the bounded local observations below; its adapter and future providers are not qualified by this draft.

## Execution and triggers

An interactive member has an explicitly identified provider session on a host in a tmux pane, with its own authority, workspace assignment and durable work history.
Noninteractive execution has its own identity and need not have a tmux pane.
A trigger records an occurrence and delivers the relevant input to that existing session; it does not implicitly create a new model invocation on each tick.
An authorized actor may select noninteractive execution for appropriate work without a new approval requirement; it retains its own execution identity, authority, result and uncertainty.
The two modes can coexist, but neither implies the other has received or completed work.
Timers and watchers remain possible sources of events; their interval is not a session lifecycle or a reason to issue duplicate instructions.
An interactive session remains useful for direct human access over tmux and SSH as well as controller-originated input.
Creation, enrollment, human reconnection, provider exit, restart and identity reassignment are separate lifecycle boundaries and remain unqualified until observed.

## Existing boundaries

The inspected legacy source at `86d01ca05abb70f00c1029c936d405012d4d34e8` has different paths rather than one universal tick.
`seats/run.sh` has separate `codex exec`, `opencode run` and other carrier branches for an attempt; `bin/main-watch.sh` repeatedly collects distinct watcher events; `bin/side_wake.py` locates an interactive pane locally or through SSH and sends a notification after screen checks.
These observations concern source paths, not a complete audit of all installed triggers or their current authority.
Current ac delivery already submits a direct native turn to an enrolled local Codex provider and retains a durable batch and uncertainty; its client and server currently require Codex and must be generalized through a reviewed migration, its [contract](<../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) does not implement tmux transport or Claude delivery.
The [live CLI observations](<Live CLI Delivery Qualification.md>) establish separate local Codex and Claude interactive turns, and an SSH input arrival without an authenticated remote model response.
They do not establish installed ac delivery over SSH.

## Required boundaries

- Bind each input to a durable occurrence, enrolled member, provider identity and process, host, tmux server and pane incarnation, and current routing generation; check the binding at submission and leave mismatches pending.
- A captured screen is an observation, not exclusive ownership of the composer: human input, provider questions, process replacement and disconnection can race with paste and Enter.
  Specify provider-specific safe admission and serialization at the actual boundary, or leave input pending when these cannot be established.
  A partial paste or ambiguous submission is uncertain; do not blindly clear the draft or press Enter.
- Distinguish observed readiness, controller submission, provider acceptance, receiver read and useful result; tmux command success alone proves no model receipt.
- Preserve occupied drafts and interactive questions; a screen prompt alone does not prove an empty composer, and an active turn requires provider-specific handling.
- Preserve uncertain sends after lost SSH or controller responses; no elapsed-time retry may duplicate a possible submission.
- Fence routing changes and stale senders, and retain pending work across session or host unavailability without inventing completion.
- Keep the interactive session, noninteractive execution, event occurrence and work ownership separate; stopping a watcher must not silently cancel a provider turn.
- Prove and test the relevant state rules, then exercise real process, tmux and SSH boundaries including a real receiver's read and response.

## First migration candidate

Trace one existing comment trigger from its actual writer and durable state through one explicitly enrolled interactive receiver.
Record its installation, previous writer, target identity, pending and uncertain effects, and rollback before considering cutover.
Use a dedicated isolated receiver and test event first; validate both unattended delivery and ordinary human tmux access to the same session.
A local native Codex connector is existing evidence, not proof that the SSH or Claude path works.
Before cutover, specify an occurrence-level single-owner fence and a quiescence order for ingress and old in-flight senders; exercise a delayed old sender after new activation.
Retire the old trigger only after observed new ownership, reconciled outstanding effects and confirmed old-writer shutdown; rollback must not replay an uncertain occurrence.
If that ordering cannot be established, leave the old path active and the new one isolated.
Select the exact trigger and host from an installed-state audit before implementation.
The test must identify one event and receiver, demonstrate a substantive result in the same provider session and process, and show that a repeated tick does not invoke or submit it again.
Retain failure, disconnection and rollback observations with the old and new owners.

## Current adapter gap

The current workspace `Engine` type accepts only Codex and Claude, and the delivery store and client require Codex.
The existing native connector can therefore supply evidence for that one local combination, but it is not yet the shared multi-provider runtime described above.
The local `muse --help` identifies an interactive TUI, noninteractive `exec` and session interfaces; that help output does not establish their delivery, security or recovery behavior.
The inspected legacy runner also has an OpenCode execution branch, but that branch does not establish an interactive ac adapter.
Audit actual provider interfaces and versions before defining or implementing capability and lifecycle contracts.

## Direction review

Two independent contexts reviewed retrievable draft `4959bf429fc83f35576b7ffc0c9e5ff77e5cd064`.
The intent review blocked release to implementation because noninteractive execution was overconstrained and the first scenario and session lifecycle lacked concrete evidence.
The state review blocked release because composer races, target incarnation and old/new writer overlap lacked explicit safety boundaries.
The parent incorporated these findings in `73b4da50d18559d9799b8342535aa729f58bc732`; both reviewers passed the repaired direction for further audit, preserving their original blocks.

After the operator clarified the multi-provider requirement, the parent added provider adapters in `3e469a710b43714a4044601c71029be11c5c4bf6`.
Both independent contexts passed that direction for investigation only; they requested precise idle/busy semantics, adapter observation authority, versioned capability evidence and cross-mode occurrence fencing.
The parent incorporated those corrections in `c4e21c1` and this draft; none of these reviews approves an implementation, a live cutover or an unqualified provider combination.
The intent review did not audit provider internals or installed services; the state review did not audit SSH internals, provider internals or live installations.

## First local Muse observation

On December 6, Muse Code `1.4.25-R9361.1` ran in a separate local tmux server with an isolated temporary workspace and the deterministic echo provider.
A unique marker submitted to the empty composer appeared in both the user input and echo response, with the same pane process before and after.
The probe disabled shell and non-shell writes, disabled the session log, used an explicitly trusted empty test workspace, and stopped its own tmux server after the observation.
It did not call ac delivery, use SSH, exercise a real model, inspect concurrent human input or establish an adapter contract.
An initial isolated launch stopped at the workspace trust question and was terminated without accepting it; a second launch failed because its temporary output root conflicted with the workspace.
The successful attempt used a separate temporary root.

The binary's offline MSP schema describes `turn/start` with different dispositions for already-running turns, and `session/read` without loading or attaching.
Its `attach --stdio` help states that an absent host can be started, so it cannot be assumed to preserve an already-running session merely because attachment succeeds.
These are interface observations, not verified delivery, idempotency, process identity or recovery guarantees.

The [Muse peer-delivery candidate](<Muse Peer Delivery.md>) records the first real-model and terminal-boundary observations, their unanswered identity questions and the shared adapter requirements.
