Phone users need to distinguish the repository links on otherwise identical [decision cards](<Decisions First.md>) before tapping.

## What the phone showed

At 320 and 390 pixels, truncating the end hid the difference between installation-observations-review and installation-observations-mobile.
Keeping three letters and the tail restored that distinction but made app-red-release-observations-log and app-web-release-observations-log look identical.
Moving the cut to seven letters hid the difference between service-red-release-observations and service-web-release-observations.
The [card](../../../web/src/Decisions.svelte) reserved space for the shared prefix and clipped the rest from the left.
The [phone test](../../../web/tests/decisions.spec.ts) varied only the suffix, so that loss went undetected.

## What changed

The repository link can wrap at its midpoint within one 44-pixel target.
Each half can use the entire link width.
In Chromium at 320 pixels the first line showed service-red or service-web and the second line of the installation pair showed review or mobile.
Short names stayed on one line.
At 320 pixels, closer spacing gives the product more room while the adjacent goal keeps a touch target at least 44 pixels wide.
The goal link retains its own end ellipsis because the comparison concerns repository identity.

Both pairs must draw differently at both phone widths with equal link sizes and matching pixel alignment.
The original layout failed the suffix comparison and the seven-letter cut failed the service comparison at both widths.
The comparison detects identical renderings, while visual review checks whether the differing letters are readable.
Names differing only in hidden characters can still look alike.
