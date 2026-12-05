import Contract

open AcConversations

def main (args : List String) : IO UInt32 := do
  let path := "crates/ac-cli/src/conversations/generated.rs"
  match args with
  | ["generate"] =>
    IO.FS.writeFile path rustSource
    return 0
  | ["check-generated"] =>
    if (← IO.FS.readFile path) == rustSource then return 0
    (← IO.getStderr).putStrLn s!"{path}: must match its specification. Run make generate and review the diff."
    return 1
  | _ =>
    (← IO.getStderr).putStrLn "usage: conversationspec generate | check-generated"
    return 2
