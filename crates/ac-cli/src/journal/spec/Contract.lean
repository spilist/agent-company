namespace AcJournal

inductive Phase where
  | ready | running | waiting | reported | accepted | cancelled
  deriving Repr, DecidableEq, BEq, ReflBEq, LawfulBEq

inductive Action where
  | claim | report | wait | accept | reject | cancel | revise | resume
  deriving Repr, DecidableEq, BEq, ReflBEq, LawfulBEq

inductive Guard where
  | mission | owner | consumer | report | evidence | counterexample | released | unheld
  deriving Repr, DecidableEq, BEq, ReflBEq, LawfulBEq

def addressed (observed : List String) (wrong : String) : Bool :=
  observed.contains wrong

def counterexamplesCovered (required observed : List String) : Bool :=
  !observed.isEmpty && required.all (addressed observed)

theorem each_counterexample_is_addressed (required observed : List String)
    (covered : counterexamplesCovered required observed = true) :
    observed ≠ [] ∧ ∀ wrong ∈ required, wrong ∈ observed := by
  simpa [counterexamplesCovered, addressed, List.all_eq_true] using covered

/-- A wait names the tasks it depends on. It is released exactly when it names at least one and each
named task is accepted now with the requirements, consumer and mission revision it had when named: a
later change of any, a rejection or a cancellation withdraws the release. -/
def prerequisitesMet (accepted : List Bool) : Bool :=
  !accepted.isEmpty && !accepted.contains false

theorem prerequisites_met_iff (accepted : List Bool) :
    prerequisitesMet accepted = true ↔ accepted ≠ [] ∧ ∀ a ∈ accepted, a = true := by
  cases accepted with
  | nil => simp [prerequisitesMet]
  | cons head tail =>
    simp only [prerequisitesMet, List.isEmpty_cons, ne_eq, reduceCtorEq, not_false_eq_true,
      true_and, Bool.not_eq_true', Bool.not_false, Bool.true_and]
    constructor
    · intro h a ha
      cases a
      · simp_all
      · rfl
    · intro h
      cases hc : (head :: tail).contains false
      · rfl
      · exfalso
        simp at hc
        simp_all

structure Rule where
  action : Action
  phases : List Phase
  into : Phase
  guards : List Guard
  revision : Bool := false
  generation : Bool := false
  clearOwner : Bool := false

def Action.rule : Action → Rule
  | .claim => ⟨.claim, [.ready], .running, [.mission], false, true, false⟩
  | .report => ⟨.report, [.running, .waiting, .reported], .reported, [.mission, .owner, .unheld, .evidence], false, false, false⟩
  | .wait => ⟨.wait, [.running, .waiting, .reported], .waiting, [.mission, .owner], false, false, false⟩
  | .accept => ⟨.accept, [.reported], .accepted, [.mission, .consumer, .report, .evidence, .counterexample], false, false, false⟩
  | .reject => ⟨.reject, [.reported], .ready, [.mission, .consumer, .report, .evidence], false, false, true⟩
  | .cancel => ⟨.cancel, [.ready, .running, .waiting, .reported], .cancelled, [.mission], false, false, true⟩
  | .revise => ⟨.revise, [.ready, .running, .waiting, .reported, .accepted, .cancelled], .ready, [.mission], true, false, true⟩
  | .resume => ⟨.resume, [.waiting], .running, [.mission, .released], false, true, false⟩

def actions : List Action := [.claim, .report, .wait, .accept, .reject, .cancel, .revise, .resume]
def phases : List Phase := [.ready, .running, .waiting, .reported, .accepted, .cancelled]
def rules := actions.map Action.rule

structure State where
  phase : Phase
  revision : Nat
  generation : Nat
  deriving Repr, DecidableEq

structure Input where
  action : Action
  revision : Nat
  generation : Nat
  facts : Guard → Bool

/-- The largest revision or generation the journal stores. -/
def limit : Nat := 18446744073709551615

/-- The number after a Action.rule has or has not advanced it; none when it has no next. -/
def bump (n : Nat) (advances : Bool) : Option Nat :=
  if advances then (if n < limit then some (n + 1) else none) else some n

def tokensMatch (s : State) (revision generation : Nat) : Bool :=
  s.revision == revision && s.generation == generation

def advance (s : State) (action : Action) : Option State :=
  match bump s.revision (Action.rule action).revision, bump s.generation (Action.rule action).generation with
  | some revision, some generation => some ⟨(Action.rule action).into, revision, generation⟩
  | _, _ => none

def allowed (s : State) (i : Input) : Bool :=
  tokensMatch s i.revision i.generation &&
  (Action.rule i.action).phases.contains s.phase && (Action.rule i.action).guards.all i.facts

def step (s : State) (i : Input) : Option State :=
  if allowed s i then advance s i.action else none

/-- Why a command is refused, in the order the journal says it. -/
inductive Refusal where
  | tokens | phase | guard (missing : Guard) | revision | generation
  deriving Repr, DecidableEq

def firstMissing (action : Action) (facts : Guard → Bool) : Option Guard :=
  (Action.rule action).guards.find? fun g => !facts g

def refusal (s : State) (action : Action) (matching : Bool) (missing : Option Guard) : Option Refusal :=
  if !matching then some .tokens
  else if !(Action.rule action).phases.contains s.phase then some .phase
  else match missing with
    | some missing => some (.guard missing)
    | none =>
      match bump s.revision (Action.rule action).revision, bump s.generation (Action.rule action).generation with
      | none, _ => some .revision
      | some _, none => some .generation
      | some _, some _ => none

theorem a_command_is_refused_exactly_when_it_takes_no_step (s : State) (i : Input) :
    refusal s i.action (tokensMatch s i.revision i.generation) (firstMissing i.action i.facts) = none ↔ (step s i).isSome = true := by
  unfold refusal firstMissing step allowed advance
  cases tokensMatch s i.revision i.generation <;> cases inside : (Action.rule i.action).phases.contains s.phase <;>
    cases found : (Action.rule i.action).guards.find? fun g => !i.facts g <;>
    cases bump s.revision (Action.rule i.action).revision <;> cases bump s.generation (Action.rule i.action).generation <;>
    simp_all [List.find?_eq_none] <;>
    exact ⟨_, List.mem_of_find?_eq_some found, by simpa using List.find?_some found⟩

theorem successful_step_has_current_tokens (s next : State) (i : Input)
    (h : step s i = some next) : s.revision = i.revision ∧ s.generation = i.generation := by
  by_cases permitted : allowed s i = true
  · simp only [allowed, tokensMatch, Bool.and_eq_true_iff, beq_iff_eq] at permitted
    exact ⟨permitted.1.1.1, permitted.1.1.2⟩
  · simp [step, permitted] at h

theorem successful_step_checks_every_guard (s next : State) (i : Input)
    (h : step s i = some next) (g : Guard) (required : g ∈ (Action.rule i.action).guards) :
    i.facts g = true := by
  by_cases permitted : allowed s i = true
  · have checks := (Bool.and_eq_true_iff.mp permitted).2
    exact List.all_eq_true.mp checks g required
  · simp [step, permitted] at h

theorem cancelled_cannot_accept (revision generation : Nat) (facts : Guard → Bool) :
    step ⟨.cancelled, revision, generation⟩ ⟨.accept, revision, generation, facts⟩ = none := by
  simp [step, allowed, Action.rule]

theorem waiting_cannot_accept (revision generation : Nat) (facts : Guard → Bool) :
    step ⟨.waiting, revision, generation⟩ ⟨.accept, revision, generation, facts⟩ = none := by
  simp [step, allowed, Action.rule]

theorem claim_progress (revision generation : Nat) (facts : Guard → Bool)
    (mission : facts .mission = true) (room : generation < limit) :
    step ⟨.ready, revision, generation⟩ ⟨.claim, revision, generation, facts⟩ =
      some ⟨.running, revision, generation + 1⟩ := by
  simp [step, allowed, tokensMatch, advance, bump, Action.rule, mission, room]

theorem two_claims_cannot_share_a_generation (revision generation : Nat) (facts : Guard → Bool)
    (mission : facts .mission = true) (room : generation < limit) :
    (step ⟨.ready, revision, generation⟩ ⟨.claim, revision, generation, facts⟩).bind
      (fun s => step s ⟨.claim, revision, generation, facts⟩) = none := by
  rw [claim_progress _ _ _ mission room]
  simp [step, allowed, tokensMatch]

theorem a_held_wait_cannot_report (s : State) (facts : Guard → Bool) (held : facts .unheld = false) :
    step s ⟨.report, s.revision, s.generation, facts⟩ = none := by
  simp [step, allowed, Action.rule, held]

theorem resume_needs_release (revision generation : Nat) (facts : Guard → Bool)
    (unreleased : facts .released = false) :
    step ⟨.waiting, revision, generation⟩ ⟨.resume, revision, generation, facts⟩ = none := by
  simp [step, allowed, Action.rule, unreleased]

theorem only_waiting_work_resumes (s : State) (facts : Guard → Bool) (h : s.phase ≠ .waiting) :
    step s ⟨.resume, s.revision, s.generation, facts⟩ = none := by
  cases s with
  | mk phase revision generation => cases phase <;> simp_all [step, allowed, Action.rule]

theorem resume_progress (revision generation : Nat) (facts : Guard → Bool)
    (mission : facts .mission = true) (released : facts .released = true) (room : generation < limit) :
    step ⟨.waiting, revision, generation⟩ ⟨.resume, revision, generation, facts⟩ =
      some ⟨.running, revision, generation + 1⟩ := by
  simp [step, allowed, tokensMatch, advance, bump, Action.rule, mission, released, room]

theorem two_resumes_cannot_share_a_generation (revision generation : Nat) (facts : Guard → Bool)
    (mission : facts .mission = true) (released : facts .released = true) (room : generation < limit) :
    (step ⟨.waiting, revision, generation⟩ ⟨.resume, revision, generation, facts⟩).bind
      (fun s => step s ⟨.resume, revision, generation, facts⟩) = none := by
  rw [resume_progress _ _ _ mission released room]
  simp [step, allowed, tokensMatch]

theorem revision_reopens (s : State) (facts : Guard → Bool) (mission : facts .mission = true)
    (room : s.revision < limit) :
    step s ⟨.revise, s.revision, s.generation, facts⟩ =
      some ⟨.ready, s.revision + 1, s.generation⟩ := by
  cases s with
  | mk phase revision generation =>
    cases phase <;> simp_all [step, allowed, tokensMatch, advance, bump, Action.rule]

/-- A number at the limit is never advanced past it: it has no next, so the command is refused. -/
theorem an_advanced_number_stays_within_the_limit (n next : Nat) (h : bump n true = some next) :
    next ≤ limit := by
  simp only [bump, ite_true] at h
  split at h <;> simp_all
  omega

theorem acceptance_progress (revision generation : Nat) (facts : Guard → Bool)
    (mission : facts .mission = true) (consumer : facts .consumer = true)
    (report : facts .report = true) (evidence : facts .evidence = true)
    (counterexample : facts .counterexample = true) :
    step ⟨.reported, revision, generation⟩ ⟨.accept, revision, generation, facts⟩ =
      some ⟨.accepted, revision, generation⟩ := by
  simp [step, allowed, tokensMatch, advance, bump, Action.rule, mission, consumer, report, evidence, counterexample]

end AcJournal
