use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Baseline {
    #[serde(default)]
    pub median: bool,
    #[serde(default)]
    pub opened_by_median: bool,
    pub origin: Option<String>,
    pub id: String,
    pub rev: String,
    pub ms: f64,
    pub at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<timing::Build>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paired_ms: Option<f64>,
}

impl Baseline {
    pub fn limit_ms(&self) -> f64 {
        self.paired_ms.unwrap_or(self.ms)
    }

    pub fn tighten(&mut self, current_ms: f64, slowdown: Option<f64>) {
        let Some(slowdown) = slowdown else { return };
        let paired = (current_ms / slowdown).max(FLOOR_MS);
        if paired < self.limit_ms() {
            self.paired_ms = Some(paired);
        }
    }

    pub fn against(&self, ms: f64) -> String {
        let history = format!(
            "{} at {} ({:.3} ms), {:.2}x",
            self.rev,
            self.at,
            self.ms,
            ms / self.ms
        );
        match self.paired_ms {
            Some(paired) => format!(
                "{history}; same-host pairs put that baseline at {paired:.3} ms, {:.2}x",
                ms / paired
            ),
            None => history,
        }
    }
}
