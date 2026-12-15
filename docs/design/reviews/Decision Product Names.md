Phone users need to distinguish the repository links on otherwise identical [decision cards](<Decisions First.md>) before tapping.

## What the phone showed

At 320 and 390 pixels, truncating the end hid the difference between installation-observations-review and installation-observations-mobile.
Keeping three letters and the tail restored that distinction but made app-red-release-observations-log and app-web-release-observations-log look identical.
The [card](../../../web/src/Decisions.svelte) reserved space for the shared prefix and clipped the rest from the left.
The [phone test](../../../web/tests/decisions.spec.ts) varied only the suffix, so that loss went undetected.

## What changed

The repository link can wrap between its first seven letters and its tail within one 44-pixel target.
In Chromium at 320 pixels the first line showed app-red or app-web and the second line of the installation pair showed review or mobile.
Short names stayed on one line.
The adjacent goal and the waiting time kept their places.
The goal link retains its own end ellipsis because the comparison concerns repository identity.

Both pairs must draw differently at both phone widths with equal link sizes and matching pixel alignment.
Running the revised test against each earlier layout failed on its respective pair at both widths.
The comparison detects identical renderings, while visual review checks whether the differing letters are readable.
Names differing only in hidden characters can still look alike.
