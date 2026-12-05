namespace AcJournal

inductive Phase where
  | ready | running | waiting | reported | accepted | cancelled
  deriving Repr, DecidableEq, BEq, ReflBEq, LawfulBEq

inductive Action where
  | claim | report | wait | accept | reject | cancel | revise
  deriving Repr, DecidableEq, BEq, ReflBEq, LawfulBEq

inductive Guard where
  | mission | owner | consumer | report | evidence
  deriving Repr, DecidableEq, BEq, ReflBEq, LawfulBEq

structure Rule where
  action : Action
  phases : List Phase
  into : Phase
  guards : List Guard
  revision : Bool := false
  generation : Bool := false
  clearOwner : Bool := false

def rule : Action → Rule
  | .claim => ⟨.claim, [.ready], .running, [.mission], false, true, false⟩
  | .report => ⟨.report, [.running, .waiting, .reported], .reported, [.mission, .owner, .evidence], false, false, false⟩
  | .wait => ⟨.wait, [.running, .waiting, .reported], .waiting, [.mission, .owner], false, false, false⟩
  | .accept => ⟨.accept, [.reported], .accepted, [.mission, .consumer, .report, .evidence], false, false, false⟩
  | .reject => ⟨.reject, [.reported], .ready, [.mission, .consumer, .report, .evidence], false, false, true⟩
  | .cancel => ⟨.cancel, [.ready, .running, .waiting, .reported], .cancelled, [.mission], false, false, true⟩
  | .revise => ⟨.revise, [.ready, .running, .waiting, .reported, .accepted, .cancelled], .ready, [.mission], true, false, true⟩

def actions : List Action := [.claim, .report, .wait, .accept, .reject, .cancel, .revise]
def phases : List Phase := [.ready, .running, .waiting, .reported, .accepted, .cancelled]
def rules := actions.map rule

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

def allowed (s : State) (i : Input) : Bool :=
  s.revision == i.revision && s.generation == i.generation &&
  (rule i.action).phases.contains s.phase && (rule i.action).guards.all i.facts

def advance (s : State) (action : Action) : State :=
  let r := rule action
  ⟨r.into, s.revision + (if r.revision then 1 else 0),
    s.generation + (if r.generation then 1 else 0)⟩

def step (s : State) (i : Input) : Option State :=
  if allowed s i then some (advance s i.action) else none

theorem successful_step_has_current_tokens (s next : State) (i : Input)
    (h : step s i = some next) : s.revision = i.revision ∧ s.generation = i.generation := by
  by_cases permitted : allowed s i = true
  · simp only [allowed, Bool.and_eq_true_iff, beq_iff_eq] at permitted
    exact ⟨permitted.1.1.1, permitted.1.1.2⟩
  · simp [step, permitted] at h

theorem successful_step_checks_every_guard (s next : State) (i : Input)
    (h : step s i = some next) (g : Guard) (required : g ∈ (rule i.action).guards) :
    i.facts g = true := by
  by_cases permitted : allowed s i = true
  · have checks := (Bool.and_eq_true_iff.mp permitted).2
    exact List.all_eq_true.mp checks g required
  · simp [step, permitted] at h

theorem cancelled_cannot_accept (revision generation : Nat) (facts : Guard → Bool) :
    step ⟨.cancelled, revision, generation⟩ ⟨.accept, revision, generation, facts⟩ = none := by
  simp [step, allowed, rule]

theorem waiting_cannot_accept (revision generation : Nat) (facts : Guard → Bool) :
    step ⟨.waiting, revision, generation⟩ ⟨.accept, revision, generation, facts⟩ = none := by
  simp [step, allowed, rule]

theorem claim_progress (revision generation : Nat) (facts : Guard → Bool)
    (mission : facts .mission = true) :
    step ⟨.ready, revision, generation⟩ ⟨.claim, revision, generation, facts⟩ =
      some ⟨.running, revision, generation + 1⟩ := by
  simp [step, allowed, advance, rule, mission]

theorem two_claims_cannot_share_a_generation (revision generation : Nat) (facts : Guard → Bool)
    (mission : facts .mission = true) :
    (step ⟨.ready, revision, generation⟩ ⟨.claim, revision, generation, facts⟩).bind
      (fun s => step s ⟨.claim, revision, generation, facts⟩) = none := by
  rw [claim_progress _ _ _ mission]
  simp [step, allowed]

theorem revision_reopens (s : State) (facts : Guard → Bool) (mission : facts .mission = true) :
    step s ⟨.revise, s.revision, s.generation, facts⟩ =
      some ⟨.ready, s.revision + 1, s.generation⟩ := by
  cases s with
  | mk phase revision generation =>
    cases phase <;> simp [step, allowed, advance, rule, mission]

theorem acceptance_progress (revision generation : Nat) (facts : Guard → Bool)
    (mission : facts .mission = true) (consumer : facts .consumer = true)
    (report : facts .report = true) (evidence : facts .evidence = true) :
    step ⟨.reported, revision, generation⟩ ⟨.accept, revision, generation, facts⟩ =
      some ⟨.accepted, revision, generation⟩ := by
  simp [step, allowed, advance, rule, mission, consumer, report, evidence]

end AcJournal
