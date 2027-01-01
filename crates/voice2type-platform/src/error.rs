use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlatformError {
    Unsupported(&'static str),
    Conflict(String),
    Os(String),
    Message(String),
}

impl PlatformError {
    pub fn os(context: &str, error: impl fmt::Display) -> Self {
        Self::Os(format!("{context}: {error}"))
    }

    pub fn message(message: impl Into<String>) -> Self {
        Self::Message(message.into())
    }
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(feature) => write!(f, "not supported on this system: {feature}"),
            Self::Conflict(detail) => write!(f, "shortcut conflict: {detail}"),
            Self::Os(detail) => write!(f, "{detail}"),
            Self::Message(detail) => write!(f, "{detail}"),
        }
    }
}

impl std::error::Error for PlatformError {}
