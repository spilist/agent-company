/// What the last pickup pass could not start: some tasks, every task until its own next try, or
/// every task until someone acts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Failing {
    Task,
    Retry,
    Act,
}

#[derive(Debug)]
pub(crate) struct StartFailure {
    pub message: String,
    pub every_task: bool,
}

impl StartFailure {
    pub(super) fn pre(message: String) -> Self {
        Self {
            message,
            every_task: false,
        }
    }

    pub(super) fn every_task<E: std::fmt::Display>(error: E) -> Self {
        Self {
            message: error.to_string(),
            every_task: true,
        }
    }

    pub(super) fn held<E: std::fmt::Display>(error: E) -> Self {
        Self::pre(error.to_string())
    }
}

impl std::fmt::Display for StartFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for StartFailure {}

impl From<String> for StartFailure {
    fn from(message: String) -> Self {
        Self::pre(message)
    }
}

impl From<&str> for StartFailure {
    fn from(message: &str) -> Self {
        Self::pre(message.to_owned())
    }
}

impl From<std::io::Error> for StartFailure {
    fn from(error: std::io::Error) -> Self {
        Self::pre(error.to_string())
    }
}

impl From<serde_json::Error> for StartFailure {
    fn from(error: serde_json::Error) -> Self {
        Self::pre(error.to_string())
    }
}

impl From<Box<dyn std::error::Error>> for StartFailure {
    fn from(error: Box<dyn std::error::Error>) -> Self {
        Self::pre(error.to_string())
    }
}
