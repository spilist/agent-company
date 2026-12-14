Opening a [workspace conversation](../../../web/Workspace.md) after an interrupted write could replace a newer draft even when the reader never typed.

At the earlier revision, [Composer](../../../web/src/Composer.svelte) treated every held record as requiring a save.
This bypassed the ordinary first-effect guard, so the first flush wrote recovered text or removed an empty record without checking whether the record still belonged to that recovery.
The existing [mobile test](../../../web/tests/mobile-conversation.spec.ts) exercised the intervening save only with an ordinary draft.
The [write recovery test](../../../web/tests/comment-keep.spec.ts) exercised held records without an intervening save.

In 390px Chromium, seeding an interrupted write in the typing burst test made the second open show the old Korean input instead of the intervening text.
The same test now exercises both initial records and shows the newer text on reentry.
The first flush compares the original held bytes before replacement or deletion.
A separate landed-write probe confirmed cleanup of an unchanged record, retention of a replacement and retention on a failed comparison read.
The ordinary restore still used one read.

Both storage operations share the guard.
Completed writes, refused writes and real edits change the tracked state and retain the existing save path.
This check does not make separate browser storage calls atomic or merge simultaneous edits.

A second probe supplied a string in the later draft's image field.
JavaScript spread it into characters and recovery replaced the damaged record.
The [unreadable draft test](../../../web/tests/mobile-conversation.spec.ts) now checks both image lists for a visible warning, a blank editor and unchanged bytes through two reopens.
