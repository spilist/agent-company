The [workspace](../../../web/Workspace.md) should keep its controls in reach while the person using it moves from a decision or a goal to a conversation and back.

## What the browser showed

The baseline was the installed build of `912ad931` served on loopback against a disposable journal and a stand-in terminal service.
The browser ran with a temporary HOME inside the worker slot and PATH limited to the Node installation and system binaries.
The following are executable fixture observations.

* At 1280 by 800, Home moved from y=752 to y=4 when the panel folded.
  The default toolbar row and the collapsed column used different axes in Sidebar.svelte.
  The decision count sat after Collapse with only an accessibility label, and the usage line belonged to the unmounted panel.
  Checking button existence missed both position and meaning.
* At 844 by 390 the first choice was at y=419 because the decision stacked its text and its controls vertically.
  At 390 by 844 the goal board scrolled 9,910 pixels to reach its input because Zoom rendered all work before Whiteboard.
  A tap in Playwright implicitly scrolled the target into view.
  Sending then left the board keyboard in front of the reply field.
* On desktop, Home changed the address but left the decisions heading at y=−3741 after a deep scroll.
  The page reset the document while the desktop stage owned scrolling.
  A visible DOM node and the correct address were insufficient checks.

The common invariant is that an action must reach its visible destination in the active viewport.
The browser checks in first-screen, frame-currency, decisions, phone-layout and phone-keyboard cover position, actual use, dismissal and the visible result.
The same return path applies to repository and board navigation.
A terminal link carries the current board or conversation path back to Overlord.
The terminal itself and the native phone keyboard are separate surfaces.

## Rule placement

| Display or interaction | Owner and reason | Boundary observation |
|---|---|---|
| Width, panel visibility and rail geometry | Handwritten CSS and Svelte own browser dimensions and local menu state | Collapse, cross 900 pixels, open Boards and return |
| Quota disclosure and dismissal | Handwritten native popover uses the existing parsed quota line | Fresh, stale and forbidden reads, outside click and Escape with a conversation open |
| Decision count and layout | Handwritten presentation counts the rendered cards in scope | One decision, none, and landscape choices |
| Source of a wait and its age | The journal sets latest_report when recording the wait. Handwritten display uses that report for both the existing resume subject lookup and elapsed time | Both waiting and reported work, with unknown time preserved if missing |
| Jump to Waiting | Handwritten browser scroll to the first rendered waiting list | Tap from Goals with a long list |
| Board input, scrolling and return address | Handwritten DOM layout, scroll containers and browser URL | Send, reply, return from a deep goal and inspect the terminal link |
| Touch defaults | Handwritten listener on the mounted keyboard surface | Long hold, typing, context menu and editor selection |

The change uses existing journal decisions and introduces no new journal transition or concurrency rule.
A label alone would leave the rail moving and usage inaccessible while folded.
A bottom row would consume the short dimension in landscape.
The extra lines keep one quota reader and add checks at the browser boundary.

## Remaining uncertainty

An 800 ms touch on the virtual keys produced no text selection in Chromium even before the change.
The imported keyboard already disables selection and cancels pointer defaults.
The host now cancels native touch and context menu defaults only on the keyboard, with ordinary text selection available in the editor.
An emulated browser cannot establish whether the iPhone copy menu is gone.
The phone conversation task owns input focus and sizing, and the commander judges phone behavior and real account usage.
