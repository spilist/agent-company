---- MODULE ReceiptRules ----
ReceiptTimeoutMs == 15000
Unknown(observed, committed, active) == CASE
    observed = FALSE /\ committed = FALSE /\ active = FALSE -> TRUE
  []     observed = FALSE /\ committed = FALSE /\ active = TRUE -> FALSE
  []     observed = FALSE /\ committed = TRUE /\ active = FALSE -> FALSE
  []     observed = FALSE /\ committed = TRUE /\ active = TRUE -> FALSE
  []     observed = TRUE /\ committed = FALSE /\ active = FALSE -> FALSE
  []     observed = TRUE /\ committed = FALSE /\ active = TRUE -> FALSE
  []     observed = TRUE /\ committed = TRUE /\ active = FALSE -> FALSE
  []     observed = TRUE /\ committed = TRUE /\ active = TRUE -> FALSE
====
