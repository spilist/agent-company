Opening a [workspace conversation](../../../web/Workspace.md) after an interrupted write could replace a newer draft even when the reader never typed.

At the earlier revision, [Composer](../../../web/src/Composer.svelte) treated every held record as requiring a save.
This bypassed the ordinary first-effect guard, so the first flush wrote recovered text or removed an empty record without checking whether the record still belonged to that recovery.
The existing [mobile test](../../../web/tests/mobile-conversation.spec.ts) exercised the intervening save only with an ordinary draft.
The [write recovery test](../../../web/tests/comment-keep.spec.ts) exercised held records without an intervening save.

In 390px Chromium, seeding an interrupted write in the typing burst test made the second open show the old Korean input instead of the intervening text.
The same test now exercises both initial records and shows the newer text on reentry.
An unedited flush compares the original held bytes before replacement or deletion.
A separate landed-write probe confirmed cleanup of an unchanged record, retention of a replacement and retention on a failed comparison read.
The ordinary restore still used one read.

Both storage operations share the guard.
Real edits change the tracked state and retain the existing save path.
This check does not make separate browser storage calls atomic or merge simultaneous edits.

An external review of the integrated change found a remaining path: reopening while the closed editor's Write was still in flight.
Mount resumed that promise, the first flush passed the comparison, and the later success cleared the held text through an unguarded save that removed the other tab's record.
The typing burst test now holds Write's response across a close and reopen, replaces the record and then releases the success, which showed an empty editor at the earlier head.
Settling a resumed Write in an unedited editor now updates the restored state and compares against the record this editor last read or wrote.
The guard stays until the state differs from what was restored rather than being re-armed once: an instrumented run with the unreplaced case first logged a further effect run without an edit after its settled write.
The committed order does not distinguish the two.
The same test confirms that a settled Write with no intervening save still removes its held record.
The same test refuses a resumed Write: its text returns to the editor and is saved without an intervening record, but not over a replacement.

A second probe supplied a string in the later draft's image field.
JavaScript spread it into characters and recovery replaced the damaged record.
The [unreadable draft test](../../../web/tests/mobile-conversation.spec.ts) now checks both image lists for a visible warning, a blank editor and unchanged bytes through two reopens.
