Sending is off unless `~/.config/agent-company/decisions-send` is a regular file holding the word `on`.
A key in the vault does not turn it on, and no installation or setup command writes the file.
The Stop hook, the controller and the adapter each read it, so while it is off the hook opens no transcript, the action check does not run and nothing is blocked.
Turn it on with `echo on > ~/.config/agent-company/decisions-send` and off by removing the file.
The file's change time is when sending began. Callers pass the time of the oldest text in a request, and the adapter refuses text that is not newer or has no readable time.
A main turn is dated by its earliest line, the prompt included, so a turn begun while off is not checked. Neither is a turn with a line that has no readable time. An older board question is left out of the request and reported to the judge as unknown coverage.
Rewriting the file moves the start later, never earlier.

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
local vault scope under one shared vault lock. [The recogniser](recognize.rs) compares each value
with the decoded strings and the encoded body, and the request is refused on any match. It does
not replace the value with a marker or cut the request: a missed form would still leak, and
changing judge inputs can change the answer. Refusal returns a value-free `Withheld` error before
any connection is opened. The credential still appears only in the authorization header.

Both sides are compared without letter case, spacing or punctuation, after up to four rounds of
percent and backslash decoding. These forms are refused, each with a test at the POST boundary:
base64 in either alphabet at any offset, URL encoding, JSON escapes, another letter case, a value
split over lines or messages in pieces of at least four letters or digits, and one line of a
multi-line value. Hexadecimal and any run of twelve letters or digits from a value are refused too.
A part of a structured value is refused on its own from eight letters or digits: the user name and
password in a URL, read at every `@`; a named value; and any part between separators that mixes
letters and digits. A value is named when `=` or `:` follows a name containing `pass`, `pwd`,
`secret`, `token`, `key` or `credential`. It is compared whole, up to its closing quote or, without
quotes, up to `&`, a quote or a space, and also up to its first separator.
The run of twelve does not count inside one lowercase word of a URL path, such as `registration`:
the judge's own instructions hold that word, so counting it would refuse every request.
Text over 512 KiB is refused because it cannot be checked within the hook's time.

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
structural decision still runs and an outage never switches the check off. Repeated blocks have no
upper limit: while the rejected text stands and the board is unchanged, every Stop is blocked. With no probability the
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

Text stored in the workspace has a narrower check. It is refused only when it holds a distinctive
value that a question references: at least sixteen characters, or eight with both letters and
digits. A PIN or a word such as `production` also occurs by chance, and refusing it would stop
ordinary messages, the commander's included. An unreadable vault does not refuse stored text,
because that would stop every message in the company and the text stays in the local journal; the
outbound guard refuses in that case instead.

These forms are not recognised, so nobody assumes more: a value that was encrypted, hashed,
compressed, reversed, spelled out in words or shown in an image; other encodings such as base32,
ROT13, full-width letters, HTML character references, octal or braced escapes, or hexadecimal with
a prefix on every byte; base64 applied twice, or to a value already changed in case, escaped or
stored as UTF-16;
base64 of a value under five bytes; a password or other part under eight letters or digits inside a
longer value; a part of eight to eleven that is only letters or only digits and is neither URL user
information nor a named value, or that is not set off by separators; a word of only lowercase
letters in a URL path; an unquoted named value past its first space or `&`; a line with fewer than four; a value of fewer than eight split by other
words, or a longer one cut into pieces under four; and a changed or split form of a value made mostly of
punctuation. A secret that is not in this machine's vault is unknown to the guard.
The guard also refuses ordinary text. A short or common vault value (`1`, `true`, `main`) also occurs
in the judge's own instructions, so nothing is sent while it is in the vault. A value that starts
like a common address refuses text with that address, and one holding a user name such as `postgres`
or a region such as `us-east-1a` refuses text with that word. The local decision applies then.
