//! Malaysian public holidays and school holidays.
//!
//! Rust port of the [`afiqiqmal/malaysiaholiday`](https://github.com/afiqiqmal/MalaysiaHoliday) PHP package.
//! The serialized responses match the PHP package's array output.
//!
//! ```no_run
//! use malaysia_holiday::{MalaysiaHoliday, MalaysiaSchoolHoliday, Month};
//!
//! # async fn run() -> Result<(), malaysia_holiday::Error> {
//! let public = MalaysiaHoliday::new()
//!     .from_states(["Selangor", "KL"])
//!     .years([2025, 2026])
//!     .filter_by_month(Month::August)
//!     .get()
//!     .await?;
//!
//! let school = MalaysiaSchoolHoliday::new().from_state("Kedah").year(2026).get().await?;
//! # Ok(())
//! # }
//! ```

mod error;
mod fetch;
mod month;
mod public;
mod school;
mod text;

pub use error::Error;
pub use fetch::{Fetch, HttpFetcher, Page};
pub use month::Month;
pub use public::{
    Data, Entries, Holiday, HolidayKind, MalaysiaHoliday, MonthGroup, Regional, Response,
    YearCollection,
};
pub use school::{
    Group, MalaysiaSchoolHoliday, SchoolData, SchoolHoliday, SchoolResponse, StateSchoolHoliday,
};

/// Malaysian states and federal territories.
pub const REGIONS: [&str; 16] = [
    "Johor",
    "Kedah",
    "Kelantan",
    "Kuala Lumpur",
    "Labuan",
    "Melaka",
    "Negeri Sembilan",
    "Pahang",
    "Penang",
    "Perak",
    "Perlis",
    "Putrajaya",
    "Sarawak",
    "Sabah",
    "Selangor",
    "Terengganu",
];

/// Accepted alternative names: (alias, state).
pub const ALIASES: [(&str, &str); 4] = [
    ("Johore", "Johor"),
    ("KL", "Kuala Lumpur"),
    ("Malacca", "Melaka"),
    ("Pulau Pinang", "Penang"),
];

/// Canonical state name for a state or alias, case-insensitive.
fn canonical_region(region: &str) -> Result<&'static str, Error> {
    let lookup = ALIASES
        .iter()
        .find(|(alias, _)| alias.eq_ignore_ascii_case(region))
        .map_or(region, |(_, state)| state);

    REGIONS
        .iter()
        .find(|state| state.eq_ignore_ascii_case(lookup))
        .copied()
        .ok_or_else(|| Error::InvalidRegion(region.to_string()))
}

/// Package author, included in every response like the PHP package.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Developer {
    pub name: &'static str,
    pub email: &'static str,
    pub github: &'static str,
}

impl Default for Developer {
    fn default() -> Self {
        Self {
            name: "Hafiq",
            email: "hafiqiqmal93@gmail.com",
            github: "https://github.com/afiqiqmal",
        }
    }
}
