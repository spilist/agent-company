import Lean

namespace AcRotation

/-- The controller counts silence only while it was itself up. A pass that finds its previous
pass more than `gapMs` ago starts observing again now; a short restart keeps the running
observation, so frequent installs never postpone it. A first pass reads its previous pass as 0. -/
def observingSince (aliveMs sinceMs nowMs gapMs : Nat) : Nat :=
  if nowMs - aliveMs ≤ gapMs then sinceMs else nowMs

theorem an_outage_restarts_observation (alive since nowMs gapMs : Nat)
    (outage : gapMs < nowMs - alive) : observingSince alive since nowMs gapMs = nowMs := by
  simp [observingSince]
  omega

theorem a_short_restart_keeps_observing (alive since nowMs gapMs : Nat)
    (short : nowMs - alive ≤ gapMs) : observingSince alive since nowMs gapMs = since := by
  simp [observingSince, short]

/-- A holder of work is silent only when the controller heard nothing from it for the whole
threshold and observed for at least that long. -/
def holderSilent (heardMs sinceMs nowMs thresholdMs : Nat) : Bool :=
  thresholdMs ≤ nowMs - heardMs && thresholdMs ≤ nowMs - sinceMs

theorem a_holder_heard_within_the_threshold_keeps_its_work (heard since nowMs threshold : Nat)
    (recent : nowMs - heard < threshold) : holderSilent heard since nowMs threshold = false := by
  simp [holderSilent]
  omega

theorem silence_before_observation_never_counts (heard since nowMs threshold : Nat)
    (fresh : nowMs - since < threshold) : holderSilent heard since nowMs threshold = false := by
  simp [holderSilent]
  omega

theorem silent_after_the_threshold (heard since nowMs threshold : Nat) (positive : 0 < threshold) :
    holderSilent heard since nowMs threshold = true ↔
      heard + threshold ≤ nowMs ∧ since + threshold ≤ nowMs := by
  simp [holderSilent]
  omega

end AcRotation
