# malaysia-holiday

Malaysian public holidays and school holidays (Kumpulan A and B).

This is a Rust port of the PHP package [afiqiqmal/malaysiaholiday](https://github.com/afiqiqmal/MalaysiaHoliday). Both are maintained. Serialized responses give the same JSON as the PHP package.

For other countries, see [country-holiday](https://github.com/afiqiqmal/country-holiday-rs).

## Install

```sh
cargo add malaysia-holiday
# optional: a blocking API for non-async code
cargo add malaysia-holiday --features blocking
```

## Public holidays

```rust
use malaysia_holiday::{MalaysiaHoliday, Month};

// Nationwide, current year
let response = MalaysiaHoliday::new().get().await?;

// Specific years
let response = MalaysiaHoliday::new().year(2026).get().await?;
let response = MalaysiaHoliday::new().years([2025, 2026]).get().await?;

// By state (aliases: Johore, KL, Malacca, Pulau Pinang)
let response = MalaysiaHoliday::new().from_state("Selangor").get().await?;
let response = MalaysiaHoliday::new().from_states(["Selangor", "Malacca"]).years([2025, 2026]).get().await?;

// Group or filter by month (the filter wins if both are set)
let response = MalaysiaHoliday::new().group_by_month().get().await?;
let response = MalaysiaHoliday::new().filter_by_month(Month::January).get().await?;

// Without an async runtime (feature "blocking")
let response = MalaysiaHoliday::new().get_blocking()?;
```

An unknown state is listed in `error_messages` with an empty `collection`. A failed request returns `Err`.

## School holidays

```rust
use malaysia_holiday::MalaysiaSchoolHoliday;

let response = MalaysiaSchoolHoliday::new().get().await?; // all groups, current year
let response = MalaysiaSchoolHoliday::new().from_states(["Selangor", "Kedah"]).year(2026).get().await?;
```

Holidays are read from publicholidays.com.my, which shows only the current academic year. Other years come from calendarmalaysia.com; `source` says which page was used. A year that neither site lists returns `Err(Error::NotPublished(year))`.

## Differences from the PHP package

- With no state selected, `get()` returns the nationwide list (PHP returns an empty list unless `fromAllState()` is called).
- Months are given as `chrono::Month` (re-exported as `Month`) instead of a name or number.
- Failures return `Err` instead of `['status' => false, 'message' => ...]`.

## Tests

Tests run against recorded pages in `tests/fixtures`, shared with the PHP package. To record new pages, use the PHP package's `RECORD_FIXTURES=1` and copy the files here.

```sh
cargo test --all-features
```

## License

MIT
