---- MODULE SlotsRules ----
Lapsed(deadline, now) == <<deadline, now>> \in {<<0, 1>>, <<0, 2>>, <<0, 3>>, <<0, 4>>, <<0, 5>>, <<0, 6>>, <<0, 7>>, <<0, 8>>, <<1, 2>>, <<1, 3>>, <<1, 4>>, <<1, 5>>, <<1, 6>>, <<1, 7>>, <<1, 8>>, <<2, 3>>, <<2, 4>>, <<2, 5>>, <<2, 6>>, <<2, 7>>, <<2, 8>>, <<3, 4>>, <<3, 5>>, <<3, 6>>, <<3, 7>>, <<3, 8>>, <<4, 5>>, <<4, 6>>, <<4, 7>>, <<4, 8>>, <<5, 6>>, <<5, 7>>, <<5, 8>>, <<6, 7>>, <<6, 8>>, <<7, 8>>}
Lease == 2
Renewed(deadline, now) == CASE
    deadline = 0 /\ now = 0 -> 2
  []     deadline = 0 /\ now = 1 -> 3
  []     deadline = 0 /\ now = 2 -> 4
  []     deadline = 0 /\ now = 3 -> 5
  []     deadline = 0 /\ now = 4 -> 6
  []     deadline = 0 /\ now = 5 -> 7
  []     deadline = 0 /\ now = 6 -> 8
  []     deadline = 0 /\ now = 7 -> 9
  []     deadline = 0 /\ now = 8 -> 10
  []     deadline = 1 /\ now = 0 -> 2
  []     deadline = 1 /\ now = 1 -> 3
  []     deadline = 1 /\ now = 2 -> 4
  []     deadline = 1 /\ now = 3 -> 5
  []     deadline = 1 /\ now = 4 -> 6
  []     deadline = 1 /\ now = 5 -> 7
  []     deadline = 1 /\ now = 6 -> 8
  []     deadline = 1 /\ now = 7 -> 9
  []     deadline = 1 /\ now = 8 -> 10
  []     deadline = 2 /\ now = 0 -> 2
  []     deadline = 2 /\ now = 1 -> 3
  []     deadline = 2 /\ now = 2 -> 4
  []     deadline = 2 /\ now = 3 -> 5
  []     deadline = 2 /\ now = 4 -> 6
  []     deadline = 2 /\ now = 5 -> 7
  []     deadline = 2 /\ now = 6 -> 8
  []     deadline = 2 /\ now = 7 -> 9
  []     deadline = 2 /\ now = 8 -> 10
  []     deadline = 3 /\ now = 0 -> 3
  []     deadline = 3 /\ now = 1 -> 3
  []     deadline = 3 /\ now = 2 -> 4
  []     deadline = 3 /\ now = 3 -> 5
  []     deadline = 3 /\ now = 4 -> 6
  []     deadline = 3 /\ now = 5 -> 7
  []     deadline = 3 /\ now = 6 -> 8
  []     deadline = 3 /\ now = 7 -> 9
  []     deadline = 3 /\ now = 8 -> 10
  []     deadline = 4 /\ now = 0 -> 4
  []     deadline = 4 /\ now = 1 -> 4
  []     deadline = 4 /\ now = 2 -> 4
  []     deadline = 4 /\ now = 3 -> 5
  []     deadline = 4 /\ now = 4 -> 6
  []     deadline = 4 /\ now = 5 -> 7
  []     deadline = 4 /\ now = 6 -> 8
  []     deadline = 4 /\ now = 7 -> 9
  []     deadline = 4 /\ now = 8 -> 10
  []     deadline = 5 /\ now = 0 -> 5
  []     deadline = 5 /\ now = 1 -> 5
  []     deadline = 5 /\ now = 2 -> 5
  []     deadline = 5 /\ now = 3 -> 5
  []     deadline = 5 /\ now = 4 -> 6
  []     deadline = 5 /\ now = 5 -> 7
  []     deadline = 5 /\ now = 6 -> 8
  []     deadline = 5 /\ now = 7 -> 9
  []     deadline = 5 /\ now = 8 -> 10
  []     deadline = 6 /\ now = 0 -> 6
  []     deadline = 6 /\ now = 1 -> 6
  []     deadline = 6 /\ now = 2 -> 6
  []     deadline = 6 /\ now = 3 -> 6
  []     deadline = 6 /\ now = 4 -> 6
  []     deadline = 6 /\ now = 5 -> 7
  []     deadline = 6 /\ now = 6 -> 8
  []     deadline = 6 /\ now = 7 -> 9
  []     deadline = 6 /\ now = 8 -> 10
  []     deadline = 7 /\ now = 0 -> 7
  []     deadline = 7 /\ now = 1 -> 7
  []     deadline = 7 /\ now = 2 -> 7
  []     deadline = 7 /\ now = 3 -> 7
  []     deadline = 7 /\ now = 4 -> 7
  []     deadline = 7 /\ now = 5 -> 7
  []     deadline = 7 /\ now = 6 -> 8
  []     deadline = 7 /\ now = 7 -> 9
  []     deadline = 7 /\ now = 8 -> 10
  []     deadline = 8 /\ now = 0 -> 8
  []     deadline = 8 /\ now = 1 -> 8
  []     deadline = 8 /\ now = 2 -> 8
  []     deadline = 8 /\ now = 3 -> 8
  []     deadline = 8 /\ now = 4 -> 8
  []     deadline = 8 /\ now = 5 -> 8
  []     deadline = 8 /\ now = 6 -> 8
  []     deadline = 8 /\ now = 7 -> 9
  []     deadline = 8 /\ now = 8 -> 10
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
