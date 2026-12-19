import Lean

namespace AcRotation

/-- The quota input of `eligible`. A configured free route spends no Go balance, so it
starts while Go is exhausted or unknown; every other start needs a known positive balance. -/
def quotaAdmits (freeRoute positive : Bool) : Bool := freeRoute || positive

theorem without_a_free_route_quota_is_unchanged (positive : Bool) :
    quotaAdmits false positive = positive := by cases positive <;> rfl

theorem a_free_route_starts_without_known_go_balance :
    quotaAdmits true false = true := rfl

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

def namedAdmits (listed : Bool) : Bool :=
  listed

theorem a_named_start_requires_its_enabled_entry (listed : Bool) :
    namedAdmits listed = listed := rfl

theorem a_named_start_without_its_entry_is_refused :
    namedAdmits false = false := rfl

def bareAdmits (unreadable listed : Bool) : Bool :=
  usageAdmits false unreadable listed (!unreadable)

theorem a_readable_bare_start_is_unchanged (listed : Bool) :
    bareAdmits false listed = true := by cases listed <;> rfl

theorem an_unreadable_bare_start_needs_the_listing (listed : Bool) :
    bareAdmits true listed = listed := by cases listed <;> rfl

end AcRotation
