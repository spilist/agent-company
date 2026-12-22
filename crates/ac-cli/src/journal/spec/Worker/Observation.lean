import Lean

namespace AcWorker

def loadAdmits (loadPerMille : Nat) : Bool := loadPerMille ≤ 2000
theorem load_admits_iff (loadPerMille : Nat) :
    loadAdmits loadPerMille = true ↔ loadPerMille ≤ 2000 := by simp [loadAdmits]
def loadFresh (ageMs aheadMs : Nat) : Bool := ageMs ≤ 60000 && aheadMs ≤ 120000
theorem load_fresh_iff (ageMs aheadMs : Nat) :
    loadFresh ageMs aheadMs = true ↔ ageMs ≤ 60000 ∧ aheadMs ≤ 120000 := by simp [loadFresh]

def cronQuiet (live unknown : Bool) : Bool := !live && !unknown

theorem cron_quiet_exact (live unknown : Bool) :
    cronQuiet live unknown = true ↔ live = false ∧ unknown = false := by
  cases live <;> cases unknown <;> decide

/-- Whether one cron slot may still be working on one task. `gone`: its turn's process group is
proven empty. `tracked`: the slot recorded which sorties preceded its turn. `named`: the task was
handed to or written by the turn, or its handoff branch is checked out in the slot. `recording`:
the turn has been seen recording its writes. `later`: the task's sortie did not exist at launch.
`fresh`: its take is recent enough that a member may not have reached the handoff branch. -/
def cronCovers (gone tracked named recording later fresh : Bool) : Bool :=
  !gone && (!tracked || named || (!recording && later && fresh))

theorem cron_covers_exact (gone tracked named recording later fresh : Bool) :
    cronCovers gone tracked named recording later fresh = true ↔
      gone = false ∧ (tracked = false ∨ named = true ∨
        (recording = false ∧ later = true ∧ fresh = true)) := by
  cases gone <;> cases tracked <;> cases named <;> cases recording <;> cases later <;>
    cases fresh <;> decide

/-- Hold the admission lock during the bounded wait for group registration. -/
def cronHold (registered expired : Bool) : Bool := !registered && !expired

/-- Whether this wake may launch. `stopped` counts the work already clear of every slot that may be
on it, owned stopped tasks and reports to judge, so only `ready` tasks are weighed against launches still too young to have taken one. -/
def cronAdmit (stopped ready pending : Nat) : Bool := 0 < stopped || pending < ready

/-- Whether a wake may offer a session the judgement of a report. `owes`: the board reads the
assessment as this session's now and `judges` admits it; `granted`: it holds live `assess` authority
on the task; `own`: it delivered the report itself. -/
def cronJudge (owes granted own : Bool) : Bool := owes && granted && !own

theorem cron_judge_exact (owes granted own : Bool) :
    cronJudge owes granted own = true ↔ owes = true ∧ granted = true ∧ own = false := by
  cases owes <;> cases granted <;> cases own <;> decide

/-- Called only after validating the slot record and observing process activity. -/
def cronRelease (groupBusy treeBusy : Bool) : Bool := !groupBusy && !treeBusy

def cronReturn (running waiting : Bool) : Bool := !running && !waiting

/-- `answered`: the server found an unread message that may continue the wait. -/
def cronResume (running waiting answered : Bool) : Bool := running || (waiting && answered)

theorem cron_admit_exact (stopped ready pending : Nat) :
    cronAdmit stopped ready pending = true ↔ 0 < stopped ∨ pending < ready := by simp [cronAdmit]

theorem cron_hold_exact (registered expired : Bool) :
    cronHold registered expired = true ↔ registered = false ∧ expired = false := by
  cases registered <;> cases expired <;> decide

theorem cron_release_exact (groupBusy treeBusy : Bool) :
    cronRelease groupBusy treeBusy = true ↔ groupBusy = false ∧ treeBusy = false := by
  cases groupBusy <;> cases treeBusy <;> decide

theorem cron_route_partition (running waiting answered : Bool) :
    (cronReturn running waiting = true ↔ running = false ∧ waiting = false) ∧
    (cronResume running waiting answered = true ↔
      running = true ∨ (waiting = true ∧ answered = true)) := by
  cases running <;> cases waiting <;> cases answered <;> decide

/-- Where a session stands. -/
inductive Standing where
  | released | leftWork | vanished | foreign | owing | ended | died | seen | unseen | finished
  | finishing | retiring | quit | stalled | working | exitPending
  deriving Repr, DecidableEq

/-- Each exact completion can age into one alert. Resumption or a limit closes it. -/
inductive Idle where
  | observed | alert | closed
  deriving Repr, DecidableEq

def advance (p f : Nat) (prev next : Idle) : Bool :=
  (decide (p < f) && !(next == .alert)) ||
    (p == f && ((prev == .observed && next == .alert) ||
      (!(prev == .closed) && next == .closed)))

theorem alert_after_observation (p f : Nat) (prev : Idle) :
    advance p f prev .alert = true ↔ p = f ∧ prev = .observed := by simp [advance]

/-- Persist a newer completion before confirming an alert or resumption. -/
def firstStage (p f : Nat) (desired : Idle) (confirmWork : Bool) : Idle :=
  if decide (p < f) && (desired == .alert || confirmWork) then .observed else desired

theorem newer_before_confirmation {p f : Nat} (h : p < f) (prev desired : Idle)
    (work : Bool) (confirm : desired = .alert ∨ work = true) :
    firstStage p f desired work = .observed ∧ advance p f prev .observed = true := by
  simp [firstStage, advance, h, confirm]

theorem stale_cannot_resume {p f : Nat} (h : f < p) (a b : Idle) : advance p f a b = false := by
  simp [advance, Nat.ne_of_gt h]; omega

theorem once_closed (f : Nat) (b : Idle) : advance f f .closed b = false := by simp [advance]

def idleTime (t f n : Nat) (next : Idle) : Bool :=
  decide (t ≤ f) && decide (f ≤ n) && (!(next == .alert) || decide (1200000 ≤ n - f))

theorem idle_time_iff (t f n : Nat) :
    idleTime t f n .alert = true ↔ t ≤ f ∧ f + 1200000 ≤ n := by simp [idleTime]; omega

/-- Facts about an actual sample. Only the exact registered, assigned provider can advance. -/
def observable (s : Standing) (assigned same : Bool) : Bool :=
  (s == .stalled || s == .working) && assigned && same

/-- Where a live member's work stands from the evidence its machine can read in the slot. -/
inductive Progress where
  | running | unknown | candidate | recovered
  deriving Repr, DecidableEq

/-- Unreadable evidence is unknown; evidence unchanged for 20 minutes makes a stall candidate,
the same age the idle alert waits; progress after a candidate stays visible as recovered. -/
def progress (readable : Bool) (advanced now : Nat) (prev : Progress) : Progress :=
  if !readable then .unknown
  else if decide (advanced ≤ now) && decide (1200000 ≤ now - advanced) then .candidate
  else if prev == .candidate || prev == .recovered then .recovered
  else .running

theorem progress_unknown_iff (r : Bool) (a n : Nat) (p : Progress) :
    progress r a n p = .unknown ↔ r = false := by
  cases r <;> simp [progress] <;> split <;> (try split) <;> simp

theorem progress_candidate_iff (r : Bool) (a n : Nat) (p : Progress) :
    progress r a n p = .candidate ↔ r = true ∧ a + 1200000 ≤ n := by
  cases r <;> simp [progress] <;> split <;> (try split) <;> simp_all <;> omega

theorem progress_recovered_only_after_candidate (r : Bool) (a n : Nat) (p : Progress)
    (h : progress r a n p = .recovered) : p = .candidate ∨ p = .recovered := by
  cases r <;> cases p <;> simp [progress] at h ⊢ <;> split at h <;> simp_all

/-- A sample changes the record only when it is newer; a change dates progress at the sample. -/
def sampled (stored advanced time : Nat) (changed : Bool) : Option Nat :=
  if decide (time ≤ stored) then none else some (if changed then time else advanced)

theorem a_late_sample_changes_nothing (s a t : Nat) (c : Bool) (h : t ≤ s) :
    sampled s a t c = none := by simp [sampled, h]

theorem progress_time_never_goes_back (s a t x : Nat) (c : Bool) (h : a ≤ s)
    (r : sampled s a t c = some x) : a ≤ x ∧ x ≤ t := by
  unfold sampled at r
  split at r <;> simp_all <;> cases c <;> simp_all <;> omega

/-- The stall bound stops a turn only when all of its evidence stayed the same for the bound
(30 minutes in the installed wake) and none of its own processes is alive besides the agent;
silence alone never stops it. -/
def turnStop (advanced now bound : Nat) (alive : Bool) : Bool :=
  !alive && decide (advanced ≤ now) && decide (bound ≤ now - advanced)

theorem a_stopped_turn_was_a_quiet_stall_candidate (a n b : Nat) (alive : Bool) (p : Progress)
    (bound : 1200000 ≤ b) (h : turnStop a n b alive = true) :
    alive = false ∧ progress true a n p = .candidate := by
  cases alive <;> simp [turnStop] at h; simp [progress]; omega

theorem a_live_process_is_never_stopped_by_the_stall_bound (a n b : Nat) :
    turnStop a n b true = false := by simp [turnStop]

/-- A repeated quota still covers its latest completion. A question cannot raise a new alert.
Slot evidence that advanced within 20 minutes withholds the alert without closing it, and closes
an alert already sent for this completion. -/
def observation (s : Standing) (active quota old quiet moved alerted : Bool) : Idle :=
  if quota || (s == .working && active) || (alerted && moved) then .closed
  else if s == .stalled && old && quiet then .alert
  else .observed

theorem alert_iff (s : Standing) (a b active quota old quiet moved alerted : Bool) :
    (observable s a b = true ∧ observation s active quota old quiet moved alerted = .alert) ↔
      s = .stalled ∧ a ∧ b ∧ quota = false ∧ (alerted = true → moved = false) ∧ old ∧ quiet := by
  cases s <;> cases quiet <;> cases moved <;> cases alerted <;>
    simp [observable, observation, and_assoc] <;> split <;> simp_all

theorem slot_progress_closes_a_sent_alert (s : Standing) (active quota old quiet : Bool) :
    observation s active quota old quiet true true = .closed := by simp [observation]

theorem missing_slot_evidence_neither_alerts_nor_closes (active quota old alerted : Bool) :
    observation .stalled active quota old false false alerted ≠ .alert ∧
      (quota = false → observation .stalled active quota old false false alerted ≠ .closed) := by
  cases quota <;> cases alerted <;> simp [observation]

/-- A confirmed sample can alert at any eligible age while its completion is open and the slot is quiet. -/
theorem confirmed_alert_iff (s : Standing) (a b active quota quiet moved alerted : Bool) (t p f n : Nat) (prev : Idle) :
    (observable s a b = true ∧
      firstStage p f (observation s active quota (idleTime t f n .alert) quiet moved alerted) false = .alert ∧
      advance p f prev .alert = true) ↔
      p = f ∧ prev = .observed ∧ s = .stalled ∧ a ∧ b ∧ quota = false ∧ (alerted = true → moved = false) ∧
        (t ≤ f ∧ f + 1200000 ≤ n) ∧ quiet := by
  rw [alert_after_observation]
  by_cases h : p = f
  · subst p
    simp [firstStage]
    rw [← and_assoc, alert_iff, idle_time_iff]
    constructor
    · rintro ⟨⟨h1, h2, h3, h4, h5, h6, h8⟩, h7⟩; exact ⟨h7, h1, h2, h3, h4, h5, h6, h8⟩
    · rintro ⟨h7, h1, h2, h3, h4, h5, h6, h8⟩; exact ⟨⟨h1, h2, h3, h4, h5, h6, h8⟩, h7⟩
  · simp [h]

theorem monotone (p f : Nat) (a b : Idle) (h : advance p f a b = true) :
    p ≤ f ∧ (p = f → a ≠ b) := by
  cases a <;> cases b <;> simp [advance] at h ⊢ <;> omega

/-- Only the exact running assignment can attribute a terminal limit to this worker. -/
def limitAlert (standing : Standing) (assigned same : Bool) (kind : String)
    (taken failure finished : Nat) : Bool :=
  standing == .stalled && assigned && same &&
    (kind == "go_limit" || kind == "free_limit") &&
    decide (taken ≤ failure) && decide (failure ≤ finished)

theorem limit_alert_iff (s : Standing) (a b : Bool) (k : String) (t f i : Nat) :
    limitAlert s a b k t f i = true ↔
      s = .stalled ∧ a ∧ b ∧ (k = "go_limit" ∨ k = "free_limit") ∧ t ≤ f ∧ f ≤ i := by
  simp [limitAlert, and_assoc]

/-- The controller checks the worker, assignment and episode identity together.
The existing wait authority must already have been checked. -/
def limitNotice (current assigned registered matchingKey : Bool) : Bool :=
  current && assigned && registered && matchingKey

theorem no_stale_notice (a r k : Bool) : limitNotice false a r k = false := by simp [limitNotice]

/-- A new resolution starts a distinct episode within a sortie. -/
def limitEpisode (sortie kind : String) (resolved : Nat) : String :=
  sortie ++ ":" ++ kind ++ ":" ++ toString resolved

end AcWorker
