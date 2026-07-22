use thiserror::Error;

#[derive(Debug, Error)]
pub enum WyrmError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("TLS error: {0}")]
    Tls(#[from] rustls::Error),

    #[error("config error: {0}")]
    Config(String),

    #[error("certificate generation error: {0}")]
    CertGen(#[from] rcgen::Error),
}

pub type Result<T> = std::result::Result<T, WyrmError>;
