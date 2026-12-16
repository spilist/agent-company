import Emit
import Translate

open Lean AcDocs

/- All three-edge cycles over absent, cross-scope and vocabulary choices, plus
longer paths with matching and mismatched endpoints. -/
open Relations in
private def relationCases : List (List Edge) :=
  let node := fun path => Endpoint.mk path none none
  let edge := fun a b => Edge.mk (node a) (node b) Kind.dependsOn.name "context"
  let choices := fun (e : Edge) =>
    [[], [{e with scope := "other"}]] ++ vocabulary.map fun k => [{e with kind := k.name}]
  let cycles := (choices (edge "a" "b")).flatMap fun ab =>
    (choices (edge "b" "c")).flatMap fun bc =>
      (choices (edge "c" "a")).map fun ca => ab ++ bc ++ ca
  let chain := fun target =>
    [{edge "a" "b" with target}, edge "b" "c", edge "c" "d", edge "d" "e"]
  cycles ++ [chain (node "b"), chain {node "b" with revision := some "revision-one"},
    chain {node "b" with fragment := some "a-section"}]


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
  | ["relation-cases"] =>
    let cases := relationCases.map fun base => (base, Relations.inferred base)
    (← IO.getStdout).putStrLn (toJson cases).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: docspec generate | check-generated | rules | ir | cases | eval metadata|adr|files | relation-cases"
    return 2
