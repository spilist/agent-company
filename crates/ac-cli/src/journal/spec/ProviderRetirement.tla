---- MODULE ProviderRetirement ----
EXTENDS Naturals

\* One registered provider session; retirement permanently fences both binding and hook
\* registration. Live receipts, pending claims/followups, and unconfirmed claims model
\* external facts observed inside the same retirement transaction.
CONSTANTS CheckRetired, CheckBusy, CheckUnknown
VARIABLES retired, wasRetired, current, liveReceipt, pendingClaim, pendingFollowup,
          unconfirmed, abandoned, unsafeReuse, unsafeRetire, silentAbandon
vars == <<retired, wasRetired, current, liveReceipt, pendingClaim, pendingFollowup,
          unconfirmed, abandoned, unsafeReuse, unsafeRetire, silentAbandon>>
Init == /\ retired = FALSE /\ wasRetired = FALSE /\ current = FALSE
        /\ liveReceipt = FALSE /\ pendingClaim = FALSE /\ pendingFollowup = FALSE
        /\ unconfirmed = FALSE /\ abandoned = FALSE /\ unsafeReuse = FALSE
        /\ unsafeRetire = FALSE /\ silentAbandon = FALSE
Bind == /\ ~current /\ (CheckRetired => ~retired)
        /\ current' = TRUE /\ unsafeReuse' = (unsafeReuse \/ retired)
        /\ UNCHANGED <<retired, wasRetired, liveReceipt, pendingClaim, pendingFollowup, unconfirmed, abandoned, unsafeRetire, silentAbandon>>
Unbind == /\ current /\ current' = FALSE
          /\ UNCHANGED <<retired, wasRetired, liveReceipt, pendingClaim, pendingFollowup, unconfirmed, abandoned, unsafeReuse, unsafeRetire, silentAbandon>>
RegisterTool == /\ ~liveReceipt /\ (CheckRetired => ~retired)
                /\ liveReceipt' = TRUE /\ unsafeReuse' = (unsafeReuse \/ retired)
                /\ UNCHANGED <<retired, wasRetired, current, pendingClaim, pendingFollowup, unconfirmed, abandoned, unsafeRetire, silentAbandon>>
CloseTool == /\ liveReceipt /\ liveReceipt' = FALSE
             /\ UNCHANGED <<retired, wasRetired, current, pendingClaim, pendingFollowup, unconfirmed, abandoned, unsafeReuse, unsafeRetire, silentAbandon>>
ChangePending(c, f, u) == /\ ~retired /\ c \in BOOLEAN /\ f \in BOOLEAN /\ u \in BOOLEAN
                          /\ pendingClaim' = c /\ pendingFollowup' = f /\ unconfirmed' = u
                          /\ UNCHANGED <<retired, wasRetired, current, liveReceipt, abandoned, unsafeReuse, unsafeRetire, silentAbandon>>
Retire(abandon) == /\ ~retired /\ abandon \in BOOLEAN
  /\ (CheckBusy => (~current /\ ~liveReceipt /\ ~pendingClaim /\ ~pendingFollowup))
  /\ (CheckUnknown => (~unconfirmed \/ abandon))
  /\ retired' = TRUE /\ wasRetired' = TRUE /\ abandoned' = (unconfirmed /\ abandon)
  /\ unsafeRetire' = (unsafeRetire \/ current \/ liveReceipt \/ pendingClaim \/ pendingFollowup)
  /\ silentAbandon' = (silentAbandon \/ (unconfirmed /\ ~abandon))
  /\ UNCHANGED <<current, liveReceipt, pendingClaim, pendingFollowup, unconfirmed, unsafeReuse>>
\* A replay of the identical retirement request observes the existing tombstone.
Replay == /\ retired /\ UNCHANGED vars
Next == Bind \/ Unbind \/ RegisterTool \/ CloseTool \/ (\E c,f,u \in BOOLEAN : ChangePending(c,f,u)) \/ (\E abandon \in BOOLEAN : Retire(abandon)) \/ Replay
Spec == Init /\ [][Next]_vars
NoReuseAfterRetirement == ~unsafeReuse
NeverUnretire == wasRetired => retired
RetireOnlyWhenIdle == ~unsafeRetire
NoSilentUnconfirmed == ~silentAbandon
====
