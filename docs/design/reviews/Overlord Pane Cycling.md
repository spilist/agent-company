Cycling from an [embedded terminal](<../../../web/Workspace.md>) must select the next pane of the viewed window even while the desktop is looking at another window.

## Reproduction

On tmux 3.2a in a private server, create a first window with two panes and a second window with one.
Leave the second window current.
Send the prefix command `o` for the first pane through [the command handler](../../../vendor/overlord/src/tmux.rs#run_prefix_command).
The old relative target used the desktop window.
The upstream window-qualified target returned success but left the first pane active.
Resolving the same target with `display-message` identified the first pane again.
Making the first window current made the relative step work, and selecting the second pane by ID worked with either window current.
This separates target resolution from a failed selection or an incorrect window ID.

## Detection and correction

The upstream assertion checked the spelling of a relative target.
That cannot establish which pane tmux actually selects.
[The selector](../../../vendor/overlord/src/tmux.rs#select_next_pane) now lists IDs in the addressed window and selects the successor of the viewed ID, wrapping at the end.
The prefix test checks order, wrap and an absent source.
Replaying the handler on that private server advanced from the first pane to the second and back.
The current desktop window stayed on its own pane throughout.
This checks stable layouts on Linux.
A concurrent pane move between the two commands remains unqualified.

The [viewport handler](../../../vendor/overlord/src/viewport/resize.rs#run_prefix_command) passes this command through.
Directional selection already supplies a pane ID and direction, while next and previous window commands intentionally change windows.
The desktop and embedded views share the same daemon path.
The upstream maintainers can repeat this check on other tmux versions when reviewing the independent fix.
