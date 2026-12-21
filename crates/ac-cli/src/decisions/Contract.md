`ac_cli::decisions` is the only outbound Decisions HTTP adapter, and the commander permits raw text behind its boundary under [Who decides](<../../../../docs/Landing.md#who-decides>). Every `evaluate` and
`predicate` request crosses `guard_body` after encoding and immediately before the POST.
Callers must not construct another Decisions HTTP client.

The destination is fixed at `https://api.openai.com/v1/decisions` on every real execution path:
no environment variable, file or argument selects it in any build, and
`AC_DECISIONS_TEST_ENDPOINT` is no longer read. Redirects are refused, so neither the credential
nor the body follows one. A test receiver exists only behind the `decisions-fixture` Cargo
feature, which the crate turns on for its own test builds through a dev-dependency on itself; a
release or plain build has no receiver code, so production code that tried to install one would
not compile. With the feature, only test harness code installs a receiver, through the hidden
`fixture_endpoint` call, once per process and only for a plain `http://127.0.0.1:PORT` address; a
test makes that call only in a child process, because the receiver cannot be reset. A debug
binary left by `cargo test` carries the feature, but nothing in it calls `fixture_endpoint`, so no
runtime input can reach a receiver. A source scan in the adapter's tests fails when any other file
names the call, or when the adapter names it anywhere but its definition. Workspace fixtures that
need a receiver serve from the test harness itself, which makes the call and then runs the same
`workspace serve` code; a fixture whose server would start its own executable is refused.
`HTTPS_PROXY` is still honoured as a CONNECT tunnel. TLS is verified against the built-in WebPKI
roots, with no CA setting read from the environment, so the bearer reaches only api.openai.com. A
regression test gives the shipped debug binary both test settings and a recording proxy that skips
loopback, and observes one `CONNECT api.openai.com:443` and no request at the named receiver.

The guard reads the API credential and a complete inventory of every nonempty value in every
local vault scope under one shared vault lock. It refuses the request when any value occurs in
a JSON string, another part of the decoded body, or the exact encoded body. It does not replace
the value with a marker or truncate the request: changing judge inputs can change the answer.
Refusal returns a value-free `Withheld` error before any connection is opened. The credential
still appears only in the authorization header, never in the JSON body or an error.

Vault writes add a private scope marker beside each ciphertext. The inventory requires a one-to-
one match between ciphertext files and valid markers. If a legacy ciphertext lacks a marker, a
file is unreadable, or authentication fails, the inventory is incomplete and the guard refuses.
Re-importing or rotating that vault scope creates its marker. This fail-closed migration avoids
sending text while an unknown vault value cannot be checked.

The commander permits the main turn and board text to be sent only behind this boundary. When
`withheld` is true, a caller that has a local rule uses that rule instead of escalating the
guard error. The reviewed commander-action Stop check uses its existing structural decision;
an uncovered direct request or actual question still blocks for a board question. Smells and
promises must use this same adapter when they add Decisions calls and must not recreate or weaken
the boundary.

A caller that shortens its input must call `screen` on the whole text first. A cut can leave only
a prefix or suffix of a vault value, which the check after encoding no longer recognises. The
commander-action Stop check does so, and it treats every failure of the outside judge (withheld,
timeout, HTTP error, refusal, malformed answer) the same way: no probability, so the local
structural decision still runs and an outage never switches the check off. With no probability the
check also treats any directed action or choice that the cue detector recognises and no valid open
question covers as a mismatch, so an outage on an empty board still blocks those turns; phrasing
the detector does not know passes, which is why the outside judge is the primary check. The hook
reads the whole current assistant turn from the transcript tail for the local checks and vault
screen, while the judge input keeps the last 16000 bytes; an earlier request omitted from the
judge input still blocks locally, and a vault value cut by that truncation is caught by
screening the whole text first.

The judge input ranks the open commander questions by relevance to the turn before applying its
8 KB question budget and caps each card so a matching card's steps, options and body survive;
omitted or truncated questions are marked as unknown coverage, not absent. The local structural
check reads every open question: on a complete board a positive probability blocks as before;
when the judge input is incomplete, a positive probability does not block only when every
nonempty line of the turn is a directed segment closely covered by a valid open card, and
otherwise blocks, including prose that local cue detection does not recognize. Turn truncation is
tracked separately from board projection: when only the tail of the turn is sent, a low
probability about that tail does not waive a locally uncovered directed segment in the omitted
prefix.

Known limits, stated so nobody assumes more: the guard matches a vault value as it is written,
inside decoded strings and the encoded body. It does not match a value that the turn re-encoded
(base64, hex, percent-encoding), reversed or split, nor a fragment of a value that the text
itself already contained in pieces. A very short vault value (such as `1`) matches most text and
makes the judge unavailable, so the local decision applies.
