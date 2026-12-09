mod support;

use chrono::NaiveDate;
use malaysia_holiday::{
    Error, MalaysiaSchoolHoliday, REGIONS, SchoolData, SchoolResponse, StateSchoolHoliday,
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

fn date(text: &str) -> NaiveDate {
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
                    holiday.start_date.format("%Y").to_string(),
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
    let starts = |index: usize| -> Vec<NaiveDate> {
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
