use chrono::{Datelike, Duration as ChronoDuration, Local, NaiveDate, Timelike};

use crate::pkg::log;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetDate {
    pub date: NaiveDate,
}

impl TargetDate {
    pub fn today() -> Self {
        Self {
            date: Local::now().date_naive(),
        }
    }

    pub fn from_override(raw: Option<&str>) -> Self {
        let Some(raw) = raw else {
            return Self::today();
        };
        if let Some(date) = parse_iso_date(raw) {
            return Self { date };
        }
        log::warn(format!("invalid --date '{raw}', using today"));
        Self::today()
    }

    pub fn label(&self) -> String {
        self.date.format("%Y-%m-%d").to_string()
    }

    pub fn add_days(&self, days: i64) -> Self {
        Self {
            date: self.date + ChronoDuration::days(days),
        }
    }
}

pub fn parse_iso_date(value: &str) -> Option<NaiveDate> {
    let parts: Vec<&str> = value.trim().split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let year: i32 = parts[0].parse().ok()?;
    let month: u32 = parts[1].parse().ok()?;
    let day: u32 = parts[2].parse().ok()?;
    NaiveDate::from_ymd_opt(year, month, day)
}

pub fn parse_title_date(title: &str) -> Option<NaiveDate> {
    parse_iso_date(title)
}

/// Moment-style date formatting subset used by Obsidian's daily-notes config and templates.
pub fn format_moment(format: &str, date: NaiveDate) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    const WEEKDAYS: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];

    let month_index = date.month0() as usize;
    let weekday_index = date.weekday().num_days_from_sunday() as usize;
    let tokens = [
        "YYYY", "YY", "MMMM", "MMM", "MM", "M", "DD", "D", "dddd", "ddd", "dd", "d", "HH", "H",
        "mm", "m", "ss", "s",
    ];

    let expand = |token: &str| -> String {
        match token {
            "YYYY" => format!("{:04}", date.year()),
            "YY" => format!("{:02}", date.year() % 100),
            "MMMM" => MONTHS[month_index].to_owned(),
            "MMM" => MONTHS[month_index][..3].to_owned(),
            "MM" => format!("{:02}", date.month()),
            "M" => format!("{}", date.month()),
            "DD" => format!("{:02}", date.day()),
            "D" => format!("{}", date.day()),
            "dddd" => WEEKDAYS[weekday_index].to_owned(),
            "ddd" => WEEKDAYS[weekday_index][..3].to_owned(),
            "dd" => WEEKDAYS[weekday_index][..2].to_owned(),
            "d" => format!("{weekday_index}"),
            "HH" => format!("{:02}", 0),
            "H" => "0".to_owned(),
            "mm" => format!("{:02}", 0),
            "m" => "0".to_owned(),
            "ss" => format!("{:02}", 0),
            "s" => "0".to_owned(),
            other => other.to_owned(),
        }
    };

    let mut result = String::new();
    let mut index = 0;
    while index < format.len() {
        let rest = &format[index..];
        if let Some(token) = tokens.iter().find(|token| rest.starts_with(*token)) {
            result.push_str(&expand(token));
            index += token.len();
            continue;
        }
        let Some(ch) = rest.chars().next() else {
            break;
        };
        result.push(ch);
        index += ch.len_utf8();
    }
    result
}

pub fn current_hour() -> u32 {
    Local::now().hour()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_dates() {
        let target = TargetDate::from_override(Some("2026-12-20"));
        assert_eq!(target.label(), "2026-12-20");
        assert_eq!(
            format_moment("YYYY/MM/YYYY-MM-DD", target.date),
            "2026/12/2026-12-20"
        );
        assert_eq!(
            format_moment("dddd, MMMM D, YYYY", target.date),
            "Sunday, December 20, 2026"
        );
        let previous = target.add_days(-1);
        assert_eq!(previous.label(), "2026-12-19");
    }

    #[test]
    fn invalid_override_falls_back() {
        assert_eq!(parse_iso_date("2026-02-30"), None);
        assert!(parse_iso_date("not-a-date").is_none());
    }
}
