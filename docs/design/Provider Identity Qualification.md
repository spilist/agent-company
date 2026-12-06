The installed workspace represents provider identity independently of its delivery support, while the first non-Codex registrations remain isolated test observations.
The [specification](<Provider Identity Registration.md>) and [implementation review](<reviews/Provider Identity Implementation.md>) distinguish identity, authority and runtime behavior.

## Observed result

Rust HTTP/process tests register `muse`, `opencode` and an unknown provider, read the records after restart and reject invalid identifiers or unauthorized registration.
Identical requests replay their original receipts; changed input with the same key rejects.
A registered unknown provider cannot poll the existing Codex connector or produce a delivery attempt.
Browser checks show a registered long provider kind and its session identity in the Company and connection panel, including narrow viewport overflow checks.
These are isolated fixture observations, not evidence that an installed Muse or OpenCode adapter exists.

Muse Code `1.4.25-R9361.1` separately responded through an isolated tmux session with the deterministic echo provider, retaining its pane and process identity.
That probe does not establish a real model response, ac delivery, SSH or safe composer serialization.

## Controlled installation

Release `17c2e088fa564d8acc016b488189f1c037ebcdee` was installed after the [hosted verification](https://github.com/spilist/agent-company/actions/runs/47633948661) succeeded on that revision.
Its schema-6-to-7 migration preserves existing session and request records; an isolated copy retained all four existing session rows and 139 existing request rows byte-for-byte while adding one new row to each table.
The installed migration compared all database table cells and selected operational files before and immediately after startup; both existing registered providers were observed idle with empty queues before and afterward.
The stopped-writer backup retains databases, configuration, session and view records and a checksum-verified supplemental archive with explicit exclusions for live sockets, locks and the in-progress evidence directory.
This is not a proof of an atomic snapshot against unrelated writers or of reconciliation after subsequent work.

The earlier installed binary rejects schema 7 for controller startup, workspace and journal snapshots and transactional writes, but its standalone key command does not enforce the schema gate.
Do not run old standalone tools on the upgraded store.
A separate prior backup was read successfully with the old binary; restoring it over later work without preservation and reconciliation is not qualified.

Installed HTTPS browser readback shows existing Codex member identities, the original user post and Main reply, and the original report downloaded with matching bytes on desktop and Pixel 7 mobile emulation.
The mobile identity and full reply were separately scrolled into the viewport and checked against actual bounds; an earlier screenshot and weaker visibility check are retained.
The user comment was delivered and answered before installation; the post-install observation does not establish a fresh delivery.
Physical mobile, sustained operation, user acceptance and real non-Codex delivery remain unqualified.

## Evidence

The retained evidence root is `/home/hwidong/.local/share/agent-company/evidence/provider-runtime-20261206`.
The frozen 20-artifact `installed-manifest.json` has SHA-256 `68972381b00c6e2066e6f71aa9b1fdb9c3efda213ba4f3ac7ff46bce2159075f`.
The separate viewport-correction manifest has SHA-256 `ce2c3ed24549a83484d3fdaa55cb939fbcddcd7d806709459d7f7387337f9cc4`, preserving rather than rewriting the earlier observation.
The state supplement binds the activation snapshot, backup manifest and three backup databases at SHA-256 `a0f0a08628293dbb30e9b283cbed200d6aac45ef1664e56456dfb94e3f4ff780`.
Technical review does not establish human acceptance or prove provider and transport behavior not exercised here.
