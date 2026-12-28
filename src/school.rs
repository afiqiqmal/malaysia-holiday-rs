//! School holidays (Kumpulan A and B) from publicholidays.com.my, falling back to calendarmalaysia.com.

use std::sync::LazyLock;

use jiff::{ZonedDateTime, civil::Date};
use regex::Regex;
use scraper::{ElementRef, Html, Selector};

use crate::text::{normalized_text, parse_day_month_year, php_trim, raw_text};
use crate::{ALIASES, Developer, Error, Fetch, HttpFetcher, REGIONS, canonical_region};

/// publicholidays.com.my only shows the current academic year.
const BASE_URL: &str = "https://publicholidays.com.my/school-holidays/";
/// calendarmalaysia.com has one page per year.
const FALLBACK_URL: &str = "https://calendarmalaysia.com/school-holidays-";

static DATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[0-9]{1,2} [A-Za-z]{3,9} [0-9]{4}").expect("valid regex"));
static EXCEPT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(?:except|kecuali)\b").expect("valid regex"));
static ONLY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(?:only|sahaja)\b").expect("valid regex"));
static FALLBACK_GROUP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Kumpulan [A-Z]\b").expect("valid regex"));
/// State names and aliases as whole words: (pattern, name).
static STATE_NAMES: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    REGIONS
        .iter()
        .copied()
        .chain(ALIASES.iter().map(|(alias, _)| *alias))
        .map(|name| {
            let pattern = format!(r"(?i)\b{}\b", regex::escape(name));
            (Regex::new(&pattern).expect("valid regex"), name)
        })
        .collect()
});

/// Builder for a Malaysian school holiday query. Call [`get`](Self::get) to run it.
#[derive(Debug, Clone)]
pub struct MalaysiaSchoolHoliday<F = HttpFetcher> {
    fetcher: F,
    regions: Option<Vec<String>>,
    year: Option<i32>,
}

impl MalaysiaSchoolHoliday<HttpFetcher> {
    pub fn new() -> Self {
        Self::with_fetcher(HttpFetcher::new())
    }
}

impl Default for MalaysiaSchoolHoliday<HttpFetcher> {
    fn default() -> Self {
        Self::new()
    }
}

impl<F: Fetch> MalaysiaSchoolHoliday<F> {
    /// Fetch pages with `fetcher`.
    pub fn with_fetcher(fetcher: F) -> Self {
        Self {
            fetcher,
            regions: None,
            year: None,
        }
    }

    /// Every group (the default).
    pub fn from_all_states(mut self) -> Self {
        self.regions = None;
        self
    }

    /// A single state, by name or alias.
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
    pub fn year(mut self, year: i32) -> Self {
        self.year = Some(year);
        self
    }

    /// Fetch and parse the school holidays.
    ///
    /// Returns [`Error::NotPublished`] when neither source lists the year, or the last request
    /// error when both sources fail. An unknown state is reported in [`SchoolResponse::error_messages`].
    pub async fn get(&self) -> Result<SchoolResponse, Error> {
        let year = self
            .year
            .unwrap_or_else(|| i32::from(ZonedDateTime::now().year()));
        let fallback_url = format!("{FALLBACK_URL}{year}/");
        let mut last_error = None;
        let mut failed = 0;
        let mut found = None;

        for (url, parser) in [
            (BASE_URL, parse_primary as fn(&str) -> Vec<Group>),
            (fallback_url.as_str(), parse_fallback),
        ] {
            match self.page(url).await {
                Ok(html) => {
                    let groups = parser(&html);
                    if published_year(&groups) == Some(year) {
                        found = Some((groups, url.to_string()));
                        break;
                    }
                }
                Err(error) => {
                    failed += 1;
                    last_error = Some(error);
                }
            }
        }

        let (groups, source) = match (found, last_error) {
            (Some(found), _) => found,
            (None, Some(error)) if failed == 2 => return Err(error),
            (None, _) => return Err(Error::NotPublished(year)),
        };

        let mut error_messages = Vec::new();
        let data = match &self.regions {
            None => SchoolData::Groups(groups),
            Some(regions) => SchoolData::States(
                regions
                    .iter()
                    .map(|region| match canonical_region(region) {
                        Ok(state) => {
                            let group = groups
                                .iter()
                                .find(|group| group.states.iter().any(|s| s == state));

                            StateSchoolHoliday {
                                regional: state.to_string(),
                                group: group.map(|group| group.group.clone()),
                                collection: group
                                    .map(|group| {
                                        group
                                            .collection
                                            .iter()
                                            .filter(|holiday| {
                                                holiday.states.iter().any(|s| s == state)
                                            })
                                            .cloned()
                                            .collect()
                                    })
                                    .unwrap_or_default(),
                            }
                        }
                        Err(error) => {
                            error_messages.push(error.to_string());

                            StateSchoolHoliday {
                                regional: region.clone(),
                                group: None,
                                collection: Vec::new(),
                            }
                        }
                    })
                    .collect(),
            ),
        };

        Ok(SchoolResponse {
            status: true,
            year,
            source,
            data,
            error_messages,
            developer: Developer::default(),
        })
    }

    /// Blocking version of [`get`](Self::get). Must not be called from inside an async runtime.
    #[cfg(feature = "blocking")]
    pub fn get_blocking(&self) -> Result<SchoolResponse, Error> {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(self.get())
    }

    async fn page(&self, url: &str) -> Result<String, Error> {
        let page = self.fetcher.fetch(url).await?;

        if page.status != 200 {
            return Err(Error::Status {
                url: url.to_string(),
                status: page.status,
            });
        }

        Ok(page.body)
    }
}

fn selector(css: &str) -> Selector {
    Selector::parse(css).expect("valid selector")
}

/// publicholidays.com.my: each group is `<h2 id="kumpulan-x">`, a `<p>(states)</p>` and a table.
/// Festive holidays are in a separate `table.tablepress` with a "States" column.
fn parse_primary(html: &str) -> Vec<Group> {
    let document = Html::parse_document(html);
    let rows = selector("tbody tr");
    let cells = selector("td");

    let mut groups: Vec<Group> = document
        .select(&selector(r#"h2[id^="kumpulan-"]"#))
        .map(|heading| {
            let mut states = Vec::new();
            let mut collection = Vec::new();

            for sibling in heading.next_siblings().filter_map(ElementRef::wrap) {
                match sibling.value().name() {
                    "h2" => break,
                    "p" if states.is_empty() => states = parse_states(&raw_text(sibling)),
                    "table" => {
                        collection = sibling
                            .select(&rows)
                            .filter_map(|row| parse_row(row, &states, "Term Holiday"))
                            .collect();
                        break;
                    }
                    _ => {}
                }
            }

            Group {
                group: normalized_text(heading),
                states,
                collection,
            }
        })
        .collect();

    for row in document.select(&selector("table.tablepress tbody tr")) {
        let Some(states_cell) = row.select(&cells).nth(3) else {
            continue;
        };
        let states = resolve_states(&normalized_text(states_cell), &groups, &[]);

        for group in &mut groups {
            let matched: Vec<String> = group
                .states
                .iter()
                .filter(|s| states.contains(s))
                .cloned()
                .collect();

            if let (false, Some(holiday)) = (
                matched.is_empty(),
                parse_row(row, &matched, "Festive Holiday"),
            ) {
                group.collection.push(holiday);
            }
        }
    }

    sort(&mut groups);
    groups
}

/// calendarmalaysia.com: each group is `<h3>Kumpulan X ...</h3>`, followed further down the page
/// by a (states) paragraph and a table.
fn parse_fallback(html: &str) -> Vec<Group> {
    let document = Html::parse_document(html);
    let rows = selector("tbody tr");

    let mut groups: Vec<Group> = document
        .select(&selector("h3"))
        .filter_map(|heading| {
            let name = FALLBACK_GROUP
                .find(&normalized_text(heading))?
                .as_str()
                .to_string();
            let states = following(&document, heading, "p")
                .map(|paragraph| parse_states(&raw_text(paragraph)))
                .unwrap_or_default();
            let collection = following(&document, heading, "table")
                .map(|table| {
                    table
                        .select(&rows)
                        .filter_map(|row| parse_fallback_row(row, &name, &states))
                        .collect()
                })
                .unwrap_or_default();

            Some(Group {
                group: name,
                states,
                collection,
            })
        })
        .collect();

    sort(&mut groups);
    groups
}

fn sort(groups: &mut [Group]) {
    for group in groups {
        group.collection.sort_by_key(|holiday| holiday.start_date);
    }
}

/// First `name` element after `element` in document order, outside it (XPath `following::name[1]`).
fn following<'a>(
    document: &'a Html,
    element: ElementRef<'a>,
    name: &str,
) -> Option<ElementRef<'a>> {
    let last = element.descendants().last()?.id();

    document
        .tree
        .root()
        .descendants()
        .skip_while(|node| node.id() != last)
        .skip(1)
        .filter_map(ElementRef::wrap)
        .find(|candidate| candidate.value().name() == name)
}

fn row_cells(row: ElementRef<'_>) -> Vec<ElementRef<'_>> {
    row.select(&selector("td")).collect()
}

/// A row of name, start date and end date. A row without an end date is a school session.
fn parse_row(row: ElementRef<'_>, states: &[String], kind: &str) -> Option<SchoolHoliday> {
    let cells = row_cells(row);
    if cells.len() < 3 {
        return None;
    }

    let start = parse_date(&normalized_text(cells[1]))?;
    let end = parse_date(&normalized_text(cells[2]));

    Some(SchoolHoliday {
        name: normalized_text(cells[0]),
        start_date: start,
        end_date: end,
        start_day: start.strftime("%A").to_string(),
        end_day: end.map(|end| end.strftime("%A").to_string()),
        total_days: end.map_or(0, |end| i64::from((end - start).get_days()) + 1),
        is_holiday: end.is_some(),
        kind: if end.is_some() {
            kind
        } else {
            "School Session"
        }
        .to_string(),
        states: states.to_vec(),
    })
}

/// The "Finishes" column holds an end date, nothing (single day) or a note such as "Kedah Only".
fn parse_fallback_row(
    row: ElementRef<'_>,
    group: &str,
    states: &[String],
) -> Option<SchoolHoliday> {
    let cells = row_cells(row);
    if cells.len() < 3 {
        return None;
    }

    let start = parse_date(&normalized_text(cells[1]))?;
    let finishes = normalized_text(cells[2]);
    let end = parse_date(&finishes).unwrap_or(start);
    let mut states = states.to_vec();

    if !finishes.is_empty() && end == start {
        let only = Group {
            group: group.to_string(),
            states: states.clone(),
            collection: Vec::new(),
        };
        let resolved = resolve_states(&finishes, std::slice::from_ref(&only), &states);
        states.retain(|state| resolved.contains(state));
    }

    let name = normalized_text(cells[0]);
    let kind = if name.to_lowercase().contains("perayaan") {
        "Festive Holiday"
    } else {
        "Term Holiday"
    };

    Some(SchoolHoliday {
        start_date: start,
        end_date: Some(end),
        start_day: start.strftime("%A").to_string(),
        end_day: Some(end.strftime("%A").to_string()),
        total_days: i64::from((end - start).get_days()) + 1,
        is_holiday: true,
        kind: kind.to_string(),
        states,
        name,
    })
}

fn parse_date(text: &str) -> Option<Date> {
    parse_day_month_year(DATE.find(text)?.as_str())
}

/// "(Johor, Kedah, Kelantan)" to canonical state names; unknown names are skipped.
fn parse_states(text: &str) -> Vec<String> {
    text.trim_matches([' ', '(', ')', '\n', '\r', '\t'])
        .split(',')
        .filter_map(|name| canonical_region(php_trim(name)).ok())
        .map(str::to_string)
        .collect()
}

/// Resolve "Kumpulan A", "Sarawak", "All States in Kumpulan B except Sarawak" or
/// "Kecuali Negeri Sarawak". `default` is used when nothing is named before "except".
fn resolve_states(text: &str, groups: &[Group], default: &[String]) -> Vec<String> {
    let mut parts = EXCEPT.splitn(text, 2);
    let included = states_in(parts.next().unwrap_or_default(), groups);
    let excluded = states_in(parts.next().unwrap_or_default(), groups);
    let included = if included.is_empty() {
        default.to_vec()
    } else {
        included
    };

    included
        .into_iter()
        .filter(|state| !excluded.contains(state))
        .collect()
}

/// "Kumpulan A" is every state in the group, "Kumpulan A (Kedah only)" is Kedah.
fn states_in(text: &str, groups: &[Group]) -> Vec<String> {
    let lowered = text.to_lowercase();
    let mut states: Vec<String> = STATE_NAMES
        .iter()
        .filter(|(pattern, _)| pattern.is_match(text))
        .filter_map(|(_, name)| canonical_region(name).ok())
        .map(str::to_string)
        .collect();

    if states.is_empty() || !ONLY.is_match(text) {
        states.extend(
            groups
                .iter()
                .filter(|group| lowered.contains(&group.group.to_lowercase()))
                .flat_map(|group| group.states.iter().cloned()),
        );
    }

    let mut unique = Vec::with_capacity(states.len());
    for state in states {
        if !unique.contains(&state) {
            unique.push(state);
        }
    }

    unique
}

fn published_year(groups: &[Group]) -> Option<i32> {
    groups
        .iter()
        .find_map(|group| group.collection.first())
        .map(|holiday| i32::from(holiday.start_date.year()))
}

/// Result of [`MalaysiaSchoolHoliday::get`]. Serializes to the same JSON as the PHP package.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct SchoolResponse {
    pub status: bool,
    pub year: i32,
    /// The page the holidays were read from.
    pub source: String,
    pub data: SchoolData,
    pub error_messages: Vec<String>,
    pub developer: Developer,
}

/// Every group, or one entry per requested state.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(untagged)]
pub enum SchoolData {
    Groups(Vec<Group>),
    States(Vec<StateSchoolHoliday>),
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Group {
    /// e.g. `"Kumpulan A"`.
    pub group: String,
    pub states: Vec<String>,
    /// Sorted by start date.
    pub collection: Vec<SchoolHoliday>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct StateSchoolHoliday {
    /// Canonical state name, or the input when unknown.
    pub regional: String,
    pub group: Option<String>,
    /// Only holidays that apply to this state.
    pub collection: Vec<SchoolHoliday>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct SchoolHoliday {
    pub name: String,
    /// Serialized as `YYYY-MM-DD`.
    pub start_date: Date,
    /// `None` for a school session row.
    pub end_date: Option<Date>,
    /// Weekday, e.g. `"Friday"`.
    pub start_day: String,
    pub end_day: Option<String>,
    /// Inclusive day count; 0 for a school session row.
    pub total_days: i64,
    pub is_holiday: bool,
    /// `"Term Holiday"`, `"Festive Holiday"` or `"School Session"`.
    #[serde(rename = "type")]
    pub kind: String,
    /// States the holiday applies to.
    pub states: Vec<String>,
}
