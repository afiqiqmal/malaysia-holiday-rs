mod support;

use jiff::civil::Date;
use malaysia_holiday::{
    Error, Fetch, MalaysiaHoliday, MalaysiaSchoolHoliday, Page, REGIONS, SchoolData,
    SchoolResponse, StateSchoolHoliday,
};
use support::Fixtures;

fn school(year: i32) -> MalaysiaSchoolHoliday<Fixtures> {
    MalaysiaSchoolHoliday::with_fetcher(Fixtures).year(year)
}

fn states(response: &SchoolResponse) -> &[StateSchoolHoliday] {
    match &response.data {
        SchoolData::States(states) => states,
        SchoolData::Groups(_) => panic!("expected per-state data"),
    }
}

fn date(text: &str) -> Date {
    text.parse().unwrap()
}

#[tokio::test]
async fn all_groups() {
    let response = school(2026).get().await.unwrap();
    let SchoolData::Groups(groups) = &response.data else {
        panic!("expected groups")
    };

    assert!(response.status);
    assert_eq!(
        groups
            .iter()
            .map(|group| group.group.as_str())
            .collect::<Vec<_>>(),
        ["Kumpulan A", "Kumpulan B"]
    );
    assert!(groups[0].states.iter().any(|state| state == "Kedah"));
    assert!(groups[1].states.iter().any(|state| state == "Selangor"));
    assert!(!groups[0].collection.is_empty());
}

#[tokio::test]
async fn by_state_with_alias_and_invalid_state() {
    let response = school(2026)
        .from_states(["Selangor", "KL", "Malaccaa"])
        .get()
        .await
        .unwrap();
    let data = states(&response);

    assert_eq!(data[0].regional, "Selangor");
    assert_eq!(data[0].group.as_deref(), Some("Kumpulan B"));
    assert_eq!(data[1].regional, "Kuala Lumpur");
    assert!(data[2].collection.is_empty());
    assert_eq!(
        response.error_messages,
        ["Malaccaa is not include in the regional state"]
    );
    assert!(
        data[0]
            .collection
            .iter()
            .all(|holiday| holiday.states.iter().any(|s| s == "Selangor"))
    );
}

#[tokio::test]
async fn each_state_has_school_holidays() {
    for year in [2025, 2026, 2027] {
        let response = school(year).from_states(REGIONS).get().await.unwrap();

        assert_eq!(response.year, year);
        assert!(response.error_messages.is_empty());

        for (data, state) in states(&response).iter().zip(REGIONS) {
            assert_eq!(data.regional, state);
            assert!(
                matches!(data.group.as_deref(), Some("Kumpulan A" | "Kumpulan B")),
                "{year} {state}"
            );
            assert!(!data.collection.is_empty(), "{year} {state}");

            for holiday in &data.collection {
                assert!(holiday.states.iter().any(|s| s == state));
                assert_eq!(
                    holiday.start_date.strftime("%Y").to_string(),
                    year.to_string()
                );
            }
        }
    }
}

#[tokio::test]
async fn fallback_excluded_state() {
    let response = school(2027)
        .from_states(["Sarawak", "Selangor"])
        .get()
        .await
        .unwrap();
    let starts = |index: usize| -> Vec<Date> {
        states(&response)[index]
            .collection
            .iter()
            .map(|holiday| holiday.start_date)
            .collect()
    };

    assert!(response.source.contains("calendarmalaysia.com"));
    assert!(starts(0).contains(&date("2027-10-28")));
    assert!(!starts(0).contains(&date("2027-10-29")));
    assert!(starts(1).contains(&date("2027-10-29")));
    assert!(!starts(1).contains(&date("2027-10-28")));
}

#[tokio::test]
async fn festive_holiday_excluded_state() {
    let response = school(2026).from_state("Sarawak").get().await.unwrap();

    assert!(
        states(&response)[0]
            .collection
            .iter()
            .all(|holiday| holiday.states.iter().any(|s| s == "Sarawak"))
    );
}

#[tokio::test]
async fn unpublished_year() {
    let error = school(2099).get().await.unwrap_err();

    assert!(matches!(error, Error::NotPublished(2099)), "{error}");
}

struct OnePage(u16, &'static str);

impl Fetch for OnePage {
    async fn fetch(&self, _url: &str) -> Result<Page, Error> {
        Ok(Page {
            status: self.0,
            body: self.1.to_string(),
        })
    }
}

#[tokio::test]
async fn festive_holiday_for_some_states_only() {
    let page = include_str!("fixtures/festive-holiday-for-some-states.html");
    let response = MalaysiaSchoolHoliday::with_fetcher(OnePage(200, page))
        .year(2027)
        .from_states(["Kedah", "Kelantan", "Terengganu", "Selangor"])
        .get()
        .await
        .unwrap();
    let starts: Vec<Vec<Date>> = states(&response)
        .iter()
        .map(|state| state.collection.iter().map(|h| h.start_date).collect())
        .collect();

    assert_eq!(
        starts,
        [
            [date("2027-02-09")],
            [date("2027-02-06")],
            [date("2027-02-06")],
            [date("2027-02-05")]
        ]
    );
}

#[tokio::test]
async fn missing_public_holiday_page_is_an_error() {
    let error = MalaysiaHoliday::with_fetcher(OnePage(404, ""))
        .year(2099)
        .get()
        .await
        .unwrap_err();

    assert!(
        matches!(error, Error::Status { status: 404, .. }),
        "{error}"
    );
}
