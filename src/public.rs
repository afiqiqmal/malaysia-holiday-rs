//! Public holidays from officeholidays.com.

use jiff::{ZonedDateTime, civil::Date};
use scraper::{ElementRef, Html, Selector};
use serde::ser::{Serialize, SerializeStruct, Serializer};

use crate::text::{child_elements, normalized_text, parse_month_day_year, php_trim, raw_text};
use crate::{Developer, Error, Fetch, HttpFetcher, Month, canonical_region};

const BASE_URL: &str = "https://www.officeholidays.com/countries/malaysia";

/// Builder for a Malaysian public holiday query. Call [`get`](Self::get) to run it.
#[derive(Debug, Clone)]
pub struct MalaysiaHoliday<F = HttpFetcher> {
    fetcher: F,
    regions: Option<Vec<String>>,
    years: Vec<i32>,
    month: Option<Month>,
    group_by_month: bool,
}

impl MalaysiaHoliday<HttpFetcher> {
    pub fn new() -> Self {
        Self::with_fetcher(HttpFetcher::new())
    }
}

impl Default for MalaysiaHoliday<HttpFetcher> {
    fn default() -> Self {
        Self::new()
    }
}

impl<F: Fetch> MalaysiaHoliday<F> {
    /// Fetch pages with `fetcher`.
    pub fn with_fetcher(fetcher: F) -> Self {
        Self {
            fetcher,
            regions: None,
            years: Vec::new(),
            month: None,
            group_by_month: false,
        }
    }

    /// The nationwide list, returned as a single `"Malaysia"` region (the default).
    pub fn from_all_states(mut self) -> Self {
        self.regions = None;
        self
    }

    /// A single state, by name or alias (e.g. `"Malacca"` or `"KL"`).
    pub fn from_state(self, region: impl Into<String>) -> Self {
        self.from_states([region])
    }

    /// Several states, returned in the order given.
    pub fn from_states<I, S>(mut self, regions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.regions = Some(regions.into_iter().map(Into::into).collect());
        self
    }

    /// Year to query. Defaults to the current year.
    pub fn year(self, year: i32) -> Self {
        self.years([year])
    }

    /// Several years, each returned as its own collection.
    pub fn years(mut self, years: impl IntoIterator<Item = i32>) -> Self {
        self.years = years.into_iter().collect();
        self
    }

    /// Group each year's holidays by month. Ignored when [`filter_by_month`](Self::filter_by_month) is set.
    pub fn group_by_month(mut self) -> Self {
        self.group_by_month = true;
        self
    }

    /// Keep only holidays in `month`.
    pub fn filter_by_month(mut self, month: Month) -> Self {
        self.month = Some(month);
        self
    }

    /// Fetch and parse the holidays.
    ///
    /// An unknown state is reported in [`Response::error_messages`] with an empty collection.
    /// A failed request returns an error.
    pub async fn get(&self) -> Result<Response, Error> {
        let years = if self.years.is_empty() {
            vec![i32::from(ZonedDateTime::now().year())]
        } else {
            self.years.clone()
        };
        let mut error_messages = Vec::new();

        let mut data = match &self.regions {
            None => Data::All(Regional {
                regional: "Malaysia".to_string(),
                collection: self.collection(BASE_URL, &years).await?,
            }),
            Some(regions) => {
                let mut result = Vec::with_capacity(regions.len());

                for region in regions {
                    let collection = match canonical_region(region) {
                        Ok(state) => {
                            let url = format!("{BASE_URL}/{}", state.replace(' ', "-"));
                            self.collection(&url, &years).await?
                        }
                        Err(error) => {
                            error_messages.push(error.to_string());
                            Vec::new()
                        }
                    };

                    result.push(Regional {
                        regional: region.clone(),
                        collection,
                    });
                }

                Data::States(result)
            }
        };

        let regions = match &mut data {
            Data::All(region) => std::slice::from_mut(region),
            Data::States(regions) => regions.as_mut_slice(),
        };

        for collection in regions.iter_mut().flat_map(|region| &mut region.collection) {
            self.shape(&mut collection.data);
        }

        Ok(Response {
            status: true,
            data,
            error_messages,
            developer: Developer::default(),
        })
    }

    /// Blocking version of [`get`](Self::get). Must not be called from inside an async runtime.
    #[cfg(feature = "blocking")]
    pub fn get_blocking(&self) -> Result<Response, Error> {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(self.get())
    }

    async fn collection(&self, base: &str, years: &[i32]) -> Result<Vec<YearCollection>, Error> {
        let mut collection = Vec::with_capacity(years.len());

        for &year in years {
            let url = format!("{base}/{year}");
            let page = self.fetcher.fetch(&url).await?;

            if page.status != 200 {
                return Err(Error::Status {
                    url,
                    status: page.status,
                });
            }

            collection.push(YearCollection {
                year,
                data: Entries::Holidays(parse(&page.body, year)),
            });
        }

        Ok(collection)
    }

    fn shape(&self, entries: &mut Entries) {
        let Entries::Holidays(holidays) = entries else {
            return;
        };

        if let Some(month) = self.month {
            holidays.retain(|holiday| holiday.date.month() == month.number() as i8);
        } else if self.group_by_month {
            let mut groups: Vec<MonthGroup> = Vec::new();

            for holiday in std::mem::take(holidays) {
                match groups.iter_mut().find(|group| group.month == holiday.month) {
                    Some(group) => group.data.push(holiday),
                    None => groups.push(MonthGroup {
                        month: holiday.month.clone(),
                        data: vec![holiday],
                    }),
                }
            }

            *entries = Entries::ByMonth(groups);
        }
    }
}

/// Holidays listed in the `.country-table` of an officeholidays.com page.
fn parse(html: &str, year: i32) -> Vec<Holiday> {
    let document = Html::parse_document(html);
    let rows = Selector::parse(".country-table tr").expect("valid selector");

    document
        .select(&rows)
        .filter_map(|row| holiday(row, year))
        .collect()
}

fn holiday(row: ElementRef<'_>, year: i32) -> Option<Holiday> {
    let cells = child_elements(row);

    if cells.first()?.value().name() != "td" || cells.len() < 4 {
        return None;
    }

    // The date cell reads e.g. "Jan 01"; its <time> child holds "2026-01-01" as a fallback.
    let raw = raw_text(cells[1]);
    let first_line = php_trim(&raw).split('\n').next().unwrap_or_default();
    let date = parse_month_day_year(&format!("{first_line} {year}")).or_else(|| {
        let child = child_elements(cells[1]).into_iter().next()?;
        Date::strptime("%Y-%m-%d", normalized_text(child)).ok()
    })?;

    let class = row.value().attr("class").map(php_trim).unwrap_or_default();

    Some(Holiday {
        day: normalized_text(cells[0]),
        date,
        date_formatted: date.strftime("%d %B %Y").to_string(),
        month: date.strftime("%B").to_string(),
        name: normalized_text(cells[2]),
        description: normalized_text(cells[3]),
        kind: HolidayKind::from_class(class),
    })
}

/// Result of [`MalaysiaHoliday::get`]. Serializes to the same JSON as the PHP package.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Response {
    pub status: bool,
    pub data: Data,
    pub error_messages: Vec<String>,
    pub developer: Developer,
}

/// The nationwide list as one region, or one entry per requested state.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(untagged)]
pub enum Data {
    All(Regional),
    States(Vec<Regional>),
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Regional {
    /// `"Malaysia"`, or the state as requested.
    pub regional: String,
    /// One entry per year. Empty when the state is unknown.
    pub collection: Vec<YearCollection>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct YearCollection {
    pub year: i32,
    pub data: Entries,
}

/// A flat list of holidays, or the same list grouped by month.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(untagged)]
pub enum Entries {
    Holidays(Vec<Holiday>),
    ByMonth(Vec<MonthGroup>),
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct MonthGroup {
    /// Full month name, e.g. `"January"`.
    pub month: String,
    pub data: Vec<Holiday>,
}

/// One public holiday.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Holiday {
    /// Weekday as listed, e.g. `"Thursday"`.
    pub day: String,
    /// Serialized as `YYYY-MM-DD`.
    pub date: Date,
    /// e.g. `"01 January 2026"`.
    pub date_formatted: String,
    /// e.g. `"January"`.
    pub month: String,
    pub name: String,
    pub description: String,
    /// Serialized as `is_holiday`, `type` and `type_id`.
    #[serde(flatten)]
    pub kind: HolidayKind,
}

/// Holiday classification from the row's CSS class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HolidayKind {
    Government,
    NotPublic,
    National,
    Regional,
    Unknown,
}

impl HolidayKind {
    fn from_class(class: &str) -> Self {
        match class {
            "govt_holiday" | "govt-past" | "govt" => Self::Government,
            "nap-past" | "nap" => Self::NotPublic,
            "country-past" | "country" => Self::National,
            "region-past" | "region" => Self::Regional,
            _ => Self::Unknown,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Government => "Government/Public Sector Holiday",
            Self::NotPublic => "Not a Public Holiday",
            Self::National => "National Holiday",
            Self::Regional => "Regional Holiday",
            Self::Unknown => "Unknown",
        }
    }

    pub fn id(self) -> u8 {
        match self {
            Self::Government => 1,
            Self::NotPublic => 2,
            Self::National => 3,
            Self::Regional => 4,
            Self::Unknown => 5,
        }
    }

    /// `false` only for [`HolidayKind::NotPublic`].
    pub fn is_holiday(self) -> bool {
        self != Self::NotPublic
    }
}

impl Serialize for HolidayKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("HolidayKind", 3)?;
        state.serialize_field("is_holiday", &self.is_holiday())?;
        state.serialize_field("type", self.label())?;
        state.serialize_field("type_id", &self.id())?;
        state.end()
    }
}
