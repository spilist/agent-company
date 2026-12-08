---- MODULE Slots ----
EXTENDS Naturals, SlotsRules

\* One slot, two agents and a clock; Lapsed, Renewed, Lease and Step come from the Lean definition.
\* A claim is two steps, as in the implementation: the record changes first, then the slot is emptied.
\* The claimant can fail or vanish in between. An agent remembers the token and deadline of its own
\* claim and writes into the slot only while that deadline has not passed; a lapsed holder that
\* keeps writing, and a clock that moves backward, are outside the model.
CONSTANTS End, Claims
Agents == {"a", "b"}

VARIABLES held, generation, deadline, now, token, until, pending, content
vars == <<held, generation, deadline, now, token, until, pending, content>>

Init == /\ held = FALSE
        /\ generation = 0
        /\ deadline = 0
        /\ now = 0
        /\ token = [x \in Agents |-> 0]
        /\ until = [x \in Agents |-> 0]
        /\ pending = [x \in Agents |-> 0]
        /\ content = 0

Take(x) == /\ token[x] = 0 /\ pending[x] = 0 /\ generation < Claims
           /\ Step(held, Lapsed(deadline, now), FALSE, "claim") = "held"
           /\ held' = TRUE
           /\ generation' = generation + 1
           /\ deadline' = now + Lease
           /\ pending' = [pending EXCEPT ![x] = generation + 1]
           /\ UNCHANGED <<now, token, until, content>>

\* The slot is emptied for the new claim and its token is handed over.
Finish(x) == /\ pending[x] # 0 /\ pending[x] = generation
             /\ content' = pending[x]
             /\ token' = [token EXCEPT ![x] = pending[x]]
             /\ until' = [until EXCEPT ![x] = deadline]
             /\ pending' = [pending EXCEPT ![x] = 0]
             /\ UNCHANGED <<held, generation, deadline, now>>

\* Preparing failed: the slot may be half emptied, and the record frees it.
Fail(x) == /\ pending[x] # 0 /\ pending[x] = generation
           /\ content' \in {content, 0}
           /\ held' = FALSE
           /\ pending' = [pending EXCEPT ![x] = 0]
           /\ UNCHANGED <<generation, deadline, now, token, until>>

\* The claimant vanished while it held the lock, so before anyone else could claim: the slot may be
\* half emptied, and the record keeps naming a claim that nobody holds until it lapses.
Vanish(x) == /\ pending[x] # 0
             /\ content' \in IF pending[x] = generation THEN {content, 0} ELSE {content}
             /\ pending' = [pending EXCEPT ![x] = 0]
             /\ UNCHANGED <<held, generation, deadline, now, token, until>>

Renew(x) == /\ token[x] # 0
            /\ Step(held, Lapsed(deadline, now), token[x] = generation, "renew") = "held"
            /\ deadline' = Renewed(deadline, now)
            /\ until' = [until EXCEPT ![x] = Renewed(deadline, now)]
            /\ UNCHANGED <<held, generation, now, token, pending, content>>

\* A refused release still ends the agent's own use of the slot.
Release(x) == /\ token[x] # 0
              /\ held' = IF Step(held, Lapsed(deadline, now), token[x] = generation, "release") = "free"
                         THEN FALSE ELSE held
              /\ token' = [token EXCEPT ![x] = 0]
              /\ UNCHANGED <<generation, deadline, now, until, pending, content>>

Write(x) == /\ token[x] # 0 /\ now <= until[x]
            /\ content' = token[x]
            /\ UNCHANGED <<held, generation, deadline, now, token, until, pending>>

Tick == /\ now < End
        /\ now' = now + 1
        /\ UNCHANGED <<held, generation, deadline, token, until, pending, content>>

Next == Tick \/ \E x \in Agents :
          Take(x) \/ Finish(x) \/ Fail(x) \/ Vanish(x) \/ Renew(x) \/ Release(x) \/ Write(x)
Spec == Init /\ [][Next]_vars

Running(x) == token[x] # 0 /\ now <= until[x]
\* A claim that has not passed its deadline is still the slot's claim.
NoEarlyTakeover == \A x \in Agents : Running(x) => held /\ generation = token[x]
\* Its holder finds only what that claim put in the slot.
OwnContent == \A x \in Agents : Running(x) => content = token[x]
OneRunningClaim == \A x, y \in Agents : Running(x) /\ Running(y) => x = y
\* What an agent believes about its deadline is never later than the record.
NoLateBelief == \A x \in Agents : token[x] # 0 /\ token[x] = generation => until[x] <= deadline
====
