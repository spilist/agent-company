import Emit
import Workspace
import Publication
import Delivery
import Delivery.Receipt
import Provider
import SourceOrigin
import Board
import Worker
import Landing
import Landing.ReviewAction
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

private def providerCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [
    ("maximum_length", pure [[toJson AcProvider.maxLength]]),
    ("start_state", pure [[toJson AcProvider.startState]]),
    ("accept_state", pure [[toJson AcProvider.acceptState]]),
    ("invalid_category", pure [[toJson AcProvider.invalidCategory]]),
    ("category", pure ((List.range 256).map fun byte => [toJson byte, toJson (AcProvider.category byte)])),
    ("advance", pure ((List.range 4).flatMap fun state =>
      (List.range 4).map fun category => [toJson state, toJson category, toJson (AcProvider.advance state category)]))
  ]
}

private def providerOutputCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [("source", pure [[toJson AcProvider.rustSource]])]
}

private def boardSourceCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [
    ("tally", pure (phases.map fun phase => [toJson phase.name, toJson (AcBoard.tally phase).name])),
    ("settled", pure ([false, true].flatMap fun closed =>
      [false, true].map fun asked => [toJson closed, toJson asked, toJson (AcBoard.settled closed asked)])),
    ("place", pure ([false, true].flatMap fun ran => [false, true].map fun goal =>
      [toJson ran, toJson goal, toJson (AcBoard.place ran goal).name])),
    ("additional_wait", pure ([false, true].flatMap fun viewer => [false, true].map fun counted =>
      [toJson viewer, toJson counted, toJson (AcBoard.additionalWait viewer counted)])),
    ("product_detail", pure ([false, true].map fun own => [toJson own, toJson (AcBoard.productDetail own)])),
    ("product_line", pure ([false, true].flatMap fun goal => [false, true].flatMap fun working =>
      [false, true].map fun waiting => [toJson goal, toJson working, toJson waiting,
        toJson (AcBoard.productRow goal working waiting == .line)])),
    ("dates_acceptance", pure ([false, true].flatMap fun accepted => [false, true].flatMap fun accepts =>
      [false, true].map fun current => [toJson accepted, toJson accepts, toJson current,
        toJson (AcBoard.datesAcceptance accepted accepts current)])),
    ("accepted_rank", pure ([false, true].map fun dated => [toJson dated, toJson (AcBoard.acceptedRank dated)])),
    ("shown", pure [[toJson AcBoard.latestShown, toJson AcBoard.moreShown]])
  ]
}

private def deliveryStatusRows : List (List Json) :=
  [false, true].flatMap fun posted =>
    [false, true].flatMap fun assigned =>
      [false, true].flatMap fun acknowledged =>
        [false, true].flatMap fun sent =>
          [false, true].map fun seen =>
            let status := AcDelivery.status posted assigned acknowledged sent seen
            [toJson posted, toJson assigned, toJson acknowledged, toJson sent, toJson seen,
              toJson status.name]

private def deliveryManualCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [("status", pure deliveryStatusRows)]
}

private def workspaceManualCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [
    ("command_descriptions", pure (match AcWorkspace.commandDescriptions with
      | .arr rows => rows.toList.zipIdx.map fun (row, index) => [toJson index, row]
      | _ => []))
  ]
}

private def composeOutputCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [("source", pure [[toJson AcCompose.tsSource]])]
}

private def repositoryOutputCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [("source", pure [[toJson AcRepository.tsSource]])]
}

private def boardOutputCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [
    ("header", pure [[toJson "// Generated from journal/spec/Board/Work.lean.\n"]]),
    ("tally", pure [[toJson AcBoard.tallyTs]]),
    ("settled", pure [[toJson AcBoard.settledTs]]),
    ("place", pure [[toJson AcBoard.placeTs]]),
    ("additional_wait", pure [[toJson AcBoard.additionalWaitTs]]),
    ("product_detail", pure [[toJson AcBoard.productDetailTs]]),
    ("product_line", pure [[toJson AcBoard.productLineTs]]),
    ("dates_acceptance", pure [[toJson AcBoard.datesAcceptanceTs]]),
    ("accepted_rank", pure [[toJson AcBoard.acceptedRankTs]]),
    ("shown", pure [[toJson AcBoard.shownTs]])
  ]
}

private def deliveryOutputCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [("source", pure [[toJson AcDelivery.tsSource]])]
}

private def workspaceOutputCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [("source", pure [[toJson AcWorkspace.rustCommands]])]
}

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] => Translate.generate artifacts
  | ["check-generated"] => Translate.checkGenerated artifacts
  | ["rules"] => (← IO.getStdout).putStr readable; return 0
  | "cases" :: wanted =>
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJsonFor wanted [("journal", translated), ("origin", AcSourceOrigin.rules), ("board", AcBoard.rules), ("workspace", AcWorkspace.rules), ("promise", AcPromise.rules),
      ("delivery", AcDelivery.rules), ("wiki", AcPublication.rules), ("worker", AcWorker.rules), ("landing", AcLanding.rules), ("rotation", AcRotation.rules), ("compose", AcCompose.rules), ("repository", AcRepository.rules), ("provider", providerCases), ("delivery-manual", deliveryManualCases), ("workspace-manual", workspaceManualCases), ("board-source", boardSourceCases), ("generated-output::provider", providerOutputCases), ("generated-output::compose", composeOutputCases), ("generated-output::repository", repositoryOutputCases), ("generated-output::board", boardOutputCases), ("generated-output::delivery", deliveryOutputCases), ("generated-output::workspace", workspaceOutputCases)])).compress
    return 0
  | ["receipt-cases"] =>
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("receipt", AcDelivery.receiptModule)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: journalspec generate | check-generated | rules | cases [rule-prefix...] | receipt-cases"
    return 2
