import Lean
namespace AcProvider

def letter (c : Char) : Bool := 'a' ≤ c && c ≤ 'z'
def digit (c : Char) : Bool := '0' ≤ c && c ≤ '9'
def alnum (c : Char) : Bool := letter c || digit c

def tailValid : List Char → Bool → Bool
  | [], previousDash => !previousDash
  | c :: cs, previousDash =>
    if alnum c then tailValid cs false
    else if c == '-' && !previousDash then tailValid cs true
    else false

def valid (s : String) : Bool :=
  s.length ≤ 64 && match s.toList with
  | [] => false
  | c :: cs => letter c && tailValid cs false

theorem empty_invalid : valid "" = false := by decide
theorem one_letter_valid : valid "a" = true := by decide
theorem consecutive_hyphens_invalid : valid "a--b" = false := by decide
theorem trailing_hyphen_invalid : valid "a-" = false := by decide

def rustSource : String :=
  "// Generated from journal/spec/Provider.lean.\n" ++
  "pub fn provider_kind(value: &str) -> bool {\n" ++
  "    let bytes = value.as_bytes();\n" ++
  "    if bytes.is_empty() || bytes.len() > 64 || !bytes[0].is_ascii_lowercase() { return false; }\n" ++
  "    let mut previous_dash = false;\n" ++
  "    for &byte in &bytes[1..] {\n" ++
  "        if byte.is_ascii_lowercase() || byte.is_ascii_digit() { previous_dash = false; }\n" ++
  "        else if byte == b'-' && !previous_dash { previous_dash = true; }\n" ++
  "        else { return false; }\n" ++
  "    }\n    !previous_dash\n}\n"
end AcProvider
