import Lean

namespace AcWorkspace

/-- Main can record a unique literal choice. Installation shorthand needs the single
installation choice on a reported task and its Hold alternative. -/
def recognizes (body choice : String) (unique install reported binary : Bool) : Bool :=
  unique && (!install || reported) && (body == choice || (install && binary && body == "설치 승인"))

theorem shorthand_needs_a_single_installation_on_a_report (body choice : String)
    (unique install reported binary : Bool) (different : body ≠ choice)
    (h : recognizes body choice unique install reported binary = true) :
    unique ∧ install ∧ reported ∧ binary := by
  simp [recognizes, different] at h
  grind

/-- For ordinary choices, main may explain a clear paraphrase but cannot override
a literal choice. Open questions take the commander's words unchanged. -/
def interpretedAnswer (verbatim noOptions unique literal installation explained : Bool) : Bool :=
  !installation && ((noOptions && verbatim) || (unique && !literal && explained))

theorem interpretation_never_authorizes_installation
    (verbatim noOptions unique literal explained : Bool) :
    interpretedAnswer verbatim noOptions unique literal true explained = false := by
  simp [interpretedAnswer]

theorem interpretation_cannot_overrule_a_literal_choice
    (verbatim unique installation explained : Bool) :
    interpretedAnswer verbatim false unique true installation explained = false := by
  simp [interpretedAnswer]

/-- Accept a question about the open decision only when its full subject and
predicate match. Partial matches, extra sentences and conditions fail closed. -/
def koreanStatus (subject predicate : String) : Bool :=
  (subject == "결정" || subject == "결정이") &&
  (predicate == "안없어지지?" || predicate == "안사라지지?" || predicate == "아직열려있나요?")

def englishStatus (subject predicate : String) : Bool :=
  (subject == "why is this decision" || subject == "why is the decision") &&
  (predicate == "open?" || predicate == "pending?")

def statusFollowup (status approved binary explained : Bool) : Bool :=
  status && approved && binary && explained

theorem followup_cannot_supply_approval (status approved binary explained : Bool)
    (h : statusFollowup status approved binary explained = true) :
    approved ∧ binary ∧ explained := by
  simp [statusFollowup] at h
  grind

end AcWorkspace
