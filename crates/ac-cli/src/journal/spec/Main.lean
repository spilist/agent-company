import Emit
import Workspace
import Publication
import Delivery
import Provider
import SourceOrigin
import Board
import Worker
import Landing
import Rotation
import Compose
import Repository
import Promise
import Lean
open AcJournal Lean

def outputs : List (String × String) := [
  ("crates/ac-cli/src/workspace/source_inventory/generated.rs", AcSourceOrigin.rustSource),
  ("crates/ac-cli/src/workspace/generated.rs", AcWorkspace.rustSource),
  ("crates/ac-cli/src/workspace/promise_generated.rs", AcPromise.rustSource),
  ("crates/ac-cli/src/workspace/provider/generated.rs", AcProvider.rustSource),
  ("crates/ac-cli/src/workspace/board/generated.rs", AcBoard.rustSource),
  ("crates/ac-cli/src/workspace/repositories/generated.rs", AcRepository.rustSource),
  ("web/src/repository.generated.ts", AcRepository.tsSource),
  ("web/src/input-status.generated.ts", AcDelivery.tsSource),
  ("web/src/board.generated.ts", AcBoard.tsSource),
  ("crates/ac-cli/src/workspace/wiki/generated.rs", AcPublication.rustSource),
  ("crates/ac-cli/src/workspace/delivery/generated.rs", AcDelivery.rustSource),
  ("crates/ac-cli/src/workspace/worker/generated.rs", AcWorker.rustSource),
  ("crates/ac-cli/src/workspace/landing/generated.rs", AcLanding.rustSource),
  ("crates/ac-cli/src/workspace/worker/rotation_generated.rs", AcRotation.rustSource),
  ("crates/ac-cli/src/workspace/drafts/generated.rs", AcCompose.rustSource),
  ("web/src/compose.generated.ts", AcCompose.tsSource),
  ("crates/ac-cli/src/journal/spec/generated/ReceiptRules.tla", AcCompose.tlaSource),
  ("crates/ac-cli/src/journal/spec/generated/PublicationRules.tla", AcPublication.tlaSource),
  ("crates/ac-cli/src/journal/spec/generated/JournalRules.tla", tlaSource)]

def artifacts : List (String × String) :=
  let path := "crates/ac-cli/src/journal/generated.rs"
  let paths := (toJson (path :: outputs.map Prod.fst)).compress
  (path, rustSource ++ "\n#[rustfmt::skip]\npub const OUTPUTS: &[&str] = &" ++ paths ++ ";\n") :: outputs

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] =>
    for (path, content) in artifacts do IO.FS.writeFile path content
    return 0
  | ["check-generated"] =>
    for (path, content) in artifacts do
      if (← IO.FS.readFile path) != content then
        (← IO.getStderr).putStrLn s!"{path}: must match its specification. Run cargo xtask generate."
        return 1
    return 0
  | ["rules"] => (← IO.getStdout).putStr readable; return 0
  | ["provider-eval"] =>
    let parsed ← IO.ofExcept (Json.parse (← (← IO.getStdin).readToEnd))
    let cases ← IO.ofExcept parsed.getArr?
    let results ← IO.ofExcept (cases.mapM fun item => do return toJson (AcProvider.valid (← item.getStr?)))
    (← IO.getStdout).putStrLn (Json.arr results).compress
    return 0
  | ["cases"] =>
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("journal", translated), ("origin", AcSourceOrigin.rules), ("board", AcBoard.rules), ("workspace", AcWorkspace.rules), ("promise", AcPromise.rules),
      ("delivery", AcDelivery.rules), ("wiki", AcPublication.rules), ("worker", AcWorker.rules), ("landing", AcLanding.rules), ("rotation", AcRotation.rules), ("compose", AcCompose.rules), ("repository", AcRepository.rules)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: journalspec generate | check-generated | rules | cases | provider-eval"
    return 2
