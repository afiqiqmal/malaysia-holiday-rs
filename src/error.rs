/// Errors returned by this crate.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The state is not a Malaysian state or federal territory.
    #[error("{0} is not include in the regional state")]
    InvalidRegion(String),

    /// The page was fetched but did not return HTTP 200.
    #[error("Unable to fetch {url} (HTTP {status})")]
    Status { url: String, status: u16 },

    /// Neither source has published school holidays for the year.
    #[error("School holidays for {0} are not available")]
    NotPublished(i32),

    /// The HTTP request failed.
    #[error(transparent)]
    Http(#[from] reqwest::Error),

    /// A custom [`Fetch`](crate::Fetch) implementation failed.
    #[error(transparent)]
    Fetch(Box<dyn std::error::Error + Send + Sync>),

    /// The runtime for the `get_blocking` methods could not start.
    #[cfg(feature = "blocking")]
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
