The [input visibility](<../../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) contract defines the reviewed outcome.
The independent implementation reviews blocked the first candidate and the parent repaired their findings before shipment.
The reviewed source and verdicts remain distinct from installed behavior and human acceptance.

| Subject | Perspective | Verdict | Findings and disposition |
|---|---|---|---|
| `8484925` | `/root/visibility_impl_intent`: consumer and browser | block | A long overview card title collapsed under a multi-line status; a committed request with a lost response could be mistaken for the prior saved message; stale-route tests did not establish a new render. Act Before Ship: preserve card content, bind the prior message at submission, and observe a changed rendered sentinel. |
| `8484925` | `/root/visibility_impl_state`: identity and recovery | block | A pre-commit poll could outlive a successful submission and make an older read look current; a response from one actor could clear another actor's saved request; stale/digest tests could pass without a new observation. Act Before Ship: retain a committed indication until a later observation, bind response effects to actor and key, and verify the rendered snapshot. |
| `0a43290` | `/root/visibility_impl_state`: bounded repair | block | The original races were addressed, but clearing a rejected request suppressed its error, and network response arrival still did not prove a new render. Act Before Ship: preserve the active rejection context and wait for a visible per-snapshot sentinel. |
| `61ea350` | `/root/visibility_impl_intent`: bounded consumer repairs | pass for bounded repair | The reviewer rebuilt the exact revision in an isolated checkout; three targeted browser tests passed. Prior-message identity, long-card title and snapshot-specific render were checked. Installed behavior, the full contract matrix and physical mobile browsers were excluded. |
| `61ea350` | `/root/visibility_impl_state`: rejection and rendered observation | pass for bounded repair | The rejection context survives clearing pending, and the tests observe the visible error, retained draft and snapshot-specific rendered title. The reviewer ran seven browser tests against existing assets without independently binding those assets to the commit; production and unrelated behavior were excluded. |

The repairs include controlled browser cases for a held pre-commit poll, held post-commit observation, actor switching, a committed request with a lost response, rejected input, and long card content at desktop and mobile widths.
The tests also use the actual controller for waiting, uncertain submission, acceptance, acknowledgement and a separately posted reply.
These are isolated browser and controller observations, not evidence of physical mobile browsers or installed consumer acceptance.
