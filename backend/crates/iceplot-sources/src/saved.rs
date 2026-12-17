//! Reads Natural Stat Trick pages that a person saved from their own browser.
//!
//! NST refuses most automated clients, and its robots.txt shuts out several crawlers
//! entirely, so the respectful way to use its tables is for a person to open them and
//! save them. [`SavedPages`] stands in front of another [`Fetch`]: requests for NST
//! pages are answered from a folder of saved files and never reach NST, while every
//! other request (the NHL API's standings and names) goes to the wrapped client.

use std::path::{Path, PathBuf};

use url::Url;

use crate::nst::saved_file_name;
use crate::{Fetch, FetchError};

#[derive(Debug)]
pub struct SavedPages<F> {
    dir: PathBuf,
    inner: F,
}

impl<F> SavedPages<F> {
    pub fn new(dir: impl Into<PathBuf>, inner: F) -> Self {
        Self {
            dir: dir.into(),
            inner,
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

fn is_nst(url: &Url) -> bool {
    url.host_str() == Some("www.naturalstattrick.com")
}

impl<F: Fetch> Fetch for SavedPages<F> {
    async fn fetch_text(&self, url: &Url) -> Result<String, FetchError> {
        if !is_nst(url) {
            return self.inner.fetch_text(url).await;
        }
        let missing = |message: String| FetchError::Cache {
            url: url.clone(),
            message,
        };
        // Only pages with a known name are read, so a URL can never steer the
        // lookup outside the folder.
        let name = saved_file_name(url).ok_or_else(|| {
            missing("this Natural Stat Trick page is not one the import reads".into())
        })?;
        let path = self.dir.join(&name);
        tokio::fs::read_to_string(&path).await.map_err(|error| {
            missing(format!(
                "could not read the saved page `{}` ({error}). Open {url} in a browser, \
                 save it as `{name}` in {}, and run the import again",
                path.display(),
                self.dir.display(),
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::nst::{PlayerTable, players_url, season_pages};
    use iceplot_core::{Season, Situation};

    #[derive(Default)]
    struct Recorder(Mutex<Vec<String>>);

    impl Fetch for Recorder {
        fn fetch_text(&self, url: &Url) -> impl Future<Output = Result<String, FetchError>> + Send {
            self.0.lock().unwrap().push(url.to_string());
            std::future::ready(Ok("from the network".into()))
        }
    }

    fn season() -> Season {
        Season::new(2024).unwrap()
    }

    #[tokio::test]
    async fn answers_nst_requests_from_saved_files_without_the_network() {
        let dir = tempfile::tempdir().unwrap();
        let url = players_url(season(), Situation::FiveOnFive, PlayerTable::OnIce);
        std::fs::write(
            dir.path().join("20242025-5v5-skaters-on-ice.html"),
            "<table id=players></table>",
        )
        .unwrap();
        let pages = SavedPages::new(dir.path(), Recorder::default());
        assert_eq!(
            pages.fetch_text(&url).await.unwrap(),
            "<table id=players></table>"
        );
        assert!(pages.inner.0.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn passes_other_hosts_to_the_wrapped_client() {
        let dir = tempfile::tempdir().unwrap();
        let pages = SavedPages::new(dir.path(), Recorder::default());
        let url = Url::parse("https://api-web.nhle.com/v1/standings/2025-04-17").unwrap();
        assert_eq!(pages.fetch_text(&url).await.unwrap(), "from the network");
        assert_eq!(*pages.inner.0.lock().unwrap(), vec![url.to_string()]);
    }

    #[tokio::test]
    async fn names_the_missing_file_and_where_to_get_it() {
        let dir = tempfile::tempdir().unwrap();
        let pages = SavedPages::new(dir.path(), Recorder::default());
        let page = &season_pages(season())[0];
        let message = pages.fetch_text(&page.url).await.unwrap_err().to_string();
        assert!(message.contains(&page.file_name), "{message}");
        assert!(message.contains(page.url.as_str()), "{message}");
        assert!(pages.inner.0.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn refuses_nst_pages_the_import_does_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let pages = SavedPages::new(dir.path(), Recorder::default());
        let url = Url::parse("https://www.naturalstattrick.com/game.php?game=1").unwrap();
        assert!(pages.fetch_text(&url).await.is_err());
        assert!(pages.inner.0.lock().unwrap().is_empty());
    }
}
