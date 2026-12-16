use thiserror::Error;

/// Errors raised when a value does not satisfy a domain invariant.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DomainError {
    #[error("invalid season `{0}`: use the starting year (e.g. 2024) or an NHL id (e.g. 20242025)")]
    InvalidSeason(String),
    #[error("unknown situation `{0}`: expected one of all, 5v5, 5v4, 4v5")]
    InvalidSituation(String),
    #[error("unknown position `{0}`: expected one of C, L, R, D")]
    InvalidPosition(String),
    #[error("unknown position filter `{0}`: expected one of all, F, D, C, L, R")]
    InvalidPositionFilter(String),
    #[error("invalid team code `{0}`: expected a three-letter NHL abbreviation such as TOR")]
    InvalidTeamCode(String),
    #[error("unknown game type `{0}`: expected regular or playoffs")]
    InvalidGameType(String),
    #[error("invalid date range: {0}")]
    InvalidDateRange(String),
    #[error("unknown metric `{0}`")]
    UnknownMetric(String),
}
