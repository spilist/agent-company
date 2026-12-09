Independent review of the tailnet identity sign-in described in the [workspace contract](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>) at its shipment boundary.

## Identity route

The commander asked why the page needs an access key on a tailnet-only address and approved replacing the typed key with the Tailscale identity.
Two fresh read-only reviewers examined the uncommitted first version; both blocked.
Fresh-Eye Satisfaction: parent-delegated for both.

The security reviewer probed the built binary on a throwaway store; the consumer reviewer ran the browser tests in a copy.

- The route trusted the header alone, so a page rebound to the loopback port and any local account could write it and receive the commander credential. Act Before Ship: the route answers only a connection the kernel's socket table attributes to the proxy's OS user, and process tests cover a local client with the right header.
- An existing read-only browser test counted the new request as a write. Act Before Ship: its stand-in answers the identity request.
- A tab holding a rotated key, and a file view reconnecting, still asked for the key. Act Before Ship: both ask the server again before showing the form.
- The contract said the route identifies the commander's browser; it identifies a tailnet account, and any page on the same origin can ask. Act Before Ship: the contract and guide say so and restrict the setting to an origin that serves nothing else.
- A guide sentence said the browser capability is always required. Act Before Ship: qualified.
- The guide did not say the login is compared exactly or that a restart is needed. Act Before Ship: added.
- A cross-site request without Origin received an unreadable 200. Bundle Anyway: a `Sec-Fetch-Site` other than `same-origin` is refused.
- Disconnect is undone by a reload. Over-Worry: Disconnect still reaches the form for a session credential, and the guide states the reload behaviour.
- `same_origin` reads only the first Origin header. Valid but Defer: browsers send one, and the rule predates this change.
- The form is visible briefly while the page asks. Valid but Defer.
- Found on 2026-12-09 after shipment: Tailscale Serve names the machine owner for every connection that starts on its own machine, so any local account received the credential through the tailnet address. Fixed by [identity origin](<../Identity Origin.md>), which refuses a forwarded source that is this machine's own, absent or unreadable.

The repairs after the review were not reviewed again.
Requiring the request's Host to match the origin was considered and replaced by the socket owner rule, which does not depend on what the proxy forwards.
Tailscale Serve's own behaviour, removing a client's header and omitting it for tagged devices and Funnel, rests on its documentation.
