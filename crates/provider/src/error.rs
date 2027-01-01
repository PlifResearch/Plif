use plif_protocol::AssistantMessage;

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("could not build the HTTP client: {0}")]
    Setup(String),
    #[error("the API key was rejected: {0}")]
    Unauthorized(String),
    #[error("insufficient balance on the provider account (402): {0}")]
    InsufficientBalance(String),
    #[error("the provider rejected the request ({status}): {message}")]
    Rejected { status: u16, message: String },
    #[error("unexpected data in the response stream: {0}")]
    Protocol(String),
    #[error("gave up after {attempts} attempts: {last}")]
    RetriesExhausted { attempts: u32, last: String },
    #[error("could not reach the provider: {0}")]
    Unreachable(String),
    #[error("cancelled")]
    Cancelled(AssistantMessage),
}
