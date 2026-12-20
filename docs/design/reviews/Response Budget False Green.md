# Response budget false green

The board performance panel could say “Within budget” after two healthy first-view reads even though the board gzip response had never been measured. The required invariant is that all three budgets have confirmed healthy evidence before the aggregate says healthy; warning and attention must still surface when any budget reaches them.

The producer held three independent levels, but its aggregate healthy branch checked only the first two. The consumer displayed the aggregate as a verdict for both response sizes. A persisted report also retained that aggregate across restart, so changing only the update path would leave the old false green visible. The smallest detection gap was an assertion after first-only reads followed by board reads, plus a read of a legacy serialized report before any new sample.

The generated budget transition still governs each individual budget. The handwritten aggregate now derives the verdict from all three levels on both update and read. The model test checks first-only, one board, and two board readings; the legacy read test covers the persistence boundary. The phone fixture checks the consumer's unconfirmed and healthy labels separately; it does not prove actual HTTP measurement or installed-store latency.

Sibling decisions: other budget levels use the same aggregate and are included in the check; warning and attention retain priority. Stale readings remain explicitly labeled stale, an existing intentional boundary. The incident detector and its queued recovery use different state and are outside this repair; earlier task evidence covers them. Independent design critiques found the persisted-report boundary, and delivered review is appropriate for this visible verdict.
