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
    #[serde(default)]
    pub contradicted: bool,
    #[serde(default)]
    pub noted: bool,
}

impl Baseline {
    pub fn against(&self, ms: f64) -> String {
        let history = format!(
            "{} at {} ({:.3} ms), {:.2}x",
            self.rev,
            self.at,
            self.ms,
            ms / self.ms
        );
        if self.contradicted {
            format!(
                "{history}; same-host pairs reproduced a slowdown this history does not show, so only pairs showing a clearly faster build close it"
            )
        } else {
            history
        }
    }
}
