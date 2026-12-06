use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub struct Error {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: &'static str,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message)
    }
}
impl std::error::Error for Error {}
impl Error {
    pub fn new(status: StatusCode, code: &'static str, message: &'static str) -> Self {
        Self {
            status,
            code,
            message,
        }
    }
    pub fn denied() -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            "unexposed",
            "This path is not exposed for file browsing.",
        )
    }
    pub fn changed() -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "changed",
            "The file or directory changed. Load its current observation explicitly.",
        )
    }
    pub fn unavailable() -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "unavailable",
            "File browsing is unavailable. The last observation is not current.",
        )
    }
    pub fn auth() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "authentication",
            "The file read session is absent, expired or no longer authorized. Reconnect to read files.",
        )
    }
    pub fn unsupported() -> Self {
        Self::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported",
            "This entry cannot be opened in this view.",
        )
    }
    pub fn io(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::NotFound => Self::new(
                StatusCode::NOT_FOUND,
                "missing",
                "The exposed entry is missing.",
            ),
            io::ErrorKind::PermissionDenied => Self::denied(),
            _ => Self::unavailable(),
        }
    }
}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(serde_json::json!({"code": self.code, "error": self.message})),
        )
            .into_response()
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FileRef {
    pub root: String,
    #[serde(default)]
    pub path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub host: String,
    pub roots: Vec<ExposureConfig>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExposureConfig {
    pub id: String,
    pub label: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Directory,
    Markdown,
    Text,
    Image,
    Pdf,
    Audio,
    Video,
    Download,
    Unsupported,
}

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub reference: FileRef,
    pub name: String,
    pub kind: Kind,
    pub mime: String,
    pub size: u64,
    pub version: String,
    pub observed_at: u64,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
pub fn random() -> Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| Error::unavailable())?;
    Ok(crate::storage::digest(&bytes))
}
pub fn encode(value: &str) -> String {
    percent_encoding::utf8_percent_encode(value, percent_encoding::NON_ALPHANUMERIC).to_string()
}
