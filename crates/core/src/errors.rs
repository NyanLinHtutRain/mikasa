#[derive(Debug, thiserror::Error)]
pub enum OpError {
    #[error("{0}")]
    InvalidOptions(String),
}
