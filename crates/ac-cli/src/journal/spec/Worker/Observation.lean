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

/-- Hold the admission lock during the bounded wait for group registration. -/
def cronHold (registered expired : Bool) : Bool := !registered && !expired

def cronAdmit (eligible pending : Nat) : Bool := pending < eligible

/-- Called only after validating the slot record and observing process activity. -/
def cronRelease (groupBusy treeBusy : Bool) : Bool := !groupBusy && !treeBusy

def cronReturn (running waiting : Bool) : Bool := !running && !waiting

def cronResume (running waiting unread : Bool) : Bool := running || (waiting && unread)

theorem cron_admit_exact (eligible pending : Nat) :
    cronAdmit eligible pending = true ↔ pending < eligible := by simp [cronAdmit]

theorem cron_hold_exact (registered expired : Bool) :
    cronHold registered expired = true ↔ registered = false ∧ expired = false := by
  cases registered <;> cases expired <;> decide

theorem cron_release_exact (groupBusy treeBusy : Bool) :
    cronRelease groupBusy treeBusy = true ↔ groupBusy = false ∧ treeBusy = false := by
  cases groupBusy <;> cases treeBusy <;> decide

theorem cron_route_partition (running waiting unread : Bool) :
    (cronReturn running waiting = true ↔ running = false ∧ waiting = false) ∧
    (cronResume running waiting unread = true ↔
      running = true ∨ (waiting = true ∧ unread = true)) := by
  cases running <;> cases waiting <;> cases unread <;> decide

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

/-- A repeated quota still covers its latest completion. A question cannot raise a new alert. -/
def observation (s : Standing) (active quota old : Bool) : Idle :=
  if quota || (s == .working && active) then .closed
  else if s == .stalled && old then .alert
  else .observed

theorem alert_iff (s : Standing) (a b active quota old : Bool) :
    (observable s a b = true ∧ observation s active quota old = .alert) ↔
      s = .stalled ∧ a ∧ b ∧ quota = false ∧ old := by
  cases s <;> simp [observable, observation, and_assoc] <;> split <;> simp_all

/-- A confirmed sample can alert at any eligible age while its completion is open. -/
theorem confirmed_alert_iff (s : Standing) (a b active quota : Bool) (t p f n : Nat) (prev : Idle) :
    (observable s a b = true ∧
      firstStage p f (observation s active quota (idleTime t f n .alert)) false = .alert ∧
      advance p f prev .alert = true) ↔
      p = f ∧ prev = .observed ∧ s = .stalled ∧ a ∧ b ∧ quota = false ∧
        t ≤ f ∧ f + 1200000 ≤ n := by
  rw [alert_after_observation]
  by_cases h : p = f
  · subst p
    simp [firstStage]
    rw [← and_assoc, alert_iff, idle_time_iff, and_comm]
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
