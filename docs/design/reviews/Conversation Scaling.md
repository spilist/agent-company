Two independent reviews blocked the initial [long-session](<../../../crates/ac-cli/src/conversations/Conversation Contract.md>) target (`2026-12-07-conversation-scaling-review.tar`), SHA-256 `8e24c97933edd5ce18ac28eab1f993001116a6907b36cd5986359ca679802400`.
The original verdicts remain blocks; neither review established live performance or production readiness.

| Finding | Disposition |
|---|---|
| The proposal lacked a first usable result for the actual 78 MiB Main source, a complete path for large messages and separate treatment of the existing whole-history mission path. | Act Before Ship: make the actual source and authenticated attestation the first isolated consumer result; require chunked exact reconstruction and measure each consumer separately. |
| Verified filesystem chunks could change between verification and controller commit; incomplete source tails and selected ancestor boundaries could be lost. | Act Before Ship: specify publication, durability, immutable ownership and revalidation; preserve entire snapshots, incomplete tails and exact boundaries, and test cross-boundary races. |
| Bumping the conversation schema version for an index would make older readers reject the archive. | Act Before Ship: add a backwards-compatible optional index without changing the version, and qualify old-reader compatibility and migration. |

Both reviewers passed the narrowed repair in the revised subject (`2026-12-07-conversation-scaling-v2.tar`), SHA-256 `5bd8324ccb65cc63b8bfa83f021d2f3490b8280bb8bbbca0577f2c1c455fb535`, for planning and the limited index change.
This does not qualify actual large-source processing, chunk immutability, controller contention, live migration or production activation.
An existing installed binary read conversation history from an isolated copy with the additional index; concurrent old-reader behavior and first-index creation cost remain unmeasured.

Both reviewers blocked the first large-source lease proposal (`2026-12-07-large-source-lease-review.tar`), SHA-256 `d991c64c1104a8891d25123b4a73a36e47015206d273b02c95f3c08a44362671`, on lease scope, replay ordering, credential continuity and progress under load.
The second proposal (`2026-12-07-large-source-lease-v2.tar`), SHA-256 `a232a2186c31b30ec8d4954e84895c22af810a4818eaac857ff33960795ce546`, remained blocked on lifecycle admission during restore, checkpoint continuity and total cross-source verification load.
Act Before Ship: preserve an admission barrier outside the replaced store, revalidate the exact immutable source across checkpoint interruptions, and budget host/store concurrency as well as per-source work.
Both reviewers passed those narrowly scoped repairs in the third proposal (`2026-12-07-large-source-lease-v3.tar`), SHA-256 `ccbb46980ecbae7fd19f6dcfe2d75b129849b96fb5ca7aee726debb77af84932`.
These passes concern the proposal, not an implemented lease, a safe credential rotation boundary, or live activation.

Two fresh implementation reviews blocked the initial cooperative-import lease prototype (`2026-12-08-archive-lease-review.tar.gz`, SHA-256 `f354787c15602c0a1ff9295293fdc20d36b56e02cce8b0e7557e8c40ae73380c`), uncompressed SHA-256 `079198f2f7a8ff2cde14051b9b7a55bac2f42d54930781a87e3b4394c32ed919`.
The prototype locked new digests but not previous source heads, changed simultaneous import and selection outcomes, relied on a writable shared parent, and restricted the importer to Linux; path-derived identities also did not unite bind-mounted aliases.
It checked contention only after reading the entire incoming snapshot.
Act Before Ship: preserve existing platform and filesystem behavior, define and test a common owner-controlled lease anchor and aliases, cover both old and new snapshots with ordered leases and head revalidation, and qualify replay and concurrent-import cost.
The prototype was removed from the importer; no live lease or large-source attestation was enabled.

Two fresh reviewers blocked the first streaming-import subject (`2026-12-08-import-stream-review.tar.gz`, SHA-256 `b1286203ef2edd3db85ed2d96fbb6a3e545d050b197e0ac2a654c309a37f7f7a`), uncompressed SHA-256 `277b9e34524abb161b16342315cacd16f12843a8863532ff8d62fd9f3473cc0e`.
The review found that a growing archive could keep a transaction open, exact replay added a redundant hash, interrupted reads were not retried, and the new file opener broke previously supported symlink replay.
Act Before Ship: cap reads at the initially observed length plus one, retain full byte equality without the extra replay hash, retry interrupted reads and preserve regular symlink-target compatibility with an import-boundary test.
Both reviewers passed those narrow repairs in the revised subject (`2026-12-08-import-stream-v2.tar.gz`, SHA-256 `cb878b5973745c5b6962cea643addd6c61c01623d5c85b8f74de513ba68df4a5`), uncompressed SHA-256 `2058451cbbcdd3b5de8871307409226e9498d4a57bdd9d823324bec13180737c`.
The test uses a synthetic growing reader; an actual append during import with another SQLite writer and arbitrary slow filesystem I/O remain unqualified.

Two fresh reviewers blocked the incoming-streaming proposal (`2026-12-08-staged-import-spec-review.tar.gz`, SHA-256 `454f4325c641eb48093b50ba340d354289a59f0741bbb39c31885cd4a0511e45`), uncompressed SHA-256 `24858cbfcbfe11a05b377ce6f3710646468b915efff2882d80de02974089a8a3`.
They identified source identity, a continuously growing input, committed-prefix coverage, staged-file identity, publication durability and recovery gaps, and the unbounded decoded-event memory that would remain.
The revised proposal (`2026-12-08-staged-import-spec-v2.tar.gz`, SHA-256 `c1c5238d2f0464296e35cb2b7bbf6fc21e27fe9c31f46e1e88a3723f2b98f97e`), uncompressed SHA-256 `02e6be3e44e874d10af1b78d34c5845882c460129379eaf0d24f4b4ac893e3f2`, addressed those details but both reviewers retained a block.
Act Before Ship: define an enforceable writer boundary for staged data and a bounded-resource procedure that can complete a valid ancestor set larger than the budget; restarting the same oversized batch does not establish progress.
The reviewers did not qualify implementation, integration or production activation; incoming-streaming remains a proposal.

The initial streaming-read review (`2026-12-07-source-stream-review.tar.gz`, SHA-256 `9ccc938e759904f12ddc7cf925cf5b76a2ee5fbbbd9d3022399508aaf303a5f5`), uncompressed SHA-256 `3a95ee6b5911a0bf45e91802fb330e56c08d84c1a145668e14d7b5293fbd1ea6`, lacked the archived-index dependencies required for review.
The expanded subject (`2026-12-07-source-stream-v2.tar.gz`, SHA-256 `26f642e49a250658856d516c73860322dc78093ce9f1b0892c2a14557653a84d`), SHA-256 `0c9be061bc5e97a27ff0e04c8b86ba80e932d84057fd2816dea9ce2b46c0c9e9`, was blocked because a damaged event index could produce a content digest unrelated to the verified original record, and opening a FIFO could block indefinitely.
Act Before Ship: compare the indexed event to the actual source line during the hash pass, and open nonblocking without following the final symlink before requiring a regular file.
Both reviewers passed those narrow repairs in v3 (`2026-12-07-source-stream-v3.tar.gz`, SHA-256 `38f561d54ee17c560d199f898283d68810c75b50d4773349611ea18793f9999a`), SHA-256 `6d9f70d5e6c56956f0ff6eccf39c3112be571d25c2cd1986900db60df5e50279`, while identifying that requiring session metadata as the first record unnecessarily excluded some valid imports.
Act Before Ship: search a bounded prelude, report unavailable outside it, and test metadata after the first line and beyond the limit.
Both reviewers passed that narrow compatibility repair in v4 (`2026-12-07-source-stream-v4.tar.gz`, SHA-256 `7b48593532e0c36590731fe99584e3916e1a9f9de1eeb4e54caa2db746b0d6c5`), SHA-256 `03b3acda3a5f975a5499cc69b3391e6d795e3a10023257fd87dd4a38fdd5e0e7`.
The streaming read is a point-in-time observation, not a source lease or evidence of selected lineage; it does not remove the 8 MiB mutation limit.

The archives named above by file name and SHA-256 are not tracked in the repository.
Their bytes are kept in the workspace store under `evidence/repository/` and in repository history at commit `e2ca59733622c9b61dd480f772f0a606304be8d1`.
