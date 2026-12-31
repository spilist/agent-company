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
main, so its seat follows the role to the live main, else to the active stand-in while main is
vacant; any other consumer keeps its own seat. -/
def judgeSeat (named : String) (held : Bool) (live standIn : Option String) : Option String :=
  if held then
    match live with
    | some main => some main
    | none =>
      match standIn with
      | some standIn => some standIn
      | none => none
  else some named

/-- Whether the actor may assess a report. If the named consumer held main (`held`), the live
main (`live`) or the active stand-in during a vacancy (`standIn`) judges. Otherwise only the
named consumer (`named`) judges. An actor that delivered the report (`reporter`) may judge it
only as the named consumer. An active stand-in never judges its own report, even when named. -/
def judges (named held live reporter standIn : Bool) : Bool :=
  if held then (live && (named || !reporter)) || (!live && standIn && !reporter)
  else named && !(standIn && reporter)

theorem a_consumer_that_never_held_main_judges_alone_without_a_stand_in (named live reporter : Bool) :
    judges named false live reporter false = named := by simp [judges]

theorem a_former_main_never_judges_without_a_stand_in (named reporter : Bool) :
    judges named true false reporter false = false := by simp [judges]

theorem the_live_main_inherits_the_seat_of_a_former_main :
    judges false true true false false = true := by decide

theorem the_live_main_judges_its_own_report_only_when_named (named : Bool) :
    judges named true true true false = named := by simp [judges]

theorem a_stand_in_judges_another_report_when_named_or_inheriting_main (named held : Bool) :
    judges named held false false true = (named || held) := by cases held <;> simp [judges]

theorem a_stand_in_never_judges_its_own_report (named held : Bool) :
    judges named held false true true = false := by cases held <;> simp [judges]

theorem whoever_judges_holds_the_seat (actor named : String) (held reporter : Bool)
    (live standIn : Option String)
    (disjoint : standIn = some actor → live = none)
    (h : judges (actor == named) held (live == some actor) reporter (standIn == some actor) = true) :
    judgeSeat named held live standIn = some actor := by
  cases held <;> cases live <;> cases standIn <;> simp_all [judges, judgeSeat]

theorem a_stand_in_holds_the_seat_for_a_former_main_report :
    judges false true false false true = true ∧ judgeSeat "former" true none (some "grok") = some "grok" := by decide

theorem a_returning_main_takes_the_seat_from_the_stand_in :
    judges false true true false false = true ∧ judgeSeat "former" true (some "main") (some "grok") = some "main" := by decide

theorem a_vacant_main_seat_has_no_judge (named : String) :
    judgeSeat named true none none = none := by simp [judgeSeat]

theorem a_vacant_main_seat_goes_to_the_stand_in (named standIn : String) :
    judgeSeat named true none (some standIn) = some standIn := by simp [judgeSeat]

/-- The session a view names as judge: the seat's holder, and the named consumer while nobody can
judge from the seat, which the pulse marks as a former main: the main seat is vacant without a
stand-in, or the live main delivered the report itself (`own`). -/
def shownJudge (named : String) (held own : Bool) (live standIn : Option String) : String :=
  if held && !own then
    match live with
    | some main => main
    | none =>
      match standIn with
      | some standIn => standIn
      | none => named
  else named

theorem a_view_names_the_holder_of_the_seat (named seat : String) (held : Bool)
    (live standIn : Option String) (h : judgeSeat named held live standIn = some seat) :
    shownJudge named held false live standIn = seat := by
  cases held <;> cases live <;> cases standIn <;> simp_all [judgeSeat, shownJudge]

theorem a_view_never_names_a_main_for_its_own_report (named : String) (held : Bool)
    (live standIn : Option String) : shownJudge named held true live standIn = named := by
  simp [AcWorkspace.shownJudge]

/-- Whether a recorded assessment was made from the task's judging seat, read after the fact:
`same`: its judge is the consumer the task names; `held`: that consumer held the main role;
`judgeHeld`: so did the judge; `judgeStandIn`: the judge held a stand_in grant. The guard admitted
the judge when it assessed. -/
def seated (same held judgeHeld judgeStandIn : Bool) : Bool :=
  same || (held && (judgeHeld || judgeStandIn))

theorem whoever_judged_was_seated (named held reporter : Bool)
    (h : judges named held true reporter false = true ∨ judges named held false reporter false = true) :
    seated named held true false = true := by grind [AcWorkspace.judges, AcWorkspace.seated]

theorem a_stand_in_who_judged_a_former_main_report_is_seated :
    seated false true false true = true := by decide

theorem a_stand_in_outside_the_role_is_not_seated :
    seated false false false true = false := by decide

theorem a_stand_in_judging_a_former_main_report_is_seated (named held reporter : Bool)
    (h : judges named held false reporter true = true) :
    seated named held false true = true := by grind [AcWorkspace.judges, AcWorkspace.seated]

theorem a_judge_outside_the_role_is_seated_only_when_named (held judgeStandIn : Bool)
    (h : judgeStandIn = false) : seated false held false judgeStandIn = false := by simp [seated, h]

/-- Each exact completion can age into one alert. Resumption or a limit closes it. -/
inductive Idle where
  | observed | alert | closed
  deriving Repr, DecidableEq

end AcWorkspace
