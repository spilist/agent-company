WebKit on macOS did not reproduce the unexpected focus in Find reported in workspace comment `54a8ca95`.
The original screenshots show a draft with an image and the Korean virtual keyboard, and a menu with a caret in Find above the iOS keyboard.
They do not establish the intervening gesture.

## Reproduction

On mc (macOS 27.0.1 arm64), Playwright 1.65.2 launched WebKit 27.2 build 2388 at 390×844 with touch and mobile layout.
Both builds used a claimed slot, a temporary home and stores, and a PATH restricted to the Node 26.14.0, Cargo, Homebrew and system binary directories.
Run the [phone suite](../../Development.md#phone-tests-on-macos) on the current checkout.
For the older comparison, use the same [probe](../../../web/tests/phone-find.spec.ts) in the older tree with its own fixtures, run `make web-bootstrap workspace-view` and `cargo build --locked`, then run `./node_modules/.bin/playwright test --browser=webkit tests/phone-find.spec.ts` from `web` with the matching browser installed.

| Observation | Before, `6dfb04d` | After, `912ad931` including `a6e54e7` |
|---|---|---|
| Attach a screenshot to a new post-it, tap two Korean keys | Draft visible, menu closed | Draft visible, menu closed |
| Tap the center of the covered menu button by coordinates | Keyboard receives a consonant, completing the syllable | Keyboard receives the touch on a non-button element, syllable unchanged |
| Tap Find, enter Alpha, close, open the conversation, type and reopen by script | Menu visible, active element is the body | Menu visible, active element is Message |
| Close by script | Draft retained, Message fails the focus check | Draft retained, Message focused |

The menu stayed closed on both coordinate taps.
Neither writing trial recorded a Find focus event or a change to the search query.
The intentional tap before writing did focus Find on both versions.
The scripted click bypasses hit testing and isolates the effect of opening the menu.
It does not reproduce an accidental tap.

## What the checks distinguish

At `6dfb04d`, the button in `web/src/Sidebar.svelte:53` toggled menu visibility through `web/src/routes/+page.svelte:228` without restoring an active draft.
At `912ad931`, `web/src/routes/+page.svelte:323–360` locates an editing composer and restores focus after the DOM update.
The old close failure and the new Message focus event are consistent with this change.
The cause of the original iOS focus transfer remains unproven.
A delayed touch during a layout shift, a second tap on the revealed field or native focus restoration in standalone iOS remain possible.
Desktop WebKit emulation does not bring up the native iOS keyboard.

The previous board check sampled the element under the button and the reopen check sampled focus after a delay.
They could miss a brief transfer or pass without ever revealing Find.
The probe records actual touch targets, checks that the forced menu exposes Find and watches focus events through typing and reopening.
Board and conversation composers share this risk.
The refresh test covers incoming messages separately, the standalone viewport checks simulate occlusion, and an intentional search remains a positive control.

The task thread retains the 390×844 captures with the observations.
The clearest visible difference is the focus ring after closing the menu.
The before and after `conversation-closed.png` SHA-256 digests are `938e09e4858d812ee629d4a56ae52207bb3b98e6704e2adf56c5298f45c87720` and `1ea0f57124e851bf5e50818a517b5d4de3163ff1a1c15b8a368d9f26f9d06ab9`.

## Collapsed phone rail

With the integrated rail, the board tap reached the keyboard and the New post-it field kept focus and its syllable.
The probe still failed with `Expected: ""` and `Received: undefined`.
[Sidebar](../../../web/src/Sidebar.svelte) mounts Find only while its panel is expanded, so a closed panel has no search input to sample.
The [board probe](../../../web/tests/phone-find.spec.ts) now checks that absence, the active draft and the touch target, then opens the panel and verifies that Find is empty and received no focus.
Checking only absence would miss text copied into search state while the panel was closed.
The conversation probe checks that a previous intentional search survives reopening, and the [refresh probe](../../../web/tests/phone-layout.spec.ts) already checks for an unmounted field followed by an empty search.
These observations cover browser focus events in emulation.
