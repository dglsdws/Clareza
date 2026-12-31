use clareza_i18n::t;
use thiserror::Error;

/// Kind of problem found while reading.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ErrorKind {
    #[error("{}", t!("read-missing-magic"))]
    MissingMagic,
    #[error("{}", t!("read-missing-header"))]
    MissingHeader,
    #[error("{}", t!("read-missing-data-section"))]
    MissingDataSection,
    #[error("{}", t!("read-file-too-large"))]
    FileTooLarge,
    #[error("{}", t!("read-unexpected-eof"))]
    UnexpectedEof,
    #[error("{}", t!("read-expected", expected = .expected, found = .found))]
    Expected {
        expected: &'static str,
        found: String,
    },
    #[error("{}", t!("read-invalid-entity-id"))]
    InvalidEntityId,
    #[error("{}", t!("read-duplicate-entity-id", id = .0))]
    DuplicateEntityId(u32),
    #[error("{}", t!("read-unterminated-string"))]
    UnterminatedString,
    #[error("{}", t!("read-unterminated-binary"))]
    UnterminatedBinary,
    #[error("{}", t!("read-unterminated-comment"))]
    UnterminatedComment,
    #[error("{}", t!("read-unbalanced-parens"))]
    UnbalancedParens,
    #[error("{}", t!("read-invalid-number", text = .0))]
    InvalidNumber(String),
    #[error("{}", t!("read-unterminated-enum"))]
    UnterminatedEnum,
    #[error("{}", t!("read-missing-end-section"))]
    MissingEndSection,
    #[error("{}", t!("read-missing-end"))]
    MissingEnd,
    #[error("{}", t!("read-unknown-section", name = .0))]
    UnknownSection(String),
    #[error("{}", t!("read-too-deep", n = .0))]
    TooDeep(usize),
    #[error("{}", t!("read-too-many-types"))]
    TooManyTypes,
    #[error("{}", t!("read-invalid-zip", why = .0))]
    InvalidZip(String),
}

/// Error that prevents reading the file as a whole.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{}", t!("read-at-line", line = .line, what = .kind))]
pub struct StepError {
    pub kind: ErrorKind,
    /// Byte position from the start of the file.
    pub offset: usize,
    /// Line (starting at 1).
    pub line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Warning,
    Error,
}

/// Non-fatal problem found during reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub kind: ErrorKind,
    pub offset: usize,
    pub line: usize,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&match self.severity {
            Severity::Warning => t!("read-warning-at", line = self.line, what = self.kind),
            Severity::Error => t!("read-error-at", line = self.line, what = self.kind),
        })
    }
}

/// Line (1-based) of a byte offset.
pub(crate) fn line_of(data: &[u8], offset: usize) -> usize {
    let end = offset.min(data.len());
    data[..end].iter().filter(|&&b| b == b'\n').count() + 1
}
