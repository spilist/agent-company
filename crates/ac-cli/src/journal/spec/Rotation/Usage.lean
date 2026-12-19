import Lean

namespace AcRotation

/-- Whether a skip entry reaches HOST: an entry without a host scope reaches every machine and a
scoped one only the machine it names. -/
def skipCovers (scope : Option String) (host : String) : Bool := scope == none || scope == some host

theorem an_unscoped_skip_covers_every_host (host : String) : skipCovers none host = true := by
  simp [skipCovers]

theorem a_scoped_skip_covers_only_its_host (named host : String) :
    skipCovers (some named) host = true ↔ named = host := by
  simp [skipCovers]

inductive UsageRole where
  | main | worker | subagent | unknown
  deriving DecidableEq, Repr

def usageRole (child main work : Bool) : UsageRole :=
  if child then .subagent else if main then .main else if work then .worker else .unknown

theorem registered_child_counted_once (main work : Bool) :
    usageRole true main work = .subagent := by simp [usageRole]

/-- A registered descendant cannot supply its own authority to its starter. -/
def usageOwner (child resolved main work starterMain starterWork : Bool) : UsageRole :=
  if !resolved then .unknown
  else if child then usageRole false starterMain starterWork
  else usageRole false main work

theorem child_owner_ignores_direct_grants (main work sm sw : Bool) :
    usageOwner true true main work sm sw = usageRole false sm sw := by
  simp [usageOwner]

theorem unresolved_owner (child main work sm sw : Bool) :
    usageOwner child false main work sm sw = .unknown := by
  simp [usageOwner]

/-- A main tenure or work grant covers an observation from its start up to,
but not at, its end. Enrollment without a tenure covers nothing. -/
def heldAt (start observed : Nat) (finish : Option Nat) : Bool :=
  start ≤ observed && !finish.any (· ≤ observed)

theorem not_held_before_start (start observed : Nat) (finish : Option Nat)
    (h : observed < start) : heldAt start observed finish = false := by
  simp [heldAt]; omega

theorem not_held_after_revocation (start observed finish : Nat) (h : finish ≤ observed) :
    heldAt start observed (some finish) = false := by
  simp [heldAt, h]

theorem handoff_has_one_holder (start handoff observed : Nat) (finish : Option Nat) :
    (heldAt start observed (some handoff) && heldAt handoff observed finish) = false := by
  cases finish <;> simp [heldAt] <;> omega

def advances (previous sample : Nat) : Bool := previous < sample

theorem no_replay (previous sample : Nat) (h : sample ≤ previous) :
    advances previous sample = false := by simp [advances]; omega

def comparableWeek (start finish reset nextReset : Nat) : Bool :=
  advances start finish && reset == nextReset && finish < reset

theorem reset_breaks_delta (start finish reset nextReset : Nat) (h : reset ≠ nextReset) :
    comparableWeek start finish reset nextReset = false := by simp [comparableWeek, h]

def tokenDelta (previous sample : Nat) : Nat := sample - previous

theorem replay_adds_nothing (previous sample : Nat) :
    tokenDelta (max previous sample) sample = 0 := by unfold tokenDelta; omega

def freshInput (inputs reads : Nat) : Nat := inputs - reads

theorem cache_is_disjoint (inputs reads : Nat) (h : reads ≤ inputs) :
    freshInput inputs reads + reads = inputs := by unfold freshInput; omega

/-- A gap consumes its baseline. The first complete sample past the high mark only
re-establishes the baseline for that counter; an equal one may be a replay. -/
def comparableCounter (previous sample : Nat) (known present : Bool) : Bool :=
  known && present && previous ≤ sample

theorem gap_cannot_charge_previous_period (previous sample : Nat) (present : Bool) :
    comparableCounter previous sample false present = false := by simp [comparableCounter]

def productChange (accepted linked installed passed evidence unique : Bool) : Bool :=
  accepted && linked && installed && passed && evidence && unique

theorem no_credit_for_repeat_or_uninstalled (accepted linked installed passed evidence unique : Bool)
    (excluded : unique = false ∨ installed = false) :
    productChange accepted linked installed passed evidence unique = false := by
  rcases excluded with h | h <;> simp [productChange, h]


/-- A verified delivered change needs independent acceptance, linked landing, review and gate
evidence, consumer confirmation with a nonblank observation, and a single delivery key. The
consumer's product marker is not required; it only names the product outcome in `namedChange`. -/
def verifiedChange (accepted linked reviewed passed confirmed unique : Bool) : Bool :=
  accepted && linked && reviewed && passed && confirmed && unique

theorem unmarked_delivery_counts (accepted linked reviewed passed confirmed unique : Bool) :
    verifiedChange accepted linked reviewed passed confirmed unique = true ↔
      accepted = true ∧ linked = true ∧ reviewed = true ∧ passed = true ∧
      confirmed = true ∧ unique = true := by
  simp [verifiedChange, and_assoc]

def namedChange (verified named : Bool) : Bool := verified && named

theorem named_change_requires_verified (verified named : Bool) :
    namedChange verified named = true ↔ verified = true ∧ named = true := by
  cases verified <;> cases named <;> simp [namedChange]



def readingFresh (atMs nowMs : Nat) (reset : Option Nat) : Bool :=
  nowMs - atMs ≤ 1200000 && atMs - nowMs ≤ 120000 && !reset.any (· ≤ nowMs)

theorem reading_fresh_iff (atMs nowMs : Nat) (reset : Option Nat) :
    readingFresh atMs nowMs reset = true ↔
      nowMs ≤ atMs + 1200000 ∧ atMs ≤ nowMs + 120000 ∧ ∀ t ∈ reset, nowMs < t := by
  cases reset <;> simp [readingFresh] <;> omega

/-- After an observed free-limit 429, a running automatic OpenCode worker may continue on
its paired Go model only when the start opened Go and the current Go reading is fresh
and positive for the same login. -/
def freeLimitFallback (freeLimit entryGo positive : Bool) (atMs nowMs : Nat)
    (reset : Option Nat) : Bool :=
  freeLimit && entryGo && positive && readingFresh atMs nowMs reset

theorem free_limit_fallback_iff (freeLimit entryGo positive : Bool)
    (atMs nowMs : Nat) (reset : Option Nat) :
    freeLimitFallback freeLimit entryGo positive atMs nowMs reset = true ↔
      freeLimit = true ∧ entryGo = true ∧ positive = true ∧
      nowMs ≤ atMs + 1200000 ∧ atMs ≤ nowMs + 120000 ∧ ∀ t ∈ reset, nowMs < t := by
  simp [freeLimitFallback, reading_fresh_iff, and_assoc]

/-- A visible free-limit 429 on the current UTC day removes the free route from
selection; the paired Go route can still be chosen only with a positive Go reading. -/
def freeRouteAvailable (pair freeExhausted : Bool) : Bool :=
  pair && !freeExhausted

theorem free_route_available_iff (pair freeExhausted : Bool) :
    freeRouteAvailable pair freeExhausted = true ↔
      pair = true ∧ freeExhausted = false := by
  cases pair <;> cases freeExhausted <;> simp [freeRouteAvailable]

/-- When today's free route is known exhausted, an entry that verified the Go fallback
starts on the Go model instead of the free model. -/
def goFirst (freeExhausted fallback : Bool) : Bool :=
  freeExhausted && fallback

theorem go_first_iff (freeExhausted fallback : Bool) :
    goFirst freeExhausted fallback = true ↔
      freeExhausted = true ∧ fallback = true := by
  cases freeExhausted <;> cases fallback <;> simp [goFirst]

end AcRotation
