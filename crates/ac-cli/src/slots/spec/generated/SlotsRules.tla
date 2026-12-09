---- MODULE SlotsRules ----
Step(held, token, action) == CASE
    held = FALSE /\ token = FALSE /\ action = "claim" -> "held"
  []     held = FALSE /\ token = TRUE /\ action = "claim" -> "held"
  []     held = TRUE /\ token = TRUE /\ action = "release" -> "free"
  [] OTHER -> "rejected"
====
