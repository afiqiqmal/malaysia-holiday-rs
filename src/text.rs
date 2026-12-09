//! Text helpers matching the PHP package's Symfony DomCrawler behaviour.

use chrono::NaiveDate;
use scraper::ElementRef;

/// Text with runs of ASCII whitespace collapsed and trimmed, like Symfony's `Crawler::text()`.
pub(crate) fn normalized_text(element: ElementRef<'_>) -> String {
    element
        .text()
        .collect::<String>()
        .split_ascii_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Raw text content, like DOM's `textContent`.
pub(crate) fn raw_text(element: ElementRef<'_>) -> String {
    element.text().collect()
}

/// PHP's default `trim()` characters.
pub(crate) fn php_trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B'])
}

pub(crate) fn child_elements(element: ElementRef<'_>) -> Vec<ElementRef<'_>> {
    element.children().filter_map(ElementRef::wrap).collect()
}

/// Month number from a full or three-letter English name ("January", "Jan", "Sept").
pub(crate) fn month_from_name(name: &str) -> Option<u32> {
    const MONTHS: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    let name = name.to_ascii_lowercase();

    MONTHS
        .iter()
        .position(|month| {
            *month == name
                || (name.len() == 3 && month.starts_with(&name))
                || (name == "sept" && *month == "september")
        })
        .map(|index| index as u32 + 1)
}

/// Parse "<month> <day> <year>", e.g. "Jan 01 2026".
pub(crate) fn parse_month_day_year(text: &str) -> Option<NaiveDate> {
    let mut parts = text.split_whitespace();
    let month = month_from_name(parts.next()?)?;
    let day = parts.next()?.parse().ok()?;
    let year = parts.next()?.parse().ok()?;

    if parts.next().is_some() {
        return None;
    }

    NaiveDate::from_ymd_opt(year, month, day)
}

/// Parse "<day> <month> <year>", e.g. "21 Mar 2026".
pub(crate) fn parse_day_month_year(text: &str) -> Option<NaiveDate> {
    let mut parts = text.split_whitespace();
    let day = parts.next()?.parse().ok()?;
    let month = month_from_name(parts.next()?)?;
    let year = parts.next()?.parse().ok()?;

    if parts.next().is_some() {
        return None;
    }

    NaiveDate::from_ymd_opt(year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_short_and_long_month_names() {
        assert_eq!(
            parse_month_day_year("Jan 01 2026"),
            NaiveDate::from_ymd_opt(2026, 1, 1)
        );
        assert_eq!(
            parse_day_month_year("7 Sept 2026"),
            NaiveDate::from_ymd_opt(2026, 9, 7)
        );
        assert_eq!(
            parse_day_month_year("07 September 2026"),
            NaiveDate::from_ymd_opt(2026, 9, 7)
        );
        assert_eq!(parse_day_month_year("31 Feb 2026"), None);
        assert_eq!(parse_month_day_year(" 2026"), None);
    }
}
