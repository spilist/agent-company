use super::{Result, generated};
use serde_json::{Value, json};

pub fn describe(names: &[&str]) -> Result<Value> {
    let commands: Vec<Value> = serde_json::from_str(generated::COMMAND_DESCRIPTIONS)?;
    let selected = names
        .iter()
        .map(|name| {
            commands
                .iter()
                .find(|command| command["operation"] == *name)
                .cloned()
                .ok_or_else(|| {
                    format!("Unknown workspace operation {name}; run ac workspace describe")
                })
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(json!({
        "operations": commands.iter().map(|command| &command["operation"]).collect::<Vec<_>>(),
        "commands": selected,
        "request": {
            "key": "Choose one stable request identity. Persist the exact request before sending; replay identical bytes/key after an uncertain response.",
            "acting": "Only with the store's administration key: the registered session on whose behalf the request is made. That session's own credential accompanies the request as proof; `ac workspace apply` takes its file as a last argument. Omitted otherwise.",
            "command": "Set operation to its listed wire name and supply its fields. Do not include actor. The credential determines identity; this guide grants no authority."
        },
        "values": {
            "scalars": "String is a JSON string; u64 is a nonnegative integer; bool is true or false. Vec<T> is an array of T. Option<T> accepts null or T; supply gate as {status: pass, fail, or not_run, observation: nonblank text} (omitting it records not_run), and gate fail does not block assess.",
            "basis": "Copy the selected thread.basis from the latest authenticated show response, unchanged. Reread after changing messages, context or task state.",
            "expected": "Copy thread.basis.task.expected for this task; do not substitute the full conversation basis.",
            "source": "Copy a preserved user source {session,event,snapshot} from the conversation or applicable creation grant/commission. An assistant-authored operational message is not a new human source.",
            "evidence": format!("An array of {{reference: string, observation: string}}. Retain real observations. {}", crate::journal::generated::guard_meaning(crate::journal::generated::Guard::Counterexample)),
            "requirements": "For open, work and revise, start one numbered condition with '1. Counterexample: <wrong outcome>' drawn from the original request. State how to distinguish it on the following line.",
            "target": "Copy a snapshot thread.target. links and affects are arrays of those target objects; an empty array is valid when no other target is affected.",
            "attention": "Use owner, main, commander or none for the frame's attention owner; this does not grant authority.",
            "mission": "For a new interpretation set mission and mission_revision to null. For work, copy the existing mission ID and its latest revisions entry's revision.",
            "session": "Use a registered workspace session ID. Null follows main for new conversations/work; it does not identify a provider UUID.",
            "readings": "For observe: the reporting identity's whole current set, an array of {subject, level, summary}. level is ok, attention or unknown; subject and summary are one line each and summary may be empty. A subject left out is removed. Readings are listed under conditions in show and inbox, start no turn and grant no authority. For retract: subjects to remove from your own set. Supply report_sequence from show to refuse removal after a new report. Omission or null removes those subjects unconditionally. For end_reporter: reporter is the stopped reporter's session, report_sequence and observed_at are copied together from one of its conditions in show, and reason names who decided and the comment that says why; a report that arrived since refuses it.",
            "receipts": "Successful interpret/work returns result.object. take/report returns result.key (the sortie/report identity). A receipt is not consumer acceptance.",
            "handoff": "While the automatic queue serves ac, a report with a passing gate and a full commit carries exactly one evidence row ac:queue (decision or routine, verified public work only) or one ac:outside-queue row whose observation says why; otherwise it is refused and the take stays open. result.handoff.status is handoff_recorded, outside_queue, not_queued or not_applicable; an unpassed report with no row is accepted and reported not_queued with the missing condition and next step.",
            "release": "release_target sets a repository destination, host and dedicated registered executor session. settings maps environment variable names to readiness booleans only. expected is null for creation or the current release_targets[destination].key for updates and release. Request a full lowercase Git commit. Only that executor can release_claim with the request key and verified_revision. Dispatch only on dispatch=true. After loss or uncertainty never retry the effect. Once settled, release_observation reports the actual commit (or absent) for the claim key.",
            "advanced": "Composite review/adoption objects follow the colocated wiki contract. describe exposes generated command fields and guards, not a complete JSON Schema or a substitute for current authority checks."
        }
    }))
}
