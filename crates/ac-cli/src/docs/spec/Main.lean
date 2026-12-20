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
  emit_fn occurrences
  emit_fn commentsAccept
  emit_fn commentDirectives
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
  emit_fn ciReusable
  emit_fn ciSkip
  emit_fn ciInspect
  emit_fn ciRun
  emit_fn ciSeed
  emit_fn docsOnly
  emit_fn jobPasses
  emit_fn dashboardFits
  emit_fn browserWorkers
  emit_fn parallelRust
  emit_fn overlapSuites
  emit_fn verifyReuse
  emit_fn pruneCache

private def manualCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => checkedProfiles.flatMap (fun profile => [
    ("profile_" ++ profile.name, pure (profile.checks.zipIdx.map fun (rule, index) =>
      [toJson index, Rule.json rule])),
    ("profile_source_" ++ profile.name, pure [[
      toJson profile.name,
      toJson [
        match profile.required with | none => toJson "optional" | some rule => Rule.json rule,
        toJson (profile.checks.map Rule.json)]]])
  ]) ++ [
    ("profile_required", pure (checkedProfiles.zipIdx.map fun (profile, index) =>
      [toJson index, toJson profile.name,
        match profile.required with | none => toJson "optional" | some rule => Rule.json rule])),
    ("profile_rule", pure (checkedProfiles.zipIdx.flatMap fun (profile, index) =>
      profile.checks.zipIdx.map fun (rule, ruleIndex) =>
        [toJson index, toJson profile.name, toJson ruleIndex, Rule.json rule])),
    ("relation_rule", pure (Relations.relationRules.zipIdx.map fun (rule, index) =>
      [toJson index, Rule.json rule])),
    ("vocabulary", pure (Relations.vocabulary.zipIdx.map fun (kind, index) =>
      [toJson index, toJson kind.name, toJson kind.inverse, toJson kind.transitive,
        toJson kind.acyclic, toJson kind.meaning]))
  ]
}

private def docsOutputSource : String := generatedSource ++ "\n" ++ translated.rust

private def buildOutputSource : String := buildRules.rust

private def outputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[toJson docsOutputSource]]) ::
    ("artifact", pure [[toJson generated]]) ::
    ("document", pure [[toJson formatDocument]]) ::
    translated.rustCases ++ manualRustParts.map (fun (name, source) => (name, pure [[toJson source]]))
}

private def buildOutputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[toJson buildOutputSource]]) ::
    ("artifact", pure [[toJson generated]]) :: buildRules.rustCases
}

def buildPath := "tools/xtask/generated.rs"

def generatedPath := "crates/ac-cli/src/docs/generated.rs"

def artifacts := [(buildPath, buildOutputSource), (generatedPath, docsOutputSource)]

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] => Translate.generate artifacts
  | ["check-generated"] => Translate.checkGenerated artifacts
  | ["rules"] =>
    (← IO.getStdout).putStr formatDocument
    return 0
  | ["ir"] =>
    (← IO.getStdout).putStr ir
    return 0
  | ["cases"] =>
    let cwd ← IO.currentDir
    let here := cwd.toString
    let generatedPath := if here.endsWith "/docs/spec" then "../generated.rs" else
      if here.endsWith "/crates/ac-cli" then "src/docs/generated.rs" else "crates/ac-cli/src/docs/generated.rs"
    let buildPath := if here.endsWith "/docs/spec" then "../../../../../tools/xtask/generated.rs" else
      if here.endsWith "/crates/ac-cli" then "../../tools/xtask/generated.rs" else "tools/xtask/generated.rs"
    let generated ← IO.FS.readFile generatedPath
    let build ← IO.FS.readFile buildPath
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson
      [("docs", translated), ("build", buildRules), ("docs-manual", manualCases),
       ("generated-output::docs", outputCases generated),
       ("generated-output::docs-build", buildOutputCases build)])).compress
    return 0
  | ["eval"] =>
    let input ← (← IO.getStdin).readToEnd
    let docs ← IO.ofExcept ((Json.parse input).bind Json.getArr?)
    let cases := (docs.map some).push none
    let results := checkedProfiles.map fun p =>
      (p.name, cases.map fun metadata =>
        (p.failures metadata).map fun r =>
          Json.mkObj [("rule", toJson r.id), ("message", toJson r.message)])
    (← IO.getStdout).putStrLn (toJson results).compress
    return 0
  | ["relation-cases"] =>
    let cases := relationCases.map fun base => (base, Relations.inferred base)
    (← IO.getStdout).putStrLn (toJson cases).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: docspec generate | check-generated | rules | ir | cases | eval | relation-cases"
    return 2
