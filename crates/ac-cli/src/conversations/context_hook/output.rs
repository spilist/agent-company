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
