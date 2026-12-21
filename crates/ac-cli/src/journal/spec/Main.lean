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
import Concepts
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
  ("crates/ac-cli/src/journal/spec/generated/JournalRules.tla", tlaSource),
  ("docs/Concept Map.md", AcConcepts.mapSource),
  ("crates/ac-cli/src/company/concepts_generated.rs", AcConcepts.conceptsRust)]

private def journalRustOutput : String :=
  let path := "crates/ac-cli/src/journal/generated.rs"
  let paths := (toJson (path :: outputs.map Prod.fst)).compress
  rustSource ++ "\n#[rustfmt::skip]\npub const OUTPUTS: &[&str] = &" ++ paths ++ ";\n"

def artifacts : List (String × String) :=
  ("crates/ac-cli/src/journal/generated.rs", journalRustOutput) :: outputs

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
      (List.range 4).map fun category => [toJson state, toJson category, toJson (AcProvider.advance state category)])),
    ("valid", pure ((["".toList, "a".toList, "aa".toList, "a-".toList, "-a".toList,
      "a--a".toList, "0a".toList, "aA".toList].map String.ofList ++
      [String.ofList (List.replicate 64 'a'), String.ofList (List.replicate 65 'a')]).map fun value =>
      [toJson value, toJson (AcProvider.valid value)]))
  ]
}

private def providerOutputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [
    ("maximum_length", pure [[toJson (toString AcProvider.maxLength)]]),
    ("category", pure [[toJson AcProvider.categoryTable]]),
    ("transition", pure [[toJson AcProvider.transitionTable]]),
    ("invalid_category", pure [[toJson (toString AcProvider.invalidCategory)]]),
    ("start_state", pure [[toJson (toString AcProvider.startState)]]),
    ("accept_state", pure [[toJson (toString AcProvider.acceptState)]]),
    ("vectors", pure [[toJson AcProvider.expectedVectors]]),
    ("shell", pure [[toJson (AcProvider.tableShell ++ AcProvider.wrapperShell)]]),
    ("table", pure [[toJson AcProvider.tableSource]]),
    ("wrapper", pure [[toJson AcProvider.wrapperSource]]),
    ("assembled", pure [[toJson AcProvider.rustSource]]), ("artifact", pure [[toJson generated]])
  ]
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

private def repositorySourceCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [
    ("segment", pure ([false, true].flatMap fun listed => [false, true].map fun board =>
      [toJson listed, toJson board, toJson (AcRepository.segment listed board).name])),
    ("infer_page", pure ([false, true].flatMap fun explicit => [false, true].map fun unique =>
      [toJson explicit, toJson unique, toJson (AcRepository.inferPage explicit unique)])),
    ("code_reference", pure ([false, true].flatMap fun checkout => [false, true].flatMap fun path =>
      [false, true].map fun indexed => [toJson checkout, toJson path, toJson indexed,
        toJson (AcRepository.codeReference checkout path indexed)]))
  ]
}

private def composeSourceCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [
    ("recent", pure ([false, true].flatMap fun own => [false, true].map fun shown =>
      [toJson own, toJson shown, toJson (AcCompose.recent own shown)])),
    ("key", pure ([false, true].flatMap fun enter => [false, true].flatMap fun modifier =>
      [false, true].flatMap fun shift => [false, true].map fun composing =>
        [toJson enter, toJson modifier, toJson shift, toJson composing,
          toJson (AcCompose.key enter modifier shift composing).name])),
    ("echo", pure ([false, true].flatMap fun observed => [false, true].flatMap fun committed =>
      [false, true].flatMap fun pending => [false, true].flatMap fun active =>
        [false, true].map fun saving => [toJson observed, toJson committed, toJson pending,
          toJson active, toJson saving,
          toJson (AcCompose.echo observed committed pending active saving)])),
    ("recover", pure ([false, true].flatMap fun pending => [false, true].flatMap fun localText => [false, true].map fun mounted =>
      [toJson pending, toJson localText, toJson mounted, toJson (AcCompose.recover pending localText mounted)])),
    ("received", pure ([false, true].flatMap fun first => [false, true].flatMap fun current => [false, true].map fun discuss =>
      [toJson first, toJson current, toJson discuss, toJson (AcCompose.received first current discuss)])),
    ("first_read", pure ([false, true].flatMap fun narrow => [false, true].flatMap fun root =>
      [false, true].flatMap fun written => [false, true].flatMap fun saved => [false, true].map fun asked =>
        [toJson narrow, toJson root, toJson written, toJson saved, toJson asked,
          toJson (AcCompose.firstRead narrow root written saved asked)])),
    ("takes", pure ([false, true].flatMap fun got => [false, true].flatMap fun still => [false, true].map fun full =>
      [toJson got, toJson still, toJson full, toJson (AcCompose.takes got still full)])),
    ("again", pure ([false, true].flatMap fun got => [false, true].map fun still =>
      [toJson got, toJson still, toJson (AcCompose.again got still)])),
    ("takes_drafts", pure ([false, true].flatMap fun current => [false, true].map fun unchanged =>
      [toJson current, toJson unchanged, toJson (AcCompose.takesDrafts current unchanged)])),
    ("keeps_tag", pure ([false, true].map fun current => [toJson current, toJson (AcCompose.keepsTag current)])),
    ("reads_again", pure ([false, true].map fun current => [toJson current, toJson (AcCompose.readsAgain current)])),
    ("limits", pure [[toJson AcCompose.receiptTimeoutMs, toJson AcCompose.draftLimit]])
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
    ("readable", pure [[toJson AcWorkspace.readable]]),
    ("command_descriptions", pure (match AcWorkspace.commandDescriptions with
      | .arr rows => rows.toList.zipIdx.map fun (row, index) => [toJson index, row]
      | _ => []))
  ]
}

private def composeOutputCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [
    ("header", pure [[toJson "// Generated from journal/spec/Compose.lean.\n"]]),
    ("recent", pure [[toJson AcCompose.recentTs]]),
    ("key", pure [[toJson AcCompose.keyTs]]),
    ("amending", pure [[toJson AcCompose.amendingTs]]),
    ("echo", pure [[toJson AcCompose.echoTs]]),
    ("recover", pure [[toJson AcCompose.recoverTs]]),
    ("received", pure [[toJson AcCompose.receivedTs]]),
    ("first_read", pure [[toJson AcCompose.firstReadTs]]),
    ("takes", pure [[toJson AcCompose.takesTs]]),
    ("again", pure [[toJson AcCompose.againTs]]),
    ("takes_drafts", pure [[toJson AcCompose.takesDraftsTs]]),
    ("keeps_tag", pure [[toJson AcCompose.keepsTagTs]]),
    ("reads_again", pure [[toJson AcCompose.readsAgainTs]]),
    ("limits", pure [[toJson AcCompose.limitsTs]])
    ,("assembled", pure [[toJson AcCompose.tsSource]])
  ]
}

private def publicationModelCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[toJson AcPublication.rustSource]]) ::
    ("artifact", pure [[toJson generated]]) ::
    ("tla", pure [[toJson AcPublication.tlaSource]]) :: AcPublication.rules.rustCases
}

private def originOutputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[toJson AcSourceOrigin.rustSource]]) ::
    ("artifact", pure [[toJson generated]]) ::
    AcSourceOrigin.rules.rustCases
}

private def composeRustOutputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[toJson AcCompose.rustSource]]) ::
    ("artifact", pure [[toJson generated]]) ::
    AcCompose.rules.rustCases
}

private def repositoryRustOutputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[toJson AcRepository.rustSource]]) ::
    ("artifact", pure [[toJson generated]]) ::
    AcRepository.rules.rustCases
}

private def boardRustOutputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[toJson AcBoard.rustSource]]) ::
    ("artifact", pure [[toJson generated]]) ::
    AcBoard.rules.rustCases
}

private def deliveryRustOutputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[toJson AcDelivery.rustSource]]) ::
    ("artifact", pure [[toJson generated]]) ::
    AcDelivery.rules.rustCases
}

private def promiseOutputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[toJson AcPromise.rustSource]]) ::
    ("artifact", pure [[toJson generated]]) ::
    AcPromise.rules.rustCases
}

private def workerOutputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[toJson AcWorker.rustSource]]) ::
    ("artifact", pure [[toJson generated]]) ::
    AcWorker.rules.rustCases
}

private def landingOutputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[toJson AcLanding.rustSource]]) ::
    ("artifact", pure [[toJson generated]]) ::
    AcLanding.rules.rustCases
}

private def rotationOutputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[toJson AcRotation.rustSource]]) ::
    ("artifact", pure [[toJson generated]]) ::
    AcRotation.rules.rustCases
}

private def receiptModelCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [("tla", pure [[toJson AcCompose.tlaSource]])]
}

private def journalModelCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("assembled", pure [[toJson journalRustOutput]]) ::
    ("artifact", pure [[toJson generated]]) ::
    AcJournal.translated.rustCases ++ [("tla", pure [[toJson tlaSource]])]
}

private def repositoryOutputCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [
    ("header", pure [[toJson "// Generated from journal/spec/Repository.lean.\n"]]),
    ("segment", pure [[toJson AcRepository.segmentTs]]),
    ("infer_page", pure [[toJson AcRepository.inferPageTs]]),
    ("code_reference", pure [[toJson AcRepository.codeReferenceTs]]),
    ("home", pure [[toJson AcRepository.homeTs]])
    ,("assembled", pure [[toJson AcRepository.tsSource]])
  ]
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
    ,("assembled", pure [[toJson AcBoard.tsSource]])
  ]
}

private def deliveryOutputCases : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => [
    ("status", pure [[toJson AcDelivery.tsSource]]),
    ("assembled", pure [[toJson AcDelivery.tsSource]])
  ]
}

private def workspaceOutputCases (generated : String) : Translate.Module := {
  source := ""
  tests := ""
  cases := fun () => ("source", pure [[toJson AcWorkspace.rustCommands]]) ::
    ("assembled", pure [[toJson AcWorkspace.rustSource]]) ::
    ("artifact", pure [[toJson generated]]) :: AcWorkspace.rules.rustCases
}

private def artifactPath (here relative : String) : String :=
  if here.endsWith "/journal/spec" then "../../../../../" ++ relative else
    if here.endsWith "/crates/ac-cli" then "../../" ++ relative else relative

def main (args : List String) : IO UInt32 := do
  match args with
  | ["generate"] => Translate.generate artifacts
  | ["check-generated"] => Translate.checkGenerated artifacts
  | ["rules"] => (← IO.getStdout).putStr readable; return 0
  | "cases" :: wanted =>
    let cwd ← IO.currentDir
    let here := cwd.toString
    let generatedPath := if here.endsWith "/journal/spec" then "../generated.rs" else
      if here.endsWith "/crates/ac-cli" then "src/journal/generated.rs" else "crates/ac-cli/src/journal/generated.rs"
    let generated ← IO.FS.readFile generatedPath
    let readArtifact := fun relative => IO.FS.readFile (artifactPath here relative)
    let provider ← readArtifact "crates/ac-cli/src/workspace/provider/generated.rs"
    let publication ← readArtifact "crates/ac-cli/src/workspace/wiki/generated.rs"
    let origin ← readArtifact "crates/ac-cli/src/workspace/source_inventory/generated.rs"
    let compose ← readArtifact "crates/ac-cli/src/workspace/drafts/generated.rs"
    let repository ← readArtifact "crates/ac-cli/src/workspace/repositories/generated.rs"
    let board ← readArtifact "crates/ac-cli/src/workspace/board/generated.rs"
    let delivery ← readArtifact "crates/ac-cli/src/workspace/delivery/generated.rs"
    let promise ← readArtifact "crates/ac-cli/src/workspace/promise_generated.rs"
    let worker ← readArtifact "crates/ac-cli/src/workspace/worker/generated.rs"
    let landing ← readArtifact "crates/ac-cli/src/workspace/landing/generated.rs"
    let rotation ← readArtifact "crates/ac-cli/src/workspace/worker/rotation_generated.rs"
    let workspace ← readArtifact "crates/ac-cli/src/workspace/generated.rs"
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJsonFor wanted [
      ("journal", translated), ("origin", AcSourceOrigin.rules), ("board", AcBoard.rules),
      ("workspace", AcWorkspace.rules), ("promise", AcPromise.rules), ("delivery", AcDelivery.rules),
      ("wiki", AcPublication.rules), ("worker", AcWorker.rules), ("landing", AcLanding.rules),
      ("rotation", AcRotation.rules), ("compose", AcCompose.rules), ("repository", AcRepository.rules),
      ("provider", providerCases), ("delivery-manual", deliveryManualCases), ("workspace-manual", workspaceManualCases),
      ("board-source", boardSourceCases), ("repository-source", repositorySourceCases), ("compose-source", composeSourceCases),
      ("generated-output::provider", providerOutputCases provider), ("generated-output::compose", composeOutputCases),
      ("generated-output::repository", repositoryOutputCases), ("generated-output::board", boardOutputCases),
      ("generated-output::delivery", deliveryOutputCases), ("generated-output::workspace", workspaceOutputCases workspace),
      ("generated-output::receipt", receiptModelCases), ("generated-output::publication", publicationModelCases publication),
      ("generated-output::journal", journalModelCases generated), ("generated-output::origin", originOutputCases origin),
      ("generated-output::promise", promiseOutputCases promise), ("generated-output::worker", workerOutputCases worker),
      ("generated-output::landing", landingOutputCases landing), ("generated-output::rotation", rotationOutputCases rotation),
      ("generated-output::compose-rust", composeRustOutputCases compose), ("generated-output::repository-rust", repositoryRustOutputCases repository),
      ("generated-output::board-rust", boardRustOutputCases board), ("generated-output::delivery-rust", deliveryRustOutputCases delivery)
    ])).compress
    return 0
  | ["receipt-cases"] =>
    (← IO.getStdout).putStrLn (← IO.ofExcept (Translate.casesJson [("receipt", AcDelivery.receiptModule)])).compress
    return 0
  | _ =>
    (← IO.getStderr).putStrLn "usage: journalspec generate | check-generated | rules | cases [rule-prefix...] | receipt-cases"
    return 2
