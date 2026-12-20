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
private theorem after_hyphen (state : Nat) :
    advance state (category '-'.toNat) = 2 ∨ advance state (category '-'.toNat) = 3 := by
  match state with
  | 0 | 1 | 2 | n + 3 => first | exact Or.inl rfl | exact Or.inr rfl

theorem consecutive_hyphens_invalid (s : String) (pre post : List Char)
    (hs : s.toList = pre ++ '-' :: '-' :: post) : valid s = false := by
  simp only [valid, hs, List.foldl_append, List.foldl_cons]
  rcases after_hyphen (pre.foldl (fun st c => advance st (category c.toNat)) startState) with h | h
  all_goals
    rw [h]
    change (_ && (post.foldl (fun st c => advance st (category c.toNat)) 3 == acceptState)) = false
    rw [dead_stays_dead]
    simp [acceptState]

theorem trailing_hyphen_invalid (s : String) (pre : List Char)
    (hs : s.toList = pre ++ ['-']) : valid s = false := by
  simp only [valid, hs, List.foldl_append, List.foldl_cons, List.foldl_nil]
  rcases after_hyphen (pre.foldl (fun st c => advance st (category c.toNat)) startState) with h | h <;>
    (rw [h]; simp [acceptState])

theorem category_bound (n : Nat) : category n < 4 := by
  unfold category invalidCategory
  (repeat' split) <;> decide

theorem transition_bound : ∀ s c : Fin 4, advance s.val c.val < 4 := by decide

private theorem high (n : Nat) (h : 128 ≤ n) : category n = 0 := by
  simp [category, invalidCategory, show ¬n ≤ 122 by omega, show ¬n ≤ 57 by omega,
    show n ≠ 45 by omega]

-- Any implementation agreeing on the finite step domain refines the character
-- recognizer. Only an accepting run needs byte and character lengths to agree.
theorem utf8_refinement (step : Nat → UInt8 → Nat)
    (matchesStep : ∀ s : Fin 4, ∀ b, step s.val b = advance s.val (category b.toNat))
    (xs : List Char) (s : Fin 4) :
    let bytes := xs.flatMap String.utf8EncodeChar
    let result := xs.foldl (fun q c => advance q (category c.toNat)) s.val
    bytes.foldl step s.val = result ∧ (result = acceptState → bytes.length = xs.length) := by
  induction xs generalizing s with
  | nil => simp
  | cons c xs ih =>
    simp only [List.flatMap_cons, List.foldl_cons, List.length_cons]
    simp only [String.utf8EncodeChar]
    split
    · rename_i h
      have eq : (UInt8.ofNat c.val.toNat).toNat = c.toNat := by
        exact Nat.mod_eq_of_lt (show c.val.toNat < 256 by omega)
      obtain ⟨fold, len⟩ := ih ⟨_, transition_bound s ⟨_, category_bound c.toNat⟩⟩
      simp only [List.cons_append, List.nil_append, List.foldl_cons, matchesStep, eq,
        List.length_cons]
      exact ⟨fold, fun h => congrArg Nat.succ (len h)⟩
    · rename_i h
      have dead (bs : List UInt8) : bs.foldl step 3 = 3 := by
        induction bs with
        | nil => rfl
        | cons b bs hb =>
          have e := matchesStep ⟨3, by decide⟩ b
          change step 3 b = 3 at e
          rw [List.foldl_cons, e, hb]
      have kill (b : UInt8) (hb : 128 ≤ b.toNat) (bs : List UInt8) :
          (b :: bs).foldl step s.val = 3 := by
        rw [List.foldl_cons, matchesStep, high _ hb, invalid_category_kills, dead]
      rw [high c.toNat (by unfold Char.toNat; omega), invalid_category_kills, dead_stays_dead]
      refine ⟨?_, by simp [acceptState]⟩
      (repeat' split) <;> rw [List.cons_append] <;> apply kill <;> change 128 ≤ _ % 256 <;> omega

theorem valid_bytes (step : Nat → UInt8 → Nat)
    (matchesStep : ∀ s : Fin 4, ∀ b, step s.val b = advance s.val (category b.toNat))
    (s : String) :
    valid s = (decide ((s.toList.flatMap String.utf8EncodeChar).length ≤ maxLength) &&
      (s.toList.flatMap String.utf8EncodeChar).foldl step startState == acceptState) := by
  obtain ⟨fold, len⟩ := utf8_refinement step matchesStep s.toList ⟨startState, by decide⟩
  apply Bool.eq_iff_iff.mpr
  simp only [valid, Bool.and_eq_true, decide_eq_true_eq, beq_iff_eq]
  rw [fold]
  exact ⟨fun ⟨l, a⟩ => ⟨by rwa [len a, String.length_toList], a⟩,
    fun ⟨l, a⟩ => ⟨by rwa [len a, String.length_toList] at l, a⟩⟩

private def tableStart : String :=
  "// Generated from journal/spec/Provider.lean.\n" ++
  "const MAX_LENGTH: usize = "

private def tableAfterMax : String :=
  ";\n#[rustfmt::skip]\nconst CATEGORY: [u8; 128] = ["

private def tableAfterCategory : String := "];\n#[rustfmt::skip]\nconst TRANSITION: [[u8; 4]; 4] = [\n"

private def tableAfterTransition : String :=
  "];\n\nfn step(state: usize, byte: u8) -> usize {\n" ++
  "    let category = CATEGORY.get(byte as usize).copied().unwrap_or("

private def tableAfterInvalid : String :=
  ");\n    TRANSITION[state][category as usize] as usize\n}\n\n"

def categoryTable : String :=
  String.intercalate ", " ((List.range 128).map (toString ∘ category))

def transitionTable : String :=
  String.join ((List.range 4).map fun state =>
    "    [" ++ String.intercalate ", " ((List.range 4).map (toString ∘ advance state)) ++ "],\n")

def tableSource : String :=
  tableStart ++ toString maxLength ++ tableAfterMax ++ categoryTable ++ tableAfterCategory ++
  transitionTable ++ tableAfterTransition ++ toString invalidCategory ++ tableAfterInvalid

def tableShell : String :=
  tableStart ++ "@max@" ++ tableAfterMax ++ "@category@" ++ tableAfterCategory ++
  "@transition@" ++ tableAfterTransition ++ "@invalid@" ++ tableAfterInvalid

private def wrapperAfterStart : String := ", step) == "

private def wrapperAfterAccept : String := "\n}\n\n"

private def wrapperTestsAfterVectors : String :=
  r#"    ];
    for (state, row) in expected.iter().enumerate() {
        for byte in u8::MIN..=u8::MAX {
            let next = (row[byte as usize] - b'0') as usize;
            assert_eq!(step(state, byte), next, "state {state}, byte {byte}");
        }
    }
    assert!(provider_kind("aa"));
    for invalid in ["0a", " a", "a ", "aA", "a\0"] {
        assert!(!provider_kind(invalid), "{invalid:?}");
    }
    assert!(provider_kind(&"a".repeat(64)));
    assert!(!provider_kind(&"a".repeat(65)));
}
"#

private def wrapperStart : String :=
  "pub fn provider_kind(value: &str) -> bool {\n" ++
  "    value.len() <= MAX_LENGTH && value.bytes().fold("

def expectedVectors : String :=
  String.join ((List.range 4).map fun s =>
    "        b\"" ++ String.join ((List.range 256).map fun b => toString (advance s (category b))) ++ "\",\n")

private def wrapperTestsStart : String :=
  "#[test]\nfn provider_kind_refines_lean() {\n    let expected = [\n"

def wrapperSource : String :=
  wrapperStart ++ toString startState ++ wrapperAfterStart ++ toString acceptState ++ wrapperAfterAccept ++
  wrapperTestsStart ++ expectedVectors ++ wrapperTestsAfterVectors

def wrapperShell : String :=
  wrapperStart ++ "@start@" ++ wrapperAfterStart ++ "@accept@" ++ wrapperAfterAccept ++
  wrapperTestsStart ++ "@vectors@" ++ wrapperTestsAfterVectors

def rustSource : String := tableSource ++ wrapperSource
end AcProvider
