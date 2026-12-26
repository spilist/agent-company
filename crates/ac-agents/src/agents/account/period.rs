pub fn display_period(label: &str, index: usize) -> String {
    let duration = |s: &str| {
        s.strip_suffix('m')
            .is_some_and(|n| n.parse::<u32>().is_ok())
    };
    match label {
        "5h"
        | "7d"
        | "month"
        | "weekly"
        | "window"
        | "primary"
        | "secondary"
        | "Spark 5h"
        | "Spark 7d"
        | "GPT-5.3-Codex-Spark 5h"
        | "GPT-5.3-Codex-Spark 7d" => label.into(),
        s if duration(s) => s.into(),
        _ => {
            let suffix = label.split_whitespace().next_back().unwrap_or("");
            let suffix = if matches!(suffix, "5h" | "7d") || duration(suffix) {
                suffix
            } else {
                ""
            };
            format!("Limit {} {suffix}", index + 1).trim_end().into()
        }
    }
}
