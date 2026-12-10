This separate Overlord quota extension runs `muse usage --json` and reports both allowance windows, using Muse's observation time. Failed, malformed or incomplete observations report an error and no windows; they do not imply available credit. Overlord runs it only while collecting quotas. Review it before installing and enable it independently from the Muse agent observer.

The [worker contract](<../../crates/ac-cli/src/workspace/worker/Worker Contract.md>) describes the worker launcher and its current Muse limitation.

The account ID `muse:local` means the Muse profile visible to the Overlord daemon. Muse's usage response does not identify the account, so this ID does not verify an account or prove that a worker launched with a different environment uses the same login. The daemon and worker must use the same Muse profile. The local ID can collide with another host's local ID when quota accounts are shared between Overlords; it must not be treated as a global account identity.

Run `python3 -m unittest discover -s extensions/muse-quota` from the repository root.
