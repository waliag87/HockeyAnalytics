use thiserror::Error;

use crate::fetch::FetchError;
use crate::table::TableError;

/// Anything that can go wrong while turning a public web page into domain records.
#[derive(Debug, Error)]
pub enum SourceError {
    #[error(transparent)]
    Fetch(#[from] FetchError),
    #[error("{source_name}: {error}")]
    Table {
        source_name: &'static str,
        #[source]
        error: TableError,
    },
    #[error("{source_name}: {message}")]
    Format {
        source_name: &'static str,
        message: String,
    },
    #[error("{source_name} returned no usable rows for {what}")]
    Empty {
        source_name: &'static str,
        what: String,
    },
}

impl SourceError {
    pub(crate) fn format(source_name: &'static str, message: impl Into<String>) -> Self {
        Self::Format {
            source_name,
            message: message.into(),
        }
    }

    pub(crate) fn table(source_name: &'static str) -> impl Fn(TableError) -> Self {
        move |error| Self::Table { source_name, error }
    }
}
