---
profile: design
---

`GET /api/identity` in the [workspace contract](<../../crates/ac-cli/src/workspace/Workspace Contract.md>) gave the commander credential to any OS account on the serving machine, because Tailscale Serve attaches the machine owner's login to every connection that starts on that machine; measured on 2026-12-09 against a live proxy, for such a connection it sets `X-Forwarded-For` to the machine's own tailnet address and replaces one or two values the client supplies.

## Existing practice

The sibling project overlord closed the same hole the same day: `same_host` in its `src/daemon/peer.rs` refuses a proxied request whose forwarded source is an address a UDP socket can be bound to, and one without the header when a login is required; both are taken, but not reading the last entry of a comma list, since the proxy writes one address and anything else is refused here.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Refuse unless exactly one forwarded source parses, cannot be bound here and lies in `100.64.0.0/10` or `fd7a:115c:a1e0::/48` | Closes the hole with one probe per request; the commander's own browser on this machine is refused too, and the ranges, legitimate because the route exists only behind Tailscale Serve, also refuse a local container's address and a tailnet that uses other ranges. | Every mutant of the rule and the boundary is killed. |
| Ask tailscaled who the forwarded address is | Could tell local accounts apart only if tailscaled knew them, and it reports the machine owner for all. | The login header already carries that answer. |
| Remove the route and keep the typed key | No hole, but undoes the sign-in the commander approved in the [review record](<reviews/Tailnet Identity.md>). | The commander asked for it on a tailnet-only address. |

## Smaller alternative

Considered: one handwritten branch on the header; dropped because the route's decision was not modelled at all, so the whole answer moved to Lean and the handwritten `identified` and its unit test were removed.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| The route answers with the credential exactly for the proxy's connection, the configured login sent once, a source elsewhere, and the page's own origin and site; otherwise nobody, foreign, or untold where the connection's owner is not proved, whatever login it sends, or the proxy's source could not be asked about | Lean | | |
| Reading the headers, the socket owner and whether the source can be bound here and is a tailnet address | Handwritten | The kernel and the proxy are outside the model. | `only_the_configured_tailnet_login_receives_the_commander_credential` in `workspace/command_test/identity.rs`; `the_socket_table_counts_sockets_by_inode_and_never_an_unowned_row` and `a_lookup_that_could_not_be_made_is_not_a_completed_negative` in `workspace/tests.rs`. |

The kernel writes `/proc/net/tcp` one page per read, so a read that overlaps a socket opening or closing can list one connection twice.
The owner rule therefore counts sockets by inode rather than rows: it admits when exactly one socket with a nonzero inode matches the connection, and a row with inode 0 has no owner.
A connection with no owner or two is not proved to be another user's, so it stays untold and the page asks again.
An IPv6 socket to the mapped loopback address is listed in `/proc/net/tcp6` alone, so any local account can reach that case; the answer there ignores the login, which a second table read would not guarantee.

## Recommendation

Adopt the first option; it assumes the proxy keeps replacing a client's `X-Forwarded-For`, measured on one host and one Tailscale version and not documented, and that a bind failing as unavailable means the address is foreign.
Open: the commander's browser on the serving machine now gets the access key form at the tailnet address and enters `commander.key` there; the loopback page is served and gets the same form, but its writes carry a loopback Origin that `AC_ORIGIN` refuses; and attested speech in [workspace authority](<Workspace Authority.md>) depends on this route, so the commander cannot speak attested from that machine until it names another proof.

## Acceptance

From another tailnet device the page opens without a key; from a second OS account on the serving machine the route answers 404 through the tailnet address.
