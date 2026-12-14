/// Why the exit of worker NAME was not typed into PANE and who acts, for a local `ac worker pass`.
pub fn exit_summary(name: &str, pane: &str, reason: &str) -> String {
    let then = "then run ac worker pass";
    summary(name, pane, reason, then, then)
}

/// The same for a worker a peer follows. Its next tick tries the exit again by itself, and once a
/// person quit the agent it releases a clean slot (`stand` in Worker.lean); closing the window
/// instead kills `enter` before it writes the exit status, and the slot stays held.
pub fn peer_exit_summary(name: &str, pane: &str, reason: &str) -> String {
    let then = "and the next peer tick tries the exit again";
    summary(
        name,
        pane,
        reason,
        then,
        "and the next peer tick releases a clean slot",
    )
}

/// THEN follows an action after which the exit can be typed; QUIT follows a person quitting an
/// agent whose input Overlord cannot vouch for, as for every OpenCode session.
fn summary(name: &str, pane: &str, reason: &str, then: &str, quit: &str) -> String {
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
            "Nothing is typed. Ask the pane owner to copy out any unsent text, then quit the agent in pane {pane}, not its window, {quit}."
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
                "Ask the pane owner to copy out any unsent text, then quit the agent in pane %5, not its window, then run ac worker pass",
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
    fn a_peer_hold_names_the_pane_its_owner_and_what_ends_it() {
        // Input nobody can vouch for is never typed into: only a person's quit ends the hold.
        let unread = super::peer_exit_summary(
            "ar-3dcd567aa0f728f4-2",
            "%125",
            "overlord: agent does not report whether its input is clear",
        );
        assert!(
            unread.starts_with("Worker ar-3dcd567aa0f728f4-2 exit blocked in pane %125"),
            "{unread}"
        );
        assert!(unread.ends_with("Ask the pane owner to copy out any unsent text, then quit the agent in pane %125, not its window, and the next peer tick releases a clean slot."), "{unread}");
        assert!(
            !unread.contains("tries the exit again") && !unread.contains("ac worker pass"),
            "{unread}"
        );
        // A draft Overlord can see clears when its owner sends or empties it.
        let draft = super::peer_exit_summary("w5", "%5", "overlord: agent input is not clear");
        assert!(
            draft.contains(
                "Ask the pane owner to check, and the next peer tick tries the exit again"
            ),
            "{draft}"
        );
        assert!(!draft.contains("ac worker pass"), "{draft}");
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
