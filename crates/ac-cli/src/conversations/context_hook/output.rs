use ac_agents::{Agent, Moment};

pub(super) fn format_output(
    adapter: &dyn Agent,
    moment: Moment,
    output: &str,
    stale: bool,
) -> String {
    if !stale || matches!(moment, Moment::Boundary | Moment::PreTool | Moment::Stop) {
        return output.into();
    }
    let warning = "Agent Company used the last verified context-hook version while sources have changed; rebuild with cargo xtask context-hook-build.";
    let recovered = format!(
        "Recovery was produced by the previous verified build; current source changes are not included.\n{output}"
    );
    let context = (moment != Moment::Prompt).then_some(&recovered[..]);
    adapter.render(moment, Some(warning), context)
}

pub(super) fn append_excerpt(out: &mut String, label: &str, text: &str, limit: usize) {
    let excerpt: String = text.chars().take(limit).collect();
    let truncated = excerpt.len() < text.len();
    out.push_str(&format!(
        "{label}: {excerpt}{}\n",
        if truncated {
            " [truncated; read the original]"
        } else {
            ""
        }
    ));
}
