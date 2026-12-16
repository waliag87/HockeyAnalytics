use thiserror::Error;

/// Everything that can go wrong talking to the database.
#[derive(Debug, Error)]
pub enum DbError {
    #[error("invalid database URL: {0}")]
    Config(String),
    #[error("cannot get a database connection: {0}")]
    Pool(#[from] deadpool_postgres::PoolError),
    #[error("database error: {0}")]
    Postgres(#[from] tokio_postgres::Error),
    #[error(
        "migration {version} ({name}) was edited after it was applied; add a new migration instead"
    )]
    MigrationChanged { version: i32, name: String },
    #[error("the database has migration {0}, which this build does not know; deploy a newer build")]
    UnknownMigration(i32),
    #[error("unknown source `{0}`")]
    UnknownSource(String),
    #[error("{column} must be a whole, non-negative count, but was {value}")]
    NotACount { column: &'static str, value: f64 },
    #[error("{column} must be a non-negative, finite amount, but was {value}")]
    NotAnAmount { column: &'static str, value: f64 },
    /// Input that breaks a rule of the data model, such as a game outside its batch.
    #[error("{0}")]
    Invalid(String),
    /// A date range was asked of data that only has season totals.
    #[error("{source_name} has only season totals for the {season}; date ranges need game logs")]
    NoGameLogs { source_name: String, season: String },
    /// Stored data that no longer satisfies the domain model.
    #[error("stored data is not valid: {0}")]
    Corrupt(String),
}

impl From<iceplot_core::DomainError> for DbError {
    fn from(error: iceplot_core::DomainError) -> Self {
        Self::Corrupt(error.to_string())
    }
}
