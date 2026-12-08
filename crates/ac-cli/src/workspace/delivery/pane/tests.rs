use super::*;

#[test]
fn screens_captured_from_real_terminals_are_classified() {
    // Composer lines as captured with styling from Claude Code 2.1.337 and Codex 0.174.0.
    let claude = |input: &str, footer: &str| {
        format!(
            "earlier output\n\u{1b}[39m❯\u{a0}{input}\u{1b}[7m \u{1b}[0m\u{1b}[39m\u{1b}[49m\n────\n  ⏵⏵ bypass permissions on (shift+tab to cycle){footer}\n"
        )
    };
    let codex = |input: &str| {
        format!(
            "  Worked for 11s\n\u{1b}[1m›\u{1b}[0m\u{1b}[39m\u{1b}[49m {input}\n  GPT · agent-company\n"
        )
    };
    let placeholder = "\u{1b}[2mAsk Codex to do anything\u{1b}[0m\u{1b}[39m\u{1b}[49m";
    assert_eq!(classify(&claude("", " · ← 1 agent")).0, Availability::Idle);
    assert_eq!(classify(&codex(placeholder)).0, Availability::Idle);
    for drafted in [claude("DRAFT-xyz", ""), codex("DRAFT-xyz")] {
        let (availability, detail) = classify(&drafted);
        assert_eq!(availability, Availability::Busy);
        assert!(detail.contains("already holds text"));
    }
    // While a turn runs, Claude Code echoes the prompt above and dims its hints.
    let running = format!(
        "❯ Agent Company delivery x\n{}",
        claude("", "\u{1b}[2m · esc to interrupt · ← 1 agent\u{1b}[0m")
    );
    assert_eq!(classify(&running).0, Availability::Busy);
    let echoed = format!("❯ Agent Company delivery x\n● done\n{}", claude("", ""));
    assert_eq!(classify(&echoed).0, Availability::Idle);
    let working = format!(
        "› earlier prompt\n◦ Working (2s • esc to interrupt)\n{}",
        codex(placeholder)
    );
    assert_eq!(classify(&working).0, Availability::Busy);
    let dialog = "  1. Run without daemon this time\n  2. Restart with these settings (recommended)\n› 3. Cancel\n";
    assert_ne!(classify(dialog).0, Availability::Idle);
    let asking = format!(
        "Do you want to proceed?\n❯ 1. Yes\n  2. No\n{}",
        claude("", "")
    );
    assert_eq!(classify(&asking).0, Availability::Question);
    assert_eq!(classify("$ \nplain shell\n").0, Availability::Unavailable);
    // Colour arguments are not attributes, so a coloured draft is still a draft.
    for coloured in [
        "\u{1b}[38;2;177;185;249m/clear\u{1b}[39m",
        "\u{1b}[38;5;7mdraft\u{1b}[39m",
        "\u{1b}[7mx\u{1b}[27m",
    ] {
        assert_eq!(classify(&claude(coloured, "")).0, Availability::Busy);
    }
    // Codex wraps a long pasted line far above its footer; it is still a draft.
    let wrapped = format!(
        "› Agent Company delivery x\n{}  GPT\n",
        "  more\n".repeat(20)
    );
    assert!(classify(&wrapped).1.contains(HOLDS_TEXT));
    let stale = format!("❯\n{}", "transcript line\n".repeat(7));
    assert_eq!(classify(&stale).0, Availability::Unavailable);
    let confirm = format!("Enter to confirm · Esc to cancel\n{}", claude("", ""));
    assert_eq!(classify(&confirm).0, Availability::Question);
    assert_eq!(classify("").0, Availability::Unavailable);
}
