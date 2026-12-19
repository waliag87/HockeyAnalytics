//! A header-driven view over tabular data (CSV or HTML tables).
//!
//! Columns are located by header name, not position, so sources that add or reorder
//! columns keep working, and a renamed column fails loudly with its name in the error.

use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TableError {
    #[error("missing column `{0}`")]
    MissingColumn(String),
    #[error("row {row}: column `{column}` has value `{value}`, expected a number")]
    NotANumber {
        row: usize,
        column: String,
        value: String,
    },
    #[error("row {row}: {message}")]
    Invalid { row: usize, message: String },
    #[error("malformed CSV: {0}")]
    Csv(String),
}

/// A column located in a [`Table`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Col(usize);

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Table {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
    /// Data rows before this table's first, when it is one chunk of a larger file.
    offset: usize,
}

impl Table {
    pub fn new(headers: Vec<String>, rows: Vec<Vec<String>>) -> Self {
        Self {
            headers: headers.into_iter().map(|h| h.trim().to_owned()).collect(),
            rows,
            offset: 0,
        }
    }

    /// Reads a CSV as a run of tables of at most `chunk` rows each, handing each to
    /// `f` in turn, so a large file is never held in memory whole. Row numbers in
    /// errors count from the start of the file.
    pub fn for_each_chunk<E: From<TableError>>(
        text: &str,
        chunk: usize,
        mut f: impl FnMut(&Self) -> Result<(), E>,
    ) -> Result<(), E> {
        let mut reader = csv::ReaderBuilder::new()
            .flexible(false)
            .from_reader(text.as_bytes());
        let headers: Vec<String> = reader
            .headers()
            .map_err(|e| TableError::Csv(e.to_string()))?
            .iter()
            .map(|h| h.trim().to_owned())
            .collect();
        let chunk = chunk.max(1);
        let mut table = Self {
            headers,
            rows: Vec::with_capacity(chunk),
            offset: 0,
        };
        for record in reader.records() {
            let record = record.map_err(|e| TableError::Csv(e.to_string()))?;
            table.rows.push(record.iter().map(str::to_owned).collect());
            if table.rows.len() == chunk {
                f(&table)?;
                table.offset += chunk;
                table.rows.clear();
            }
        }
        if !table.rows.is_empty() || table.offset == 0 {
            f(&table)?;
        }
        Ok(())
    }

    pub fn from_csv(text: &str) -> Result<Self, TableError> {
        let mut reader = csv::ReaderBuilder::new()
            .flexible(false)
            .from_reader(text.as_bytes());
        let headers = reader
            .headers()
            .map_err(|e| TableError::Csv(e.to_string()))?
            .iter()
            .map(str::to_owned)
            .collect();
        let rows = reader
            .records()
            .map(|r| r.map(|rec| rec.iter().map(str::to_owned).collect()))
            .collect::<Result<_, _>>()
            .map_err(|e| TableError::Csv(e.to_string()))?;
        Ok(Self::new(headers, rows))
    }

    /// Like [`Table::from_csv`], keeping only rows whose `column` passes `keep`.
    /// Rows are filtered as they are read, so a large file never sits in memory whole.
    pub fn from_csv_where(
        text: &str,
        column: &str,
        keep: impl Fn(&str) -> bool,
    ) -> Result<Self, TableError> {
        let mut reader = csv::ReaderBuilder::new()
            .flexible(false)
            .from_reader(text.as_bytes());
        let headers: Vec<String> = reader
            .headers()
            .map_err(|e| TableError::Csv(e.to_string()))?
            .iter()
            .map(str::to_owned)
            .collect();
        let index = headers
            .iter()
            .position(|h| h.trim() == column)
            .ok_or_else(|| TableError::MissingColumn(column.to_owned()))?;
        let mut rows = Vec::new();
        for record in reader.records() {
            let record = record.map_err(|e| TableError::Csv(e.to_string()))?;
            if keep(record.get(index).unwrap_or_default().trim()) {
                rows.push(record.iter().map(str::to_owned).collect());
            }
        }
        Ok(Self::new(headers, rows))
    }

    pub fn headers(&self) -> &[String] {
        &self.headers
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Finds the first column with this header (exact match after trimming).
    pub fn col(&self, name: &str) -> Result<Col, TableError> {
        self.headers
            .iter()
            .position(|h| h == name)
            .map(Col)
            .ok_or_else(|| TableError::MissingColumn(name.to_owned()))
    }

    pub fn rows(&self) -> impl Iterator<Item = RowRef<'_>> {
        self.rows.iter().enumerate().map(|(i, cells)| RowRef {
            table: self,
            number: self.offset + i + 1,
            cells,
        })
    }
}

/// One row of a [`Table`], with typed accessors that produce contextual errors.
#[derive(Debug, Clone, Copy)]
pub struct RowRef<'t> {
    table: &'t Table,
    /// 1-based data row number, for error messages.
    pub number: usize,
    cells: &'t [String],
}

impl<'t> RowRef<'t> {
    pub fn text(&self, col: Col) -> &'t str {
        self.cells.get(col.0).map_or("", |c| c.trim())
    }

    /// Parses a number, treating thousands separators as noise.
    pub fn f64(&self, col: Col) -> Result<f64, TableError> {
        self.opt_f64(col)?.ok_or_else(|| self.not_a_number(col))
    }

    /// Like [`Self::f64`], but blank cells and dashes (how sites print "undefined") are `None`.
    pub fn opt_f64(&self, col: Col) -> Result<Option<f64>, TableError> {
        let raw = self.text(col);
        if raw.is_empty() || raw == "-" || raw == "--" {
            return Ok(None);
        }
        let cleaned: String = raw.chars().filter(|c| *c != ',').collect();
        cleaned
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .map(Some)
            .ok_or_else(|| self.not_a_number(col))
    }

    /// Blank or dash means zero. Use only for counts where the source omits zeros.
    pub fn count(&self, col: Col) -> Result<f64, TableError> {
        Ok(self.opt_f64(col)?.unwrap_or(0.0))
    }

    pub fn u32(&self, col: Col) -> Result<u32, TableError> {
        let value = self.f64(col)?;
        if value >= 0.0 && value.fract() == 0.0 && value <= f64::from(u32::MAX) {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            Ok(value as u32)
        } else {
            Err(self.not_a_number(col))
        }
    }

    pub fn invalid(&self, message: impl Into<String>) -> TableError {
        TableError::Invalid {
            row: self.number,
            message: message.into(),
        }
    }

    fn not_a_number(&self, col: Col) -> TableError {
        TableError::NotANumber {
            row: self.number,
            column: self.table.headers.get(col.0).cloned().unwrap_or_default(),
            value: self.text(col).to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        Table::from_csv("name,goals,pct,team,team\nA,\"1,204\",-,TOR,X\nB,x,12.5,MTL,Y\n").unwrap()
    }

    #[test]
    fn locates_columns_by_name_and_prefers_the_first_duplicate() {
        let t = table();
        let team = t.col("team").unwrap();
        assert_eq!(t.rows().next().unwrap().text(team), "TOR");
        assert_eq!(
            t.col("missing").unwrap_err(),
            TableError::MissingColumn("missing".into())
        );
    }

    #[test]
    fn parses_numbers_with_contextual_errors() {
        let t = table();
        let goals = t.col("goals").unwrap();
        let pct = t.col("pct").unwrap();
        let rows: Vec<_> = t.rows().collect();
        assert_eq!(rows[0].f64(goals).unwrap(), 1204.0);
        assert_eq!(rows[0].opt_f64(pct).unwrap(), None);
        assert_eq!(rows[0].count(pct).unwrap(), 0.0);
        assert_eq!(rows[1].opt_f64(pct).unwrap(), Some(12.5));
        assert_eq!(
            rows[1].f64(goals).unwrap_err(),
            TableError::NotANumber {
                row: 2,
                column: "goals".into(),
                value: "x".into()
            }
        );
        assert!(rows[0].f64(pct).is_err());
    }

    #[test]
    fn u32_rejects_fractions_and_negatives() {
        let t = Table::from_csv("v\n3\n3.5\n-1\n").unwrap();
        let v = t.col("v").unwrap();
        let results: Vec<_> = t.rows().map(|r| r.u32(v).ok()).collect();
        assert_eq!(results, vec![Some(3), None, None]);
    }

    #[test]
    fn reports_ragged_csv() {
        assert!(matches!(
            Table::from_csv("a,b\n1\n"),
            Err(TableError::Csv(_))
        ));
    }

    #[test]
    fn reads_a_csv_in_chunks_numbering_rows_from_the_start() {
        let csv = "a,b\n1,x\n2,y\n3,z\n";
        let mut seen = Vec::new();
        Table::for_each_chunk::<TableError>(csv, 2, |table| {
            let a = table.col("a")?;
            for row in table.rows() {
                seen.push((row.number, row.u32(a)?));
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(seen, [(1, 1), (2, 2), (3, 3)]);

        // An error in a later chunk names its row in the whole file.
        let err = Table::for_each_chunk::<TableError>("a\n1\n2\nthree\n", 2, |table| {
            let a = table.col("a")?;
            table.rows().try_for_each(|row| row.u32(a).map(drop))
        })
        .unwrap_err();
        assert!(err.to_string().starts_with("row 3:"), "{err}");

        // A file with no rows still shows its headers once.
        let mut calls = 0;
        Table::for_each_chunk::<TableError>("a,b\n", 10, |table| {
            calls += 1;
            assert_eq!(table.headers(), ["a", "b"]);
            Ok(())
        })
        .unwrap();
        assert_eq!(calls, 1);
    }
}
