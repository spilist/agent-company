import Lean
namespace AcProvider

def maxLength : Nat := 64
def startState : Nat := 0
def acceptState : Nat := 1
def invalidCategory : Nat := 0

def category (n : Nat) : Nat :=
  if 97 ≤ n && n ≤ 122 then 1
  else if 48 ≤ n && n ≤ 57 then 2
  else if n == 45 then 3 else invalidCategory

def advance (state cat : Nat) : Nat :=
  match state, cat with
  | 0, 1 => 1
  | 1, 1 | 1, 2 | 2, 1 | 2, 2 => 1
  | 1, 3 => 2
  | _, _ => 3

def valid (s : String) : Bool :=
  s.length ≤ maxLength && s.toList.foldl (fun state c => advance state (category c.toNat)) startState == acceptState

theorem valid_length_bound (s : String) (h : valid s = true) : s.length ≤ maxLength := by
  simp only [valid, Bool.and_eq_true, decide_eq_true_eq] at h
  exact h.1

theorem dead_stays_dead (xs : List Char) :
    xs.foldl (fun state c => advance state (category c.toNat)) 3 = 3 := by
  induction xs with
  | nil => rfl
  | cons c cs ih => simpa [List.foldl, advance] using ih

theorem invalid_category_kills (state : Nat) : advance state 0 = 3 := by
  cases state with
  | zero => rfl
  | succ n =>
    cases n with
    | zero => rfl
    | succ n =>
      cases n with
      | zero => rfl
      | succ n => rfl

theorem invalid_character_rejects (s : String) (pre post : List Char) (c : Char)
    (hc : category c.toNat = 0) (hs : s.toList = pre ++ c :: post) :
    valid s = false := by
  simp only [valid, hs, List.foldl_append, List.foldl_cons]
  rw [hc, invalid_category_kills, dead_stays_dead]
  simp [acceptState]

theorem empty_invalid : valid "" = false := by decide
theorem one_letter_valid : valid "a" = true := by decide
theorem consecutive_hyphens_invalid : valid "a--b" = false := by decide
theorem trailing_hyphen_invalid : valid "a-" = false := by decide

def rustSource : String :=
  "// Generated from journal/spec/Provider.lean.\n" ++
  "const MAX_LENGTH: usize = " ++ toString maxLength ++ ";\n" ++
  "#[rustfmt::skip]\nconst CATEGORY: [u8; 128] = [" ++ String.intercalate ", " ((List.range 128).map (toString ∘ category)) ++ "];\n" ++
  "#[rustfmt::skip]\nconst TRANSITION: [[u8; 4]; 4] = [\n" ++
  String.join ((List.range 4).map fun state => "    [" ++ String.intercalate ", " ((List.range 4).map (toString ∘ advance state)) ++ "],\n") ++
  "];\n\n#[rustfmt::skip]\npub fn provider_kind(value: &str) -> bool {\n" ++
  "    if value.len() > MAX_LENGTH { return false; }\n" ++
  "    let mut state = " ++ toString startState ++ "usize;\n" ++
  "    for byte in value.bytes() {\n" ++
  "        let category = CATEGORY.get(byte as usize).copied().unwrap_or(" ++ toString invalidCategory ++ ");\n" ++
  "        state = TRANSITION[state][category as usize] as usize;\n" ++
  "    }\n    state == " ++ toString acceptState ++ "\n}\n"
end AcProvider
