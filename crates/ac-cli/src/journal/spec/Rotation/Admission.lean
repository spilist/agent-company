import Lean

namespace AcRotation

/-- The quota input of `eligible`. A configured free route spends no Go balance, so it
starts while Go is exhausted or unknown; every other start needs a known positive balance. -/
def quotaAdmits (freeRoute positive : Bool) : Bool := freeRoute || positive

theorem without_a_free_route_quota_is_unchanged (positive : Bool) :
    quotaAdmits false positive = positive := by cases positive <;> rfl

theorem a_free_route_starts_without_known_go_balance :
    quotaAdmits true false = true := rfl

/-- The usage input of `eligible` for one start. A route whose usage ac cannot read, such as a
CLI profile billed by another provider, opens without a reading only when this host's own
allowlist names its account; every other start keeps `quotaAdmits`. -/
def usageAdmits (freeRoute unreadable listed positive : Bool) : Bool :=
  quotaAdmits freeRoute positive || (unreadable && listed)

theorem a_readable_route_gains_nothing_from_listing (freeRoute listed positive : Bool) :
    usageAdmits freeRoute false listed positive = quotaAdmits freeRoute positive := by
  cases freeRoute <;> cases positive <;> rfl

theorem an_unlisted_unreadable_route_is_unchanged (freeRoute positive : Bool) :
    usageAdmits freeRoute true false positive = quotaAdmits freeRoute positive := by
  cases freeRoute <;> cases positive <;> rfl

theorem a_listed_unreadable_route_starts_without_a_reading :
    usageAdmits false true true false = true := rfl

/-- A named start reads no quota. It takes the same listing input as `usageAdmits`, so a route
whose usage ac cannot read starts by name only when this host's allowlist names its account. -/
def namedAdmits (unreadable listed : Bool) : Bool :=
  usageAdmits false unreadable listed (!unreadable)

theorem a_readable_named_start_is_unchanged (listed : Bool) :
    namedAdmits false listed = true := by cases listed <;> rfl

theorem an_unreadable_named_start_needs_the_listing (listed : Bool) :
    namedAdmits true listed = listed := by cases listed <;> rfl

end AcRotation
