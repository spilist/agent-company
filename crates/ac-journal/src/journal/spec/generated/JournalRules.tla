---- MODULE JournalRules ----
Actions == {"claim", "report", "wait", "handback", "accept", "reject", "cancel", "revise", "resume"}
Phases == {"ready", "running", "waiting", "reported", "accepted", "cancelled"}
Rules == [a \in Actions |-> CASE
    a = "claim" ->
      [phases |-> {"ready"}, phase |-> "running", guards |-> {"mission", "other"}, revision |-> FALSE, generation |-> TRUE, clearOwner |-> FALSE]
  []     a = "report" ->
      [phases |-> {"running", "waiting", "reported"}, phase |-> "reported", guards |-> {"mission", "owner", "unheld", "evidence"}, revision |-> FALSE, generation |-> FALSE, clearOwner |-> FALSE]
  []     a = "wait" ->
      [phases |-> {"running", "waiting", "reported"}, phase |-> "waiting", guards |-> {"mission", "owner"}, revision |-> FALSE, generation |-> FALSE, clearOwner |-> FALSE]
  []     a = "handback" ->
      [phases |-> {"running", "waiting"}, phase |-> "ready", guards |-> {"mission", "owner"}, revision |-> FALSE, generation |-> FALSE, clearOwner |-> TRUE]
  []     a = "accept" ->
      [phases |-> {"reported"}, phase |-> "accepted", guards |-> {"mission", "consumer", "report", "evidence", "counterexample"}, revision |-> FALSE, generation |-> FALSE, clearOwner |-> FALSE]
  []     a = "reject" ->
      [phases |-> {"reported"}, phase |-> "ready", guards |-> {"mission", "consumer", "report", "evidence"}, revision |-> FALSE, generation |-> FALSE, clearOwner |-> TRUE]
  []     a = "cancel" ->
      [phases |-> {"ready", "running", "waiting", "reported"}, phase |-> "cancelled", guards |-> {"mission"}, revision |-> FALSE, generation |-> FALSE, clearOwner |-> TRUE]
  []     a = "revise" ->
      [phases |-> {"ready", "running", "waiting", "reported", "accepted", "cancelled"}, phase |-> "ready", guards |-> {"mission"}, revision |-> TRUE, generation |-> FALSE, clearOwner |-> TRUE]
  []     a = "resume" ->
      [phases |-> {"waiting"}, phase |-> "running", guards |-> {"mission", "released"}, revision |-> FALSE, generation |-> TRUE, clearOwner |-> FALSE]]
====
