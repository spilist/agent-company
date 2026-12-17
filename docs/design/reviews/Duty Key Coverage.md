The [duty comparison](<../Proofs Replace Tests.md>) must exercise the Rust formatter for every author the old comparison formatted, including the author of the foreign key.

Inserting `assert_ne!(author, "worker-b")` into `duty_key` failed the old Rust test but passed the first generated version.
The old test constructed a foreign key in Rust before passing it to the permission check.
The [generator](../../../crates/ac-cli/src/workspace/duty/spec/Main.lean) instead computes that input in Lean, and the Rust loop formats only the actors in the sample list.
Checking the foreign key therefore preserved the permission call while losing the formatter call.

Adding the foreign author to the actors restores that call for every sampled number.
The same injected panic now fails the generated test.
The other old formatter calls already use sampled actors, and the malformed keys remain permission inputs only.
The exhaustive scalar comparison exercises a separate predicate and gives no guarantee for unsampled keys.
Independent review should compare the inputs to each compiled function whenever generation moves fixture construction across the language boundary.
