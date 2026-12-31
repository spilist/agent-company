/-! Who holds delegated authority, and who judges a delivered report when the main role changes hands. Emitted from
`Workspace.lean`; the bind history supplies who held main and who holds it now, and these rules
decide. -/
namespace AcWorkspace

def granted (actor scope capability revoked : Bool) : Bool := actor && scope && capability && !revoked

def commissioned (actor scope capability revoked generation enrolled : Bool) : Bool :=
  granted actor scope capability revoked && generation && enrolled

theorem replaced_binding_denied (actor scope capability revoked enrolled : Bool) :
    commissioned actor scope capability revoked false enrolled = false := by simp [commissioned]

theorem revoked_commission_denied (actor scope capability generation enrolled : Bool) :
    commissioned actor scope capability true generation enrolled = false := by simp [commissioned, granted]

/-- The session whose turn it is to judge a report. A consumer that held the main role was named as
main, so its seat follows the role to the live main and is vacant while no main is bound; any other
consumer keeps its own seat. -/
def judgeSeat (named : String) (held : Bool) (live : Option String) : Option String :=
  if held then live else some named

/-- Whether the actor may assess a report. `named`: the actor is the consumer the task names;
`held`: that consumer held the main role; `live`: the actor is the live main; `reporter`: the actor
delivered the report. A main that inherits the seat never judges its own report. -/
def judges (named held live reporter : Bool) : Bool :=
  if held then live && (named || !reporter) else named

theorem a_consumer_that_never_held_main_judges_alone (named live reporter : Bool) :
    judges named false live reporter = named := by simp [judges]

theorem a_former_main_never_judges (named reporter : Bool) :
    judges named true false reporter = false := by simp [judges]

theorem the_live_main_inherits_the_seat_of_a_former_main :
    judges false true true false = true := by decide

theorem an_inherited_seat_never_judges_its_own_report :
    judges false true true true = false := by decide

theorem only_the_named_consumer_or_the_live_main_judges (named held live reporter : Bool)
    (h : judges named held live reporter = true) : named = true ∨ (held = true ∧ live = true) := by grind [AcWorkspace.judges]

theorem whoever_judges_holds_the_seat (actor named : String) (held reporter : Bool)
    (live : Option String)
    (h : judges (actor == named) held (live == some actor) reporter = true) :
    judgeSeat named held live = some actor := by
  cases held <;> simp_all [judges, judgeSeat]

theorem a_vacant_main_seat_has_no_judge (named : String) :
    judgeSeat named true none = none := by simp [judgeSeat]

/-- The session a view names as judge: the seat's holder, and the named consumer while nobody can
judge from the seat, which the pulse marks as a former main: the main seat is vacant, or the live
main delivered the report itself (`own`). -/
def shownJudge (named : String) (held own : Bool) (live : Option String) : String :=
  if held && !own then (match live with | some main => main | none => named) else named

theorem a_view_names_the_holder_of_the_seat (named seat : String) (held : Bool)
    (live : Option String) (h : judgeSeat named held live = some seat) :
    shownJudge named held false live = seat := by
  cases held <;> cases live <;> simp_all [judgeSeat, shownJudge]

theorem a_view_never_names_a_main_for_its_own_report (named : String) (held : Bool)
    (live : Option String) : shownJudge named held true live = named := by simp [AcWorkspace.shownJudge]

/-- Whether a recorded assessment was made from the task's judging seat, read after the fact:
`same`: its judge is the consumer the task names; `held`: that consumer held the main role;
`judgeHeld`: so did the judge. The guard admitted the judge when it assessed. -/
def seated (same held judgeHeld : Bool) : Bool := same || (held && judgeHeld)

theorem whoever_judged_was_seated (named held reporter : Bool)
    (h : judges named held true reporter = true ∨ judges named held false reporter = true) :
    seated named held true = true := by grind [AcWorkspace.judges, AcWorkspace.seated]

theorem a_judge_outside_the_role_is_seated_only_when_named (held : Bool) :
    seated false held false = false := by simp [seated]

/-- Each exact completion can age into one alert. Resumption or a limit closes it. -/
inductive Idle where
  | observed | alert | closed
  deriving Repr, DecidableEq

/-- A command updates an operator's intent for one logical route. Forgetting
leaves that route unknown rather than granting permission to contact it. -/
inductive RouteEdit where
  | active | paused | forget | reconfirmActive | reconfirmPaused
  deriving Repr, DecidableEq

/-- `none` means no intent is stored; it never means active. -/
def routeDesired : RouteEdit → Option Bool
  | .active => some false
  | .paused => some true
  | .forget => none
  | .reconfirmActive => some false
  | .reconfirmPaused => some true

/-- Only an explicit active intent may authorize a new reservation. -/
def routeAllows (paused : Option Bool) : Bool :=
  match paused with | some value => !value | none => false

theorem unknown_route_does_not_allow_a_start : routeAllows none = false := rfl
theorem forgotten_route_is_unknown : routeDesired .forget = none := rfl
theorem paused_route_stays_paused : routeDesired .paused = some true := rfl

end AcWorkspace
