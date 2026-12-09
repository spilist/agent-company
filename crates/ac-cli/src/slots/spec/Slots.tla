---- MODULE Slots ----
EXTENDS Naturals, SlotsRules

\* One slot and two agents; Step comes from the Lean definition.
\* An agent keeps the token of its claim and writes into the slot until it stops. It may stop
\* without releasing and release later, after someone else has released its claim from the list
\* and the slot has been claimed again. Releasing a claim whose holder still writes is outside
\* the model. FreeOnly and TokenRequired are TRUE in the implementation.
CONSTANTS Claims, FreeOnly, TokenRequired
Agents == {"a", "b"}

VARIABLES held, generation, token, active, content
vars == <<held, generation, token, active, content>>

Init == /\ held = FALSE
        /\ generation = 0
        /\ token = [x \in Agents |-> 0]
        /\ active = [x \in Agents |-> FALSE]
        /\ content = 0

Take(x) == /\ token[x] = 0 /\ generation < Claims
           /\ FreeOnly => Step(held, FALSE, "claim") = "held"
           /\ held' = TRUE
           /\ generation' = generation + 1
           /\ token' = [token EXCEPT ![x] = generation + 1]
           /\ active' = [active EXCEPT ![x] = TRUE]
           /\ content' = generation + 1

Write(x) == /\ active[x]
            /\ content' = token[x]
            /\ UNCHANGED <<held, generation, token, active>>

Stop(x) == /\ active' = [active EXCEPT ![x] = FALSE]
           /\ UNCHANGED <<held, generation, token, content>>

\* A refused release still ends the agent's own use of the slot.
Release(x) == /\ token[x] # 0
              /\ held' = IF Step(held, token[x] = generation \/ ~TokenRequired, "release") = "free"
                         THEN FALSE ELSE held
              /\ token' = [token EXCEPT ![x] = 0]
              /\ active' = [active EXCEPT ![x] = FALSE]
              /\ UNCHANGED <<generation, content>>

\* Someone reads the current token from the list and releases a claim whose holder has stopped.
Evict == /\ \A x \in Agents : ~(active[x] /\ token[x] = generation)
         /\ Step(held, TRUE, "release") = "free"
         /\ held' = FALSE
         /\ UNCHANGED <<generation, token, active, content>>

Next == Evict \/ \E x \in Agents : Take(x) \/ Write(x) \/ Stop(x) \/ Release(x)
Spec == Init /\ [][Next]_vars

\* A claim in use is still the slot's claim.
NoTakeover == \A x \in Agents : active[x] => held /\ generation = token[x]
\* Its holder finds only what that claim put in the slot.
OwnContent == \A x \in Agents : active[x] => content = token[x]
====
