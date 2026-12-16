import Emit
import Translate

open Lean AcDocs

rust_module translated where
  emit_fn sourceAllowed
  emit_fn workflowAllowed
  emit_fn sourceWithin
  emit_fn inventoryAccepts
  emit_fn publishMutation
  emit_fn mutationFailed
  emit_fn mutationSucceeded
  emit_fn testReviewClear
  emit_fn testReviewAdvances
  emit_fn lengthAccepts
  emit_type Relations.Kind
  emit_fn Relations.vocabulary
  emit_fn Relations.Kind.name
  emit_fn Relations.Kind.inverse
  emit_fn Relations.Kind.transitive
  emit_fn Relations.Kind.acyclic
  emit_fn Relations.policy
  emit_fn Relations.transitive
  emit_fn Relations.acyclic

rust_module buildRules where
  emit_fn ciSkip
  emit_fn ciRun
  emit_fn ciSeed
  emit_fn docsOnly
  emit_fn jobPasses
  emit_fn dashboardFits
  emit_fn pruneCache

def buildPath := "tools/xtask/generated.rs"

def generatedPath := "crates/ac-cli/src/docs/generated.rs"

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] =>
    IO.FS.writeFile buildPath buildRules.rust
    IO.FS.writeFile generatedPath (generatedSource ++ "\n" ++ translated.rust)
    return 0
  | ["check-generated"] =>
    for (path, expected) in [(generatedPath, generatedSource ++ "\n" ++ translated.rust), (buildPath, buildRules.rust)] do
      if (← IO.FS.readFile path) != expected then
        (← IO.getStderr).putStrLn s!"{path}: must match its specification. Run cargo xtask generate and review the diff. See docs/Development.md#commands."
        return 1
    return 0
  | ["rules"] =>
    (← IO.getStdout).putStr formatDocument
    return 0
  | ["ir"] =>
    (← IO.getStdout).putStr ir
    return 0
  | ["cases"] =>
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("docs", translated), ("build", buildRules)])).compress
    return 0
  | ["eval", name] =>
    let some profile := checkedProfiles.find? (fun profile => profile.name == name)
      | throw (IO.userError "unknown document profile")
    let input ← (← IO.getStdin).readToEnd
    let parsed ← IO.ofExcept (Json.parse input)
    let docs ← IO.ofExcept parsed.getArr?
    let results := docs.map fun doc =>
      let metadata := if (doc.getObjValAs? Bool "present").toOption == some true then
        some (doc.getObjValD "value") else none
      toJson ((profile.failures metadata).map Rule.json)
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["eval-relations"] =>
    let input ← (← IO.getStdin).readToEnd
    let parsed ← IO.ofExcept (Json.parse input)
    let graphs ← IO.ofExcept (fromJson? parsed : Except String (List (List Relations.Edge)))
    (← IO.getStdout).putStrLn (toJson (graphs.map Relations.inferred)).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: docspec generate | check-generated | rules | ir | cases | eval metadata|adr|files | eval-relations"
    return 2
