pub(super) const HELP: &str = "usage: ac workspace serve STORE ASSETS ADDRESS ORIGIN [--exit-on-stdin-close]
       ac workspace rules
       ac workspace describe [OPERATION...]
       ac workspace key STORE [SESSION]
       ac workspace apply ENDPOINT CREDENTIAL_FILE REQUEST.json [ACTING_CREDENTIAL_FILE]
       ac workspace mcp ENDPOINT SESSION_CREDENTIAL THREAD
       ac workspace mcp-http ADDRESS TOKEN_FILE ENDPOINT SESSION_CREDENTIAL THREAD read|write
       ac workspace reply [--request] THREAD TEXT
       ac workspace reply --promise THREAD SOURCE UTC_DEADLINE TEXT
       ac workspace reply --to THREAD COMMENT DIGEST TEXT
       ac workspace ask THREAD TEXT [--about wiki:PUBLICATION_ID | --about thread:THREAD_ID] [--option TEXT]... [--grounds TEXT | --grounds-file FILE] [--evidence-file FILE] [--image DIGEST]... [--image-file FILE]... [--respondent SESSION]
       ac workspace work THREAD TITLE REQUIREMENTS CONSUMER --mission MISSION [--session SESSION] [--repository SLUG]
       ac workspace interpret THREAD TITLE INTENT [--mission MISSION] [--source COMMENT] [--reason TEXT] [--repository SLUG]
       ac workspace promise THREAD TEXT UTC_DEADLINE [--source COMMENT | --observation SESSION:EVENT:SNAPSHOT] [--utterance REF] [--outcome-kind KIND --outcome-reference REFERENCE [--outcome-phase PHASE]]
       ac workspace message-outcome THREAD SOURCE KIND REFERENCE [--reason TEXT]
       ac workspace dismiss-finding THREAD FINDING REASON
       ac workspace resolve THREAD COMMENT DIGEST REASON
       ac workspace show ENDPOINT CREDENTIAL_FILE
       ac workspace task ENDPOINT CREDENTIAL_FILE TASK
       ac workspace look ENDPOINT CREDENTIAL_FILE
       ac workspace inbox ENDPOINT CREDENTIAL_FILE SESSION [WAIT_SECONDS]
       ac workspace upload-image ENDPOINT CREDENTIAL_FILE FILE
       ac workspace image ENDPOINT CREDENTIAL_FILE DIGEST NEW_FILE
       ac workspace watch --help
       ac workspace init --help
       ac workspace upgrade --help
       ac workspace look --help
       ac workspace admin-apply STORE REQUEST.json
       ac workspace admin-show STORE
       ac workspace source-inventory STORE [grants|commissions:ROWID]
       ac workspace source-digest STORE SESSION EVENT SNAPSHOT
       ac workspace source-observation ENDPOINT CREDENTIAL_FILE ID
       ac workspace task-sources ENDPOINT CREDENTIAL_FILE TASK
       ac workspace reach ENDPOINT CREDENTIAL_FILE [HOST]

Serve under /agent-company behind a tailnet-only proxy. Use 127.0.0.1:PORT or [::1]:PORT for ADDRESS.
With --exit-on-stdin-close, serve exits 0 when standard input reaches end of file and 2 when it cannot be read, dropping active connections and keeping the store.
ENDPOINT includes /agent-company; ORIGIN is the exact browser origin.
reply --request explicitly asks the bound main for a reply. Use your own session credential.
reply --to answers one peer request by its comment and latest digest from owed_replies.
reply, ask and resolve use the controller's current per-thread route, or the environment variables
AC_WORKSPACE_ENDPOINT and AC_SESSION_CREDENTIAL when both are set.
ask creates the same level-0 decision that a question record creates, in one line like reply; it reads the basis first, defaults to the commander with no options, and needs the question authority (manage) a plain reply does not.
--about links the decision to a published wiki revision or a conversation.
--grounds or --grounds-file attaches Markdown grounds, --evidence-file attaches an HTML evidence page read from FILE, and --image or --image-file attaches already uploaded or local images; a new question replaces the conversation's open question. Main reviews .main_brief.possible_answers in show or inbox and can record a clear choice with recognize_answer (thread, question, current thread basis, comment, digest, choice, list later commander comment IDs in reviewed, include rationale for interpretation or follow-ups). To close a question without an answer, use apply with withdraw_question (thread, question, reason).
Set AC_REPLY_KEY to the printed request key to retry an uncertain reply or ask with the same text.
upload-image stores one PNG, JPEG, GIF or WebP (up to 8 MiB) and prints JSON with its SHA-256 id. Pass it in images on a separate comment. Upload alone leaves the conversation and open question unchanged.
Ordinary apply sends key and command over HTTP; the credential determines the actor.
Actor fields are rejected. Redirects and direct database fallback are disabled.
A request made with the administration key names `acting` and adds that session's credential file.
Retry identical keys and input after an uncertain response.
reach reads every machine in the workspace's Overlord roster at once, for the commander's or the current main's key: whether each answers (or its error), each pane with the registered sessions it runs, whether ac's messages go there (input) and what delivery says of it now (receiver), what an unregistered agent session lacks, and each machine's CLI settings with their check time and its worker loop's last request. It types nothing and exits 2 when the roster is unread or HOST is not in it. Use it before reporting that a machine cannot be reached.
show and inbox list standing conditions under `conditions`: current levels reported by checks.
Level unknown with stale true means the reporter went quiet; a condition is not an instruction.
The text look prints the human level-0 board as a short text: the header gives
the show command once, each summary gives its jq filter, drawn from the same snapshot as the page.
A store directory as the first argument photographs the installed build instead.
A condition's `occurrence` is open while it needs attention or stays unknown, and `waiting` says
no owner was told. `occurrences` counts those begun in the last seven days and where each was told.
describe lists wire operation names or their generated fields and value guidance.
It is read-only, requires no credentials or checkout, and grants no authority.

key is explicit filesystem-owner credential bootstrap. SESSION must be registered.
Keep credentials in private files, not URLs or request documents.
admin-apply is trusted local administration with key, actor and command.
It refuses while the controller or another administrative writer owns the store.
Administration is not authenticated delegated workflow evidence.
admin-show is a read-only local snapshot.
source-inventory pages local grant and commission source references for migration preflight.
Its observations do not establish human origin, current authority or a complete concurrent scan.
source-digest validates a preserved event and computes the attestation content digest.
source-observation retrieves a retained attestation for the authenticated commander.

inbox filters the shared snapshot to a registered session's assignments.
WAIT_SECONDS (0..60) waits for ready work or unacknowledged input from another actor.
Reading or acknowledging an inbox does not wake a provider or incorporate a message.
Exit status: 0 success, 2 rejected input, unavailable service or uncertain outcome.";
