use errors::{anyhow, bail, Result};
use jiff::tz::Offset;
use jiff::{civil, tz};
use regex::Regex;
use serde::Deserialize;
use std::sync::LazyLock;

// See https://github.com/getzola/zola/issues/2071#issuecomment-1530610650
static YAML_DATETIME_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^"?(?P<year>[0-9]{4})-(?P<month>[0-9][0-9]?)-(?P<day>[0-9][0-9]?)(?:(?:[Tt]|[ \t]+)(?P<hour>[0-9][0-9]?):(?P<minute>[0-9]{2}):(?P<second>[0-9]{2})(?P<fraction>\.[0-9]{0,9})?[ \t]*(?:(?P<utc>Z)|(?P<offset>(?P<offset_hour>[-+][0-9][0-9]?)(?::(?P<offset_minute>[0-9][0-9]))?))?)?"?$"#).unwrap()
});
fn parse_yaml_datetime(date_string: &str) -> Result<jiff::Timestamp> {
    let captures = YAML_DATETIME_RE
        .captures(date_string)
        .ok_or_else(|| anyhow!("Error parsing YAML datetime"))?;
    let year = captures.name("year").unwrap().as_str().parse::<i16>()?;
    let month = captures.name("month").unwrap().as_str().parse::<i8>()?;
    let day = captures.name("day").unwrap().as_str().parse::<i8>()?;
    let hour = captures.name("hour").map(|h| h.as_str().parse::<i8>()).transpose()?.unwrap_or(0);
    let minute =
        captures.name("minute").map(|m| m.as_str().parse::<i8>()).transpose()?.unwrap_or(0);
    let second =
        captures.name("second").map(|s| s.as_str().parse::<i8>()).transpose()?.unwrap_or(0);

    let fraction_raw = captures.name("fraction").map(|f| f.as_str()).unwrap_or("");
    let fraction_intermediate = fraction_raw.trim_end_matches("0");
    // Prepare for eventual conversion into nanoseconds
    let nanosecond = (if !fraction_intermediate.is_empty() { fraction_intermediate } else { "0" }
        .parse::<f64>()
        .unwrap_or(0.0)
        * 1_000_000_000.0) as i32;

    let datetime = civil::DateTime::new(year, month, day, hour, minute, second, nanosecond)?;

    let zoned = if let Some(offset_hour) = captures.name("offset_hour") {
        let offset_hour = offset_hour.as_str().parse::<i32>()?;
        if offset_hour < -25 || offset_hour > 25 {
            bail!("Invalid time zone offset hours")
        }
        let offset_minute = captures
            .name("offset_minute")
            .map(|m| m.as_str().parse::<i32>())
            .transpose()?
            .unwrap_or(0);
        if offset_minute < 0 || offset_minute > 59 {
            bail!("Invalid time zone offset minutes")
        }
        let seconds = offset_hour * 3600 + offset_minute * 60;
        let offset = Offset::from_seconds(seconds)?;
        tz::TimeZone::fixed(offset).to_zoned(datetime)?
    } else {
        tz::TimeZone::UTC.to_zoned(datetime)?
    };

    Ok(zoned.timestamp())
}

/// Used as an attribute when we want to convert from TOML to a string date
/// If a TOML datetime isn't present, it will accept a string and push it through
/// TOML's date time parser to ensure only valid dates are accepted.
/// Inspired by this proposal: <https://github.com/alexcrichton/toml-rs/issues/269>
pub fn from_unknown_datetime<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::Error;
    use std::str::FromStr;

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum MaybeDatetime {
        Datetime(toml::value::Datetime),
        String(String),
    }

    match MaybeDatetime::deserialize(deserializer)? {
        MaybeDatetime::Datetime(d) => Ok(Some(d.to_string())),
        MaybeDatetime::String(s) => {
            if let Ok(d) = toml::value::Datetime::from_str(&s) {
                Ok(Some(d.to_string()))
            } else if let Ok(d) = jiff::Timestamp::from_str(&s) {
                Ok(Some(d.to_string()))
            } else if let Ok(d) = parse_yaml_datetime(&s) {
                // Ensure that the resulting string is easily reparseable down the line.
                // In content::front_matter::page.rs where these strings are currently used,
                // Rfc3339 works with the explicit demands in that code but not always with the result of
                // _to_string.
                Ok(Some(d.to_string()))
            } else {
                Err(D::Error::custom("Unable to parse datetime"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_yaml_datetime;

    #[test]
    fn yaml_draft_timestamp_pass() {
        // tests only the values from the YAML 1.1 Timestamp Draft
        // See https://yaml.org/type/timestamp.html
        let canonical = "2001-12-15T02:59:43.1Z";
        let valid_iso8601 = "2001-12-14t21:59:43.10-05:00";
        let space_separated = "2001-12-14 21:59:43.10 -5";
        let no_time_zone = "2001-12-15 2:59:43.10";
        let date = "2002-12-14";
        assert_eq!(
            parse_yaml_datetime(canonical).unwrap(),
            "2001-12-15T02:59:43.100+00:00".parse().unwrap(),
        );
        assert_eq!(
            parse_yaml_datetime(valid_iso8601).unwrap(),
            "2001-12-14T21:59:43.100-05:00".parse().unwrap()
        );
        assert_eq!(
            parse_yaml_datetime(space_separated).unwrap(),
            "2001-12-14T21:59:43.100-05:00".parse().unwrap()
        );
        assert_eq!(
            parse_yaml_datetime(no_time_zone).unwrap(),
            "2001-12-15T02:59:43.100+00:00".parse().unwrap()
        );
        assert_eq!(
            parse_yaml_datetime(date).unwrap(),
            "2002-12-14T00:00:00.000+00:00".parse().unwrap()
        );
    }

    #[test]
    fn yaml_spec_invalid_dates_fail() {
        let invalid_month = "2001-13-15";
        assert!(parse_yaml_datetime(invalid_month).is_err());

        let invalid_month = "2001-13-15T02:59:43.1Z";
        assert!(parse_yaml_datetime(invalid_month).is_err());

        let no_digits_in_year = "xxxx-12-15";
        assert!(parse_yaml_datetime(no_digits_in_year).is_err());

        let no_digits_in_year = "xxxx-12-15T02:59:43.1Z";
        assert!(parse_yaml_datetime(no_digits_in_year).is_err());

        let no_digits_in_month = "2001-xx-15";
        assert!(parse_yaml_datetime(no_digits_in_month).is_err());

        let no_digits_in_month = "2001-xx-15T02:59:43.1Z";
        assert!(parse_yaml_datetime(no_digits_in_month).is_err());

        let no_digits_in_day = "2001-12-xx";
        assert!(parse_yaml_datetime(no_digits_in_day).is_err());

        let no_digits_in_day = "2001-12-xx:59:43.1Z";
        assert!(parse_yaml_datetime(no_digits_in_day).is_err());

        let unparseable_time = "2001-12-15:69:43.1Z";
        assert!(parse_yaml_datetime(unparseable_time).is_err());

        let unparseable_time = "2001-12-15:59:4x.1Z";
        assert!(parse_yaml_datetime(unparseable_time).is_err());
    }

    #[test]
    fn toml_test_pass() {
        // tests subset from toml-test
        // Taken from https://github.com/toml-lang/toml-test/tree/a80ce8268cbcf5ea95f02b2e6d6cc38406ce28c9/tests/valid/datetime
        let space = "1987-07-05 17:45:00Z";
        // Z is not allowed to be lowercase
        let lower = "1987-07-05t17:45:00Z";

        let first_offset = "0001-01-01 00:00:00Z";
        let first_local = "0001-01-01 00:00:00";
        let first_date = "0001-01-01";
        let last_offset = "9999-12-30 22:00:00Z";
        let last_local = "9999-12-30 22:00:00";
        let last_date = "9999-12-30";

        // valid leap years
        let datetime_2000 = "2000-02-29 15:15:15Z";
        let datetime_2024 = "2024-02-29 15:15:15Z";

        // milliseconds
        let ms1 = "1987-07-05T17:45:56.123Z";
        let ms2 = "1987-07-05T17:45:56.6Z";

        // timezones
        let utc = "1987-07-05T17:45:56Z";
        let pdt = "1987-07-05T17:45:56-05:00";
        let nzst = "1987-07-05T17:45:56+12:00";
        let nzdt = "1987-07-05T17:45:56+13:00"; // DST

        assert_eq!(
            parse_yaml_datetime(space).unwrap(),
            "1987-07-05T17:45:00.000+00:00".parse().unwrap()
        );
        assert_eq!(
            parse_yaml_datetime(lower).unwrap(),
            "1987-07-05T17:45:00.000+00:00".parse().unwrap()
        );

        assert_eq!(
            parse_yaml_datetime(first_offset).unwrap(),
            "0001-01-01T00:00:00.000+00:00".parse().unwrap()
        );
        assert_eq!(
            parse_yaml_datetime(first_local).unwrap(),
            "0001-01-01T00:00:00.000+00:00".parse().unwrap()
        );
        assert_eq!(
            parse_yaml_datetime(first_date).unwrap(),
            "0001-01-01T00:00:00.000+00:00".parse().unwrap()
        );
        assert_eq!(
            parse_yaml_datetime(last_offset).unwrap(),
            "9999-12-30T22:00:00Z".parse().unwrap()
        );
        assert_eq!(
            parse_yaml_datetime(last_local).unwrap(),
            "9999-12-30T22:00:00Z".parse().unwrap()
        );
        assert_eq!(
            parse_yaml_datetime(last_date).unwrap(),
            "9999-12-30T00:00:00.000+00:00".parse().unwrap()
        );

        assert_eq!(
            parse_yaml_datetime(datetime_2000).unwrap(),
            "2000-02-29T15:15:15.000+00:00".parse().unwrap()
        );
        assert_eq!(
            parse_yaml_datetime(datetime_2024).unwrap(),
            "2024-02-29T15:15:15.000+00:00".parse().unwrap()
        );

        assert_eq!(
            parse_yaml_datetime(ms1).unwrap(),
            "1987-07-05T17:45:56.123+00:00".parse().unwrap()
        );
        assert_eq!(
            parse_yaml_datetime(ms2).unwrap(),
            "1987-07-05T17:45:56.600+00:00".parse().unwrap()
        );

        assert_eq!(
            parse_yaml_datetime(utc).unwrap(),
            "1987-07-05T17:45:56.000+00:00".parse().unwrap()
        );
        assert_eq!(
            parse_yaml_datetime(pdt).unwrap(),
            "1987-07-05T22:45:56.000+00:00".parse().unwrap()
        );
        assert_eq!(
            parse_yaml_datetime(nzst).unwrap(),
            "1987-07-05T05:45:56.000+00:00".parse().unwrap()
        );
        assert_eq!(
            parse_yaml_datetime(nzdt).unwrap(),
            "1987-07-05T04:45:56.000+00:00".parse().unwrap()
        );
    }

    #[test]
    fn toml_test_fail() {
        let not_a_leap_year = "2100-02-29T15:15:15Z";
        assert!(parse_yaml_datetime(not_a_leap_year).is_err());

        let feb_30 = "1988-02-30T15:15:15Z";
        assert!(parse_yaml_datetime(feb_30).is_err());

        let hour_over = "2006-01-01T24:00:00-00:00";
        assert!(parse_yaml_datetime(hour_over).is_err());

        let mday_over = "2006-01-32T00:00:00-00:00";
        assert!(parse_yaml_datetime(mday_over).is_err());

        let mday_under = "2006-01-00T00:00:00-00:00";
        assert!(parse_yaml_datetime(mday_under).is_err());

        let minute_over = "2006-01-01T00:60:00-00:00";
        assert!(parse_yaml_datetime(minute_over).is_err());

        let month_over = "2006-13-01T00:00:00-00:00";
        assert!(parse_yaml_datetime(month_over).is_err());

        let month_under = "2007-00-01T00:00:00-00:00";
        assert!(parse_yaml_datetime(month_under).is_err());

        let no_secs = "1987-07-05T17:45Z";
        assert!(parse_yaml_datetime(no_secs).is_err());

        let no_sep = "1987-07-0517:45:00Z";
        assert!(parse_yaml_datetime(no_sep).is_err());

        // 'time' supports up until ±25:59:59
        let offset_overflow = "1985-06-18 17:04:07+26:00";
        assert!(parse_yaml_datetime(offset_overflow).is_err());

        let offset_overflow = "1985-06-18 17:04:07+12:61";
        assert!(parse_yaml_datetime(offset_overflow).is_err());

        let second_overflow = "2006-01-01T00:00:61-00:00";
        assert!(parse_yaml_datetime(second_overflow).is_err());

        let y10k = "10000-01-01 00:00:00z";
        assert!(parse_yaml_datetime(y10k).is_err());
    }
}
