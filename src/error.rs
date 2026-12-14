use core::fmt;

/// An error produced while validating public inputs or an untrusted hint.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum VerifyError {
    /// A public input violates the API's preconditions.
    InvalidInput(&'static str),
    /// A prover-supplied witness failed a soundness check.
    InvalidHint(&'static str),
    /// A raw hint ended before all required fields were read.
    UnexpectedEnd,
    /// A raw hint contained bytes after the expected witness.
    TrailingBytes,
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(message) => write!(f, "invalid input: {message}"),
            Self::InvalidHint(message) => write!(f, "invalid hint: {message}"),
            Self::UnexpectedEnd => f.write_str("unexpected end of hint"),
            Self::TrailingBytes => f.write_str("trailing bytes after hint"),
        }
    }
}

impl core::error::Error for VerifyError {}
