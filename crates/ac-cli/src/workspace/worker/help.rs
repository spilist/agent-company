pub(super) const HELP: &str = "usage: ac worker start STORE ENDPOINT KEY NAME TASK [AGENT[:MODEL]] TARGET
       ac worker list
       ac worker install-pi
       ac worker shortcut HOST CWD PROVIDER_SESSION queue|steer
       ac worker pass STORE ENDPOINT KEY NAME
       ac worker enter NAME
       ac worker reviewer STORE ENDPOINT KEY THREAD PROMPT_FILE [AGENT[:MODEL]] --subject proposal:<id>:<digest>|commit:<oid> [--tree DIR] [--seconds N] [--id reviewer-ID]
       ac worker review PR HEAD
       ac worker screens MERGE
       ac worker land ENDPOINT KEY TASK PR routine|decision [--review REPORT FILE]
       ac worker survey
       ac worker offer PROVIDER_SESSION [CAPABILITY...]
       ac worker pull STORE ENDPOINT KEY SESSION
       ac worker cron STATE ENDPOINT KEY REPOSITORY [CLI[,CLI...]]
       ac worker pull STORE ENDPOINT KEY --host HOST
       ac worker peer STORE ENDPOINT TARGET -- COMMAND...
       ac worker merged
       ac worker integrations STORE [--check]

shortcut sends only the chosen default shortcut for an already reviewed draft on
a working agent in AC_OVERLORD. Inspect the live pane and confirm interactively.
list reports working_shortcuts and delivery. Null means that action is unqualified; delivery false
means the daemon has no message-delivery path for that CLI on this host, null means unreported.

screens builds a trusted local merge and its base in temporary checkouts and records
the paired photographs in .git/ac-screens/MERGE for land. See docs/Landing.md.
review reads the independent review on spilist/agent-company. land is a manual main-only
merge from the primary checkout, leaving .git/ac-landing-pending until installation.
merged checks that reservation and the exact push CI. See docs/Landing.md.
reviewer runs one non-interactive independent reviewer as a worker CLI with the same profile,
account, rotation and vault decision as a start, pins the proposal digest or full commit,
enforces read-only CLI flags, records session/model/tokens/result and failures in the task thread
and the local ledger, and returns the comment ID as receipt only on a complete success.
integrations reads every open integration pull request from the primary checkout and says what
the queue does with it and why. It closes and fetches nothing; rebuilding an integration writes
only unreferenced Git objects. --check prints one line and exits 1 when a pull request is left
for main to close, cannot be identified or lies beyond the 500 read, for a standing-condition check.

offer checks an idle peer session and emits its private capabilities and survey for pull.
pull runs on the controller with its current main KEY. It reads one fresh offer from stdin
and assigns at most one ready task to an authorized SESSION, restricted by STORE/worker-pull.json when present.
After any interruption inspect the session inbox. Only a successful take permits work.
pull --host serves one JSON request from the peer HOST on stdin, for an SSH key restricted to
that command: reserve one ready task, register the CLI the peer started (returning its key),
raise its trust dialog, or finish after its pane is gone. A reservation is released only by
finish from the same HOST. peer is one tick on that peer: it follows every worker it started,
each on its own, then with a free slot reserves a task through COMMAND and starts a rotated CLI
beside TARGET; its STORE keeps only started workers' keys and its rotation cursor.
list reads local CLI logins and daemon capabilities without starting a worker or moving the cursor.
MODEL overrides AC_WORKER_MODEL_<CLI> (uppercase), then the CLI default. Automatic OpenCode
requires the pair AC_WORKER_FREE_MODEL_OPENCODE (opencode/NAME-free) and
AC_WORKER_MODEL_OPENCODE (opencode-go/NAME), checks that OpenCode lists them before claiming a
slot and enables Go only on a fresh positive balance.
start claims a work slot labelled NAME in the checkout of the repository TASK belongs to, as this
machine's repositories.json maps it, whatever the directory it runs in, records the start in the slot,
asks the overlord daemon at AC_OVERLORD for a window beside pane TARGET and types this program's
path with `worker enter NAME` there. pass prints where the session stands and does one thing:
registers NAME with the session id overlord reports, grants it work on TASK alone and assigns it
TASK's conversation, types the agent's exit text after its report, closes the pane, or revokes the
grant and releases a slot without uncommitted work. enter is the typed line: it runs AGENT once,
only in the recorded pane, with a terminal program's environment, and writes its exit status.
KEY is the credential file of the session that starts the worker: it reads the workspace and
assigns the conversation under that session's own name, which needs manage on TASK. STORE is the
workspace store whose administration key registers, grants and revokes, naming that session as
acting and proving it with KEY; ENDPOINT includes /agent-company.
Exit status: 0 success or waiting, 2 refused, unavailable or a standing a person should look at.
A start that made no window releases its slot; one that may have made a window keeps it.";
