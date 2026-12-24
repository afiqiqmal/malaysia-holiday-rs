mod support;

use malaysia_holiday::{
    Data, Entries, Holiday, HolidayKind, MalaysiaHoliday, Month, REGIONS, Regional,
};
use support::Fixtures;

fn holiday() -> MalaysiaHoliday<Fixtures> {
    MalaysiaHoliday::with_fetcher(Fixtures).year(2026)
}

fn states(data: &Data) -> &[Regional] {
    match data {
        Data::States(regions) => regions,
        Data::All(_) => panic!("expected per-state data"),
    }
}

fn holidays(entries: &Entries) -> &[Holiday] {
    match entries {
        Entries::Holidays(holidays) => holidays,
        Entries::ByMonth(_) => panic!("expected a flat holiday list"),
    }
}

#[tokio::test]
async fn all_region_holiday() {
    let response = holiday().from_all_states().get().await.unwrap();
    let Data::All(region) = &response.data else {
        panic!("expected nationwide data")
    };

    assert!(response.status);
    assert_eq!(region.regional, "Malaysia");
}

#[tokio::test]
async fn specific_region() {
    let response = holiday().from_state("Selangor").get().await.unwrap();

    assert!(response.status);
    assert_eq!(states(&response.data)[0].regional, "Selangor");
}

#[tokio::test]
async fn multiple_regions_keep_requested_names() {
    let response = holiday()
        .from_states(["Selangor", "Malacca"])
        .get()
        .await
        .unwrap();

    assert_eq!(states(&response.data)[0].regional, "Selangor");
    assert_eq!(states(&response.data)[1].regional, "Malacca");
}

#[tokio::test]
async fn every_region() {
    let response = holiday().from_states(REGIONS).get().await.unwrap();

    for (region, expected) in states(&response.data).iter().zip(REGIONS) {
        assert_eq!(region.regional, expected);
        assert!(
            !holidays(&region.collection[0].data).is_empty(),
            "{expected}"
        );
    }
}

#[tokio::test]
async fn unknown_region_is_reported() {
    let response = holiday()
        .from_states(["Selangor", "Malaccaa"])
        .get()
        .await
        .unwrap();

    assert!(response.status);
    assert_eq!(states(&response.data)[1].regional, "Malaccaa");
    assert!(states(&response.data)[1].collection.is_empty());
    assert_eq!(
        response.error_messages,
        ["Malaccaa is not include in the regional state"]
    );
}

#[tokio::test]
async fn filter_by_month() {
    let response = holiday()
        .from_state("Selangor")
        .filter_by_month(Month::August)
        .get()
        .await
        .unwrap();
    let august = holidays(&states(&response.data)[0].collection[0].data);

    assert!(!august.is_empty());
    assert!(august.iter().all(|holiday| holiday.month == "August"));
}

#[tokio::test]
async fn all_state_group_by_month() {
    let response = holiday()
        .from_all_states()
        .group_by_month()
        .get()
        .await
        .unwrap();
    let Data::All(region) = &response.data else {
        panic!("expected nationwide data")
    };
    let Entries::ByMonth(groups) = &region.collection[0].data else {
        panic!("expected groups")
    };

    assert_eq!(region.regional, "Malaysia");
    assert_eq!(groups[0].month, "January");
    assert_eq!(groups[0].data[0].month, "January");
}

#[tokio::test]
async fn crawled_data_is_valid() {
    let response = holiday()
        .from_states(["Selangor", "Melaka"])
        .get()
        .await
        .unwrap();

    for region in states(&response.data) {
        let holidays = holidays(&region.collection[0].data);
        assert!(holidays.len() > 15, "{}", region.regional);

        for holiday in holidays {
            assert!(!holiday.name.is_empty());
            assert_eq!(holiday.date.strftime("%Y").to_string(), "2026");
            assert_eq!(holiday.date.strftime("%A").to_string(), holiday.day);
            assert_ne!(holiday.kind, HolidayKind::Unknown, "{}", holiday.name);
        }

        let name_on = |date: &str| {
            holidays
                .iter()
                .find(|holiday| holiday.date.to_string() == date)
                .map(|holiday| holiday.name.as_str())
        };
        assert_eq!(name_on("2026-08-31"), Some("National Day"));
        assert_eq!(name_on("2026-09-16"), Some("Malaysia Day"));
    }
}
