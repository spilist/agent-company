import Duty
import Lean
open AcDuty Lean

def artifacts : List (String × String) := [
  ("crates/ac-cli/src/workspace/duty/generated.rs", rustSource),
  ("crates/ac-cli/src/workspace/duty/spec/generated/DutyRules.tla", tlaSource)]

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
  | ["duty-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do
      let flags ← (← item.getObjValAs? (Array Json) "flags").toList.mapM (·.getBool?)
      let name ← item.getObjValAs? String "seen"
      let some seen := seens.find? (fun s => s.name.toLower == name) | throw "unknown sight"
      let age ← item.getObjValAs? Nat "age"
      let limit ← item.getObjValAs? Nat "limit"
      match flags with
      | [a, b, c, d] =>
        return Json.mkObj [("change", toJson (change a seen b c).rust),
          ("outage", toJson (outage a b c d).rust),
          ("owner", toJson (owner a b c d)), ("tell", toJson (tell a b c).name),
          ("placed", toJson (placed a b).name), ("label", toJson (label c (placed a b))),
          ("lasting", toJson (lasting age limit)), ("settling", toJson (settling age limit)),
          ("kept", toJson (kept age limit)),
          ("key", toJson (dutyKey age (← item.getObjValAs? String "actor"))),
          ("allowed", toJson (keyAllowed (← item.getObjValAs? String "actor").toList (← item.getObjValAs? String "key").toList)),
          ("hidden", toJson (hidden (← item.getObjValAs? Nat "code"))),
          ("valid", toJson (validUnknownSeconds age)), ("valid_settle", toJson (validSettleSeconds age))]
      | _ => throw "a case has four flags")
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: dutyspec generate | check-generated | rules | duty-eval"
    return 2
