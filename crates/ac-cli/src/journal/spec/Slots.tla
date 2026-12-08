---- MODULE Slots ----
EXTENDS Naturals, SlotsRules

\* One slot, two agents and a clock. The lock file makes each action below one step.
\* An agent remembers the token and deadline of its own claim and writes into the slot
\* only while its own deadline has not passed; a lapsed holder that keeps writing is outside the model.
CONSTANTS Lease, End, Claims
Agents == {"a", "b"}

VARIABLES held, generation, deadline, now, token, until, content
vars == <<held, generation, deadline, now, token, until, content>>

Init == /\ held = FALSE
        /\ generation = 0
        /\ deadline = 0
        /\ now = 0
        /\ token = [x \in Agents |-> 0]
        /\ until = [x \in Agents |-> 0]
        /\ content = 0

Lapsed == deadline < now

\* Claiming empties the slot for the new claim before the claim is recorded.
Claim(x) == /\ token[x] = 0 /\ generation < Claims
            /\ Step(held, Lapsed, FALSE, "claim") = "held"
            /\ held' = TRUE
            /\ generation' = generation + 1
            /\ deadline' = now + Lease
            /\ token' = [token EXCEPT ![x] = generation + 1]
            /\ until' = [until EXCEPT ![x] = now + Lease]
            /\ content' = generation + 1
            /\ UNCHANGED now

Renew(x) == /\ token[x] # 0
            /\ Step(held, Lapsed, token[x] = generation, "renew") = "held"
            /\ deadline' = now + Lease
            /\ until' = [until EXCEPT ![x] = now + Lease]
            /\ UNCHANGED <<held, generation, now, token, content>>

\* A refused release still ends the agent's own use of the slot.
Release(x) == /\ token[x] # 0
              /\ held' = IF Step(held, Lapsed, token[x] = generation, "release") = "free" THEN FALSE ELSE held
              /\ token' = [token EXCEPT ![x] = 0]
              /\ UNCHANGED <<generation, deadline, now, until, content>>

Write(x) == /\ token[x] # 0 /\ now <= until[x]
            /\ content' = token[x]
            /\ UNCHANGED <<held, generation, deadline, now, token, until>>

Tick == /\ now < End
        /\ now' = now + 1
        /\ UNCHANGED <<held, generation, deadline, token, until, content>>

Next == Tick \/ \E x \in Agents : Claim(x) \/ Renew(x) \/ Release(x) \/ Write(x)
Spec == Init /\ [][Next]_vars

Running(x) == token[x] # 0 /\ now <= until[x]
\* A claim that has not passed its deadline is still the slot's claim.
NoEarlyTakeover == \A x \in Agents : Running(x) => held /\ generation = token[x]
\* Its holder finds only what that claim put in the slot.
OwnContent == \A x \in Agents : Running(x) => content = token[x]
OneRunningClaim == \A x, y \in Agents : Running(x) /\ Running(y) => x = y
====
