//! Typed values for binary `COPY`, so bulk loads avoid one allocation per value.

use std::error::Error;

use bytes::BytesMut;
use chrono::NaiveDate;
use tokio_postgres::types::{IsNull, ToSql, Type, to_sql_checked};

/// One value of a row being copied. Each variant encodes as exactly one Postgres type,
/// so a column declared with the wrong type is caught before anything is sent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Cell<'a> {
    SmallInt(Option<i16>),
    Int(Option<i32>),
    BigInt(i64),
    Real(Option<f32>),
    Double(Option<f64>),
    Text(&'a str),
    Date(NaiveDate),
}

impl Cell<'_> {
    /// The column type this value encodes as, for the `COPY` header.
    pub(crate) const fn ty(&self) -> Type {
        match self {
            Self::SmallInt(_) => Type::INT2,
            Self::Int(_) => Type::INT4,
            Self::BigInt(_) => Type::INT8,
            Self::Real(_) => Type::FLOAT4,
            Self::Double(_) => Type::FLOAT8,
            Self::Text(_) => Type::TEXT,
            Self::Date(_) => Type::DATE,
        }
    }
}

impl ToSql for Cell<'_> {
    fn to_sql(
        &self,
        ty: &Type,
        out: &mut BytesMut,
    ) -> Result<IsNull, Box<dyn Error + Sync + Send>> {
        match *self {
            Self::SmallInt(v) => v.to_sql(ty, out),
            Self::Int(v) => v.to_sql(ty, out),
            Self::BigInt(v) => v.to_sql(ty, out),
            Self::Real(v) => v.to_sql(ty, out),
            Self::Double(v) => v.to_sql(ty, out),
            Self::Text(v) => v.to_sql(ty, out),
            Self::Date(v) => v.to_sql(ty, out),
        }
    }

    fn accepts(ty: &Type) -> bool {
        [
            Type::INT2,
            Type::INT4,
            Type::INT8,
            Type::FLOAT4,
            Type::FLOAT8,
            Type::TEXT,
            Type::DATE,
        ]
        .contains(ty)
    }

    to_sql_checked!();
}
