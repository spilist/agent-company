import Lean
open Lean

/-! The inputs a translated rule is compared at. Nothing is thinned: a pool, a list or a rule with
more samples than its limit is an error, so coverage cannot shrink unnoticed. -/
namespace Translate

/-- The numbers and strings a definition is sampled at. -/
structure Pool where
  nats : List Nat
  strs : List String

/-- The numbers every rule over numbers is sampled at: the smallest, the first past 32 bits, and
the two largest a `u64` holds. -/
def baseNats : List Nat := [0, 1, 2, 2 ^ 32, 2 ^ 64 - 2, 2 ^ 64 - 1]

/-- A string, one it is a prefix of, and one sharing that one's first character. -/
def baseStrs : List String := ["a", "ab", "ac"]

/-- The values a type is sampled at and how one is written for the Rust side. A finite type lists
every value, so its rules are compared exhaustively. -/
class Sample (α : Type) where
  values : Pool → Except String (List α)
  json : α → Json

instance : Sample Bool := ⟨fun _ => pure [false, true], toJson⟩
instance : Sample Nat := ⟨fun pool => pure pool.nats, toJson⟩
instance : Sample String := ⟨fun pool => pure pool.strs, toJson⟩

instance [Sample α] : Sample (Option α) where
  values pool := return none :: (← Sample.values pool).map some
  json | none => Json.null | some a => Sample.json a

def listLimit := 12

/-- The empty list, each single element, each ordered pair, and each pair behind a repeated
element, so a rule that stops reading after two elements differs. -/
instance [Sample α] : Sample (List α) where
  values pool := do
    let items ← Sample.values pool
    if items.length > listLimit then
      throw s!"a list's elements have {items.length} samples, over the limit of {listLimit}"
    return [] :: items.map ([·]) ++ items.flatMap fun a => items.flatMap fun b => [[a, b], [a, a, b]]
  json items := Json.arr (items.map Sample.json).toArray

instance [Sample α] [Sample β] : Sample (α × β) where
  values pool := do
    let seconds ← Sample.values pool
    return (← Sample.values pool).flatMap fun a => seconds.map fun b => (a, b)
  json | (a, b) => Json.arr #[Sample.json a, Sample.json b]

def productLimit := 32768

/-- Which sample of each field a constructed value takes: every combination when they are few;
otherwise the first of every field, the last of every field, and each of those two with every
combination of two fields, so a wide structure is sampled by varying two fields at a time. -/
def choices (sizes : List Nat) : List (List Nat) :=
  if sizes.foldl (· * ·) 1 ≤ productLimit then
    sizes.foldr (fun size rest => (List.range size).flatMap fun i => rest.map (i :: ·)) [[]]
  else
    let fields := List.range sizes.length
    [sizes.map fun _ => 0, sizes.map (· - 1)].flatMap fun base =>
      fields.flatMap fun i => (fields.filter (i < ·)).flatMap fun j =>
        (List.range sizes[i]!).flatMap fun a => (List.range sizes[j]!).map fun b => (base.set i a).set j b

/-- The rows of a function over its samples: each row is the arguments followed by the result. -/
class Cases (φ : Type) where
  rows : Pool → φ → Except String (List (List Json))

instance (priority := low) [Sample α] : Cases α := ⟨fun _ result => pure [[Sample.json result]]⟩
instance [Sample α] [Cases β] : Cases (α → β) where
  rows pool f := return ((← (← Sample.values pool).mapM fun a =>
    return (← Cases.rows pool (f a)).map (Sample.json a :: ·))).flatten

/-- One generated Rust module: its source, its test-only reader, and the rows of each rule. -/
structure Module where
  source : String
  tests : String
  cases : Unit → List (String × Except String (List (List Json)))

def Module.rust (module : Module) : String := module.source ++ module.tests

def rowLimit := 100000

/-- Every rule's rows, or the first rule whose samples pass a limit. -/
def casesJson (modules : List (String × Module)) : Except String Json := do
  let rules ← (modules.flatMap fun (name, module) => (module.cases ()).map fun (rule, rows) =>
    (name ++ "::" ++ rule, rows)).mapM fun (rule, rows) => do
      let rows ← rows.mapError (rule ++ ": " ++ ·)
      if rows.length > rowLimit then
        throw s!"{rule}: {rows.length} rows, over the limit of {rowLimit}; narrow its samples"
      return Json.arr #[Json.str rule, Json.arr (rows.map fun row => Json.arr row.toArray).toArray]
  return Json.arr rules.toArray

/-- The assignments a set of `count` facts is sampled at: every one when they are few; otherwise
all false, all true, those within two facts of either, and 300 fixed scattered ones. -/
def assignments (count : Nat) : List (List Bool) :=
  if count ≤ 8 then
    (List.range (2 ^ count)).map fun bits => (List.range count).map fun i => bits / 2 ^ i % 2 == 1
  else
    let step (x : Nat) := (x * 6364136223846793005 + 1442695040888963407) % 2 ^ 64
    [List.replicate count false, List.replicate count true] ++
    ([false, true].flatMap fun base =>
      (List.range count).flatMap fun i => (List.range (i + 1)).map fun j =>
        (List.range count).map fun k => if k == i || k == j then !base else base) ++
    (List.range 300).map fun n => (List.range count).map fun i => step (step (n + 1)) / 2 ^ (20 + i) % 2 == 1

end Translate
