import Slots
import Lean
open AcSlots Lean

def artifacts : List (String × String) := [
  ("crates/ac-cli/src/slots/generated.rs", rustSource),
  ("crates/ac-cli/src/slots/spec/generated/SlotsRules.tla", tlaSource)]

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] =>
    for (path, content) in artifacts do IO.FS.writeFile path content
    return 0
  | ["check-generated"] =>
    for (path, content) in artifacts do
      if (← IO.FS.readFile path) != content then
        (← IO.getStderr).putStrLn s!"{path}: must match its specification. Run make generate."
        return 1
    return 0
  | ["rules"] => (← IO.getStdout).putStr readable; return 0
  | ["slots-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      let slots ← (← item.getObjValAs? (Array Json) "slots").mapM fun slot => do
        match ← (← slot.getArr?).toList.mapM (·.getBool?) with
        | [held, lapsed, same] => pure (held, lapsed, same)
        | _ => throw "a slot is three flags"
      let deadline ← item.getObjValAs? Nat "deadline"
      let now ← item.getObjValAs? Nat "now"
      let amount ← item.getObjValAs? Nat "amount"
      return Json.mkObj [("choose", toJson (choose slots.toList)),
        ("lapsed", toJson (lapsed deadline now)),
        ("renewed", toJson (renewed deadline now amount)),
        ("count", toJson (validCount amount)), ("hours", toJson (validHours amount)),
        ("overgrown", toJson (overgrown deadline amount))])
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: slotspec generate | check-generated | rules | slots-eval"
    return 2
