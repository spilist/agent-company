/// Why the exit of worker NAME was not typed into PANE and who acts, for a local `ac worker pass`.
pub fn exit_summary(name: &str, pane: &str, reason: &str) -> String {
    summary(name, pane, reason, "then run ac worker pass")
}

/// The same for a worker a peer follows: its next tick tries the exit again by itself.
pub fn peer_exit_summary(name: &str, pane: &str, reason: &str) -> String {
    summary(
        name,
        pane,
        reason,
        "and the next peer tick tries the exit again",
    )
}

fn summary(name: &str, pane: &str, reason: &str, then: &str) -> String {
    let mut bare = reason;
    while let Some(rest) = bare.strip_prefix("overlord: ") {
        bare = rest;
    }
    let shown: String = reason.chars().take(60).collect();
    let action = match bare {
        "pane does not run an agent" => {
            "Ask the pane owner to close the pane or confirm session registration.".to_owned()
        }
        "agent state is unknown" => {
            format!("Wait for overlord to report the state of pane {pane}, {then}.")
        }
        "agent state is a guess" => {
            format!("Wait for overlord to report the exact state of pane {pane}, {then}.")
        }
        "agent is not idle" => {
            format!("Wait for the agent in pane {pane} to be idle, {then}.")
        }
        "agent waits for an answer" => {
            format!("Answer the question in pane {pane}, {then}.")
        }
        "agent input is not clear" => format!(
            "Input in pane {pane} is not confirmed empty. Ask the pane owner to check, {then}."
        ),
        "agent does not report whether its input is clear" => format!(
            "Check the input in pane {pane} and ask the pane owner whether it holds a draft, {then}."
        ),
        "pane is in a tmux mode" => {
            format!("Exit tmux mode in pane {pane}, {then}.")
        }
        "pane does not run the expected session" => {
            format!("Ask the pane owner to check that pane {pane} runs this session, {then}.")
        }
        "exit not typed" => {
            format!("Ask the pane owner to close pane {pane} or confirm session registration.")
        }
        _ => format!(
            "Ask the pane owner to check pane {pane} ({shown}), {then}. Do not type into the pane."
        ),
    };
    let summary = format!("Worker {name} exit blocked in pane {pane}: {shown}. {action}");
    if summary.chars().count() <= 300 {
        summary
    } else {
        summary.chars().take(300).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::exit_summary;

    fn shown(reason: &str) -> String {
        exit_summary("w5", "%5", reason)
    }

    #[test]
    fn each_reason_names_the_pane_and_its_action() {
        let cases = [
            (
                "overlord: agent input is not clear",
                "Input in pane %5 is not confirmed empty",
            ),
            (
                "overlord: agent waits for an answer",
                "Answer the question in pane %5",
            ),
            (
                "overlord: agent is not idle",
                "Wait for the agent in pane %5 to be idle",
            ),
            (
                "overlord: agent state is unknown",
                "Wait for overlord to report the state of pane %5",
            ),
            (
                "overlord: agent state is a guess",
                "Wait for overlord to report the exact state of pane %5",
            ),
            (
                "overlord: agent does not report whether its input is clear",
                "ask the pane owner whether it holds a draft",
            ),
            (
                "overlord: pane is in a tmux mode",
                "Exit tmux mode in pane %5",
            ),
            (
                "overlord: pane does not run the expected session",
                "Ask the pane owner to check that pane %5 runs this session",
            ),
            (
                "overlord: pane does not run an agent",
                "Ask the pane owner to close the pane or confirm session registration",
            ),
            (
                "exit not typed",
                "Ask the pane owner to close pane %5 or confirm session registration",
            ),
        ];
        for (reason, action) in cases {
            let summary = shown(reason);
            assert!(summary.contains("%5"), "{reason}: {summary}");
            assert!(summary.contains(action), "{reason}: {summary}");
            assert!(summary.chars().count() <= 300, "{reason}: {summary}");
        }
    }

    #[test]
    fn a_peer_hold_names_the_pane_its_owner_and_the_retry() {
        let summary = super::peer_exit_summary(
            "w5",
            "%5",
            "overlord: agent does not report whether its input is clear",
        );
        assert!(
            summary.starts_with("Worker w5 exit blocked in pane %5"),
            "{summary}"
        );
        assert!(
            summary.contains("ask the pane owner whether it holds a draft"),
            "{summary}"
        );
        assert!(
            summary.contains("the next peer tick tries the exit again"),
            "{summary}"
        );
        assert!(!summary.contains("ac worker pass"), "{summary}");
    }

    #[test]
    fn a_new_reason_falls_back_and_a_long_one_is_truncated() {
        let summary = shown("overlord: some new tmux failure");
        assert!(summary.contains("%5"));
        assert!(summary.contains("Ask the pane owner to check pane %5"));
        assert!(summary.contains("Do not type into the pane"));
        let long = shown(&format!("overlord: {}", "x".repeat(500)));
        assert!(long.chars().count() <= 300, "{}", long.chars().count());
    }
}
