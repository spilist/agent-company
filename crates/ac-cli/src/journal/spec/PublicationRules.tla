---- MODULE PublicationRules ----
Decide(current, previous, file) == CASE
    current = FALSE /\ previous = FALSE /\ file = "missing" -> "superseded"
  []     current = FALSE /\ previous = FALSE /\ file = "matching" -> "superseded"
  []     current = FALSE /\ previous = FALSE /\ file = "different" -> "superseded"
  []     current = FALSE /\ previous = TRUE /\ file = "missing" -> "superseded"
  []     current = FALSE /\ previous = TRUE /\ file = "matching" -> "superseded"
  []     current = FALSE /\ previous = TRUE /\ file = "different" -> "superseded"
  []     current = TRUE /\ previous = FALSE /\ file = "missing" -> "superseded"
  []     current = TRUE /\ previous = FALSE /\ file = "matching" -> "superseded"
  []     current = TRUE /\ previous = FALSE /\ file = "different" -> "superseded"
  []     current = TRUE /\ previous = TRUE /\ file = "missing" -> "write"
  []     current = TRUE /\ previous = TRUE /\ file = "matching" -> "adopt"
  []     current = TRUE /\ previous = TRUE /\ file = "different" -> "conflict"
====
