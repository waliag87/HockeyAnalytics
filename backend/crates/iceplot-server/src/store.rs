//! Snapshot persistence and the live, atomically swappable dataset.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use arc_swap::ArcSwap;
use iceplot_core::snapshot::SNAPSHOT_FORMAT;
use iceplot_core::{Dataset, SeasonSnapshot};
use sha2::{Digest, Sha256};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("cannot read data directory {path}: {source}")]
    ReadDir {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("cannot read snapshot {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("snapshot {path} is not valid: {source}")]
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error(
        "snapshot {path} uses format {found}; this build reads format {expected}. Re-run `iceplot ingest`"
    )]
    Format {
        path: PathBuf,
        found: u32,
        expected: u32,
    },
    #[error("cannot write snapshot {path}: {source}")]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
}

/// File name for a season's snapshot, e.g. `2024.json`.
pub fn snapshot_path(dir: &Path, snapshot: &SeasonSnapshot) -> PathBuf {
    dir.join(format!("{}.json", snapshot.season.start_year()))
}

/// Loads every `*.json` snapshot in `dir`. A missing directory is an empty dataset.
pub fn load_dir(dir: &Path) -> Result<Dataset, StoreError> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Dataset::default()),
        Err(source) => {
            return Err(StoreError::ReadDir {
                path: dir.to_owned(),
                source,
            });
        }
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    let mut snapshots = Vec::with_capacity(paths.len());
    for path in paths {
        let text = std::fs::read_to_string(&path).map_err(|source| StoreError::Read {
            path: path.clone(),
            source,
        })?;
        let snapshot: SeasonSnapshot =
            serde_json::from_str(&text).map_err(|source| StoreError::Parse {
                path: path.clone(),
                source,
            })?;
        if snapshot.format != SNAPSHOT_FORMAT {
            return Err(StoreError::Format {
                path,
                found: snapshot.format,
                expected: SNAPSHOT_FORMAT,
            });
        }
        snapshots.push(snapshot);
    }
    Ok(Dataset::new(snapshots))
}

/// Writes a snapshot atomically (temporary file, then rename).
pub fn write_snapshot(dir: &Path, snapshot: &SeasonSnapshot) -> Result<PathBuf, StoreError> {
    let path = snapshot_path(dir, snapshot);
    let err = |source| StoreError::Write {
        path: path.clone(),
        source,
    };
    std::fs::create_dir_all(dir).map_err(err)?;
    let json = serde_json::to_vec(snapshot).map_err(|e| err(std::io::Error::other(e)))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(err)?;
    std::fs::rename(&tmp, &path).map_err(err)?;
    Ok(path)
}

/// A dataset together with the entity tag that identifies its contents.
#[derive(Debug)]
pub struct Loaded {
    pub dataset: Dataset,
    /// Strong `ETag` value (quoted) that changes whenever any season changes.
    pub etag: String,
}

impl Loaded {
    pub fn new(dataset: Dataset) -> Self {
        let mut hasher = Sha256::new();
        for season in dataset.seasons() {
            hasher.update(season.season.start_year().to_le_bytes());
            hasher.update(season.generated_at.timestamp_micros().to_le_bytes());
        }
        hasher.update(env!("CARGO_PKG_VERSION").as_bytes());
        let digest = hasher.finalize();
        let etag = digest
            .iter()
            .take(8)
            .fold(String::from("\""), |mut tag, byte| {
                // Writing to a String cannot fail.
                let _ = write!(tag, "{byte:02x}");
                tag
            })
            + "\"";
        Self { dataset, etag }
    }
}

/// The live dataset. Readers never block; writers swap in a whole new version.
#[derive(Debug, Clone)]
pub struct Store {
    inner: Arc<ArcSwap<Loaded>>,
}

impl Store {
    pub fn new(dataset: Dataset) -> Self {
        Self {
            inner: Arc::new(ArcSwap::from_pointee(Loaded::new(dataset))),
        }
    }

    pub fn current(&self) -> Arc<Loaded> {
        self.inner.load_full()
    }

    /// Adds or replaces one season.
    pub fn upsert(&self, snapshot: &SeasonSnapshot) {
        self.inner.rcu(|loaded| {
            let mut dataset = loaded.dataset.clone();
            dataset.upsert(snapshot.clone());
            Loaded::new(dataset)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::DateTime;
    use iceplot_core::Season;

    fn snapshot(year: u16, ts: i64) -> SeasonSnapshot {
        SeasonSnapshot {
            format: SNAPSHOT_FORMAT,
            season: Season::new(year).unwrap(),
            generated_at: DateTime::from_timestamp(ts, 0).unwrap(),
            sources: vec![],
            teams: vec![],
            skaters: vec![],
            team_stats: vec![],
        }
    }

    #[test]
    fn writes_and_loads_snapshots() {
        let dir = tempfile::tempdir().unwrap();
        write_snapshot(dir.path(), &snapshot(2023, 1)).unwrap();
        let path = write_snapshot(dir.path(), &snapshot(2024, 2)).unwrap();
        assert!(path.ends_with("2024.json"));
        std::fs::write(dir.path().join("notes.txt"), "ignored").unwrap();
        let dataset = load_dir(dir.path()).unwrap();
        assert_eq!(dataset.seasons().count(), 2);
        assert_eq!(dataset.latest().unwrap().season.start_year(), 2024);
    }

    #[test]
    fn missing_directory_is_empty_and_bad_files_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load_dir(&dir.path().join("nope")).unwrap().is_empty());
        std::fs::write(dir.path().join("2024.json"), "{").unwrap();
        assert!(matches!(
            load_dir(dir.path()),
            Err(StoreError::Parse { .. })
        ));
        let mut old = snapshot(2024, 1);
        old.format = 0;
        std::fs::write(
            dir.path().join("2024.json"),
            serde_json::to_string(&old).unwrap(),
        )
        .unwrap();
        assert!(matches!(
            load_dir(dir.path()),
            Err(StoreError::Format { found: 0, .. })
        ));
    }

    #[test]
    fn etag_changes_when_data_changes() {
        let store = Store::new(Dataset::new([snapshot(2024, 1)]));
        let before = store.current().etag.clone();
        assert!(before.starts_with('"') && before.ends_with('"'));
        store.upsert(&snapshot(2024, 2));
        let after = store.current();
        assert_ne!(after.etag, before);
        assert_eq!(after.dataset.seasons().count(), 1);
        store.upsert(&snapshot(2025, 3));
        assert_eq!(store.current().dataset.seasons().count(), 2);
    }
}
