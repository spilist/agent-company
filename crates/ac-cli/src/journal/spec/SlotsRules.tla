---- MODULE SlotsRules ----
Step(held, lapsed, token, action) == CASE
    held = FALSE /\ lapsed = FALSE /\ token = FALSE /\ action = "claim" -> "held"
  []     held = FALSE /\ lapsed = FALSE /\ token = TRUE /\ action = "claim" -> "held"
  []     held = FALSE /\ lapsed = TRUE /\ token = FALSE /\ action = "claim" -> "held"
  []     held = FALSE /\ lapsed = TRUE /\ token = TRUE /\ action = "claim" -> "held"
  []     held = TRUE /\ lapsed = FALSE /\ token = TRUE /\ action = "renew" -> "held"
  []     held = TRUE /\ lapsed = FALSE /\ token = TRUE /\ action = "release" -> "free"
  []     held = TRUE /\ lapsed = TRUE /\ token = FALSE /\ action = "claim" -> "held"
  []     held = TRUE /\ lapsed = TRUE /\ token = TRUE /\ action = "claim" -> "held"
  []     held = TRUE /\ lapsed = TRUE /\ token = TRUE /\ action = "renew" -> "held"
  []     held = TRUE /\ lapsed = TRUE /\ token = TRUE /\ action = "release" -> "free"
  [] OTHER -> "rejected"
====
