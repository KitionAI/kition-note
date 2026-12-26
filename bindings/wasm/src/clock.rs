//! Dates for comments and variables: now (UTC, or local for the editor's Insert date), ISO 8601
//! parsing, and `{{date}}` placeholders. The time and the page's time zone are kition-sdk's
//! (`kition_kit::clock`, platform E24).

use kition_kit::clock;

/// A civil date and time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTime {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl DateTime {
    /// The time `millis` after 1970-01-01T00:00Z, in UTC.
    pub fn from_millis(millis: i64) -> Self {
        let clock::Civil { year, month, day, hour, minute, second } = clock::Civil::of(millis);
        Self { year, month, day, hour, minute, second }
    }

    /// `2026-10-23`, `2026-10-23T14:05`, `2026-10-23T14:05:09` (and a zone suffix, ignored).
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let digits = |range: std::ops::Range<usize>| {
            text.get(range).filter(|part| part.bytes().all(|b| b.is_ascii_digit())).and_then(|part| part.parse::<u32>().ok())
        };
        if text.get(4..5) != Some("-") || text.get(7..8) != Some("-") {
            return None;
        }
        let (year, month, day) = (i64::from(digits(0..4)?), digits(5..7)?, digits(8..10)?);
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return None;
        }
        let mut found = Self { year, month, day, hour: 0, minute: 0, second: 0 };
        if text.len() > 10 {
            if !matches!(text.get(10..11), Some("T" | " ")) || text.get(13..14) != Some(":") {
                return None;
            }
            found.hour = digits(11..13).filter(|hour| *hour < 24)?;
            found.minute = digits(14..16).filter(|minute| *minute < 60)?;
            if text.get(16..17) == Some(":") {
                found.second = digits(17..19).filter(|second| *second < 61)?;
            }
        }
        Some(found)
    }

    /// `2026-10-23T14:05:09Z` (a comment's time is kition-sdk's now, `kition_kit::comments::now`).
    #[cfg(test)]
    pub fn iso(&self) -> String {
        format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", self.year, self.month, self.day, self.hour, self.minute, self.second)
    }

    /// The date in a `{{date:FORMAT}}` pattern: `YYYY`, `YY`, `MM`, `M`, `DD`, `D`, `HH`, `mm`,
    /// `ss`; other characters stay.
    pub fn format(&self, pattern: &str) -> String {
        let mut out = String::new();
        let mut rest = pattern;
        while let Some(c) = rest.chars().next() {
            let tokens: [(&str, String); 9] = [
                ("YYYY", format!("{:04}", self.year)),
                ("YY", format!("{:02}", self.year.rem_euclid(100))),
                ("MM", format!("{:02}", self.month)),
                ("M", self.month.to_string()),
                ("DD", format!("{:02}", self.day)),
                ("D", self.day.to_string()),
                ("HH", format!("{:02}", self.hour)),
                ("mm", format!("{:02}", self.minute)),
                ("ss", format!("{:02}", self.second)),
            ];
            if let Some((token, value)) = tokens.iter().find(|(token, _)| rest.starts_with(token)) {
                out.push_str(value);
                rest = rest.get(token.len()..).unwrap_or_default();
            } else {
                out.push(c);
                rest = rest.get(c.len_utf8()..).unwrap_or_default();
            }
        }
        out
    }
}

/// Now, in UTC.
pub fn now() -> DateTime {
    DateTime::from_millis(clock::now())
}

/// The most minutes a time zone is ahead of or behind UTC that a caller can give.
pub const MAX_OFFSET: i64 = 18 * 60;

/// Now, in local time: `offset` minutes ahead of UTC (behind when negative), or the time zone of
/// the page the engine runs in when not given. Outside a page (the headless kit) there is no local
/// time zone to read, and the time is UTC.
pub fn local_now(offset: Option<i64>) -> DateTime {
    let now = clock::now();
    DateTime::from_millis(offset.map_or_else(|| clock::to_local(now), |offset| now.saturating_add(offset.saturating_mul(60_000))))
}

/// Milliseconds to tell how long ago something was (two clicks or one double click). Never a time
/// `SOURCE_DATE_EPOCH` fixes, by which everything happens at once.
#[cfg(target_arch = "wasm32")]
pub(crate) fn now_millis() -> i64 {
    js_sys::Date::now() as i64
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn now_millis() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(0))
}

/// `{{title}}`, `{{date}}`, `{{time}}` and `{{date:FORMAT}}` filled in, as a new note from the host
/// gets them.
pub fn expand_variables(markdown: &str, title: &str, when: &DateTime) -> String {
    let mut out = String::new();
    let mut rest = markdown;
    while let Some(open) = rest.find("{{") {
        out.push_str(rest.get(..open).unwrap_or_default());
        let after = rest.get(open + 2..).unwrap_or_default();
        let Some(close) = after.find("}}") else {
            out.push_str(rest.get(open..).unwrap_or_default());
            return out;
        };
        let name = after.get(..close).unwrap_or_default().trim();
        let value = match name {
            "title" => Some(title.to_owned()),
            "date" => Some(when.format("YYYY-MM-DD")),
            "time" => Some(when.format("HH:mm")),
            _ => name.strip_prefix("date:").map(|pattern| when.format(pattern.trim())),
        };
        match value {
            Some(value) => out.push_str(&value),
            None => out.push_str(rest.get(open..open + 2 + close + 2).unwrap_or_default()),
        }
        rest = after.get(close + 2..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_convert_parse_and_format() {
        assert_eq!(DateTime::from_millis(0).iso(), "1970-01-01T00:00:00Z");
        assert_eq!(DateTime::from_millis(1_792_764_309_000).iso(), "2026-10-23T14:05:09Z");
        let when = DateTime::parse("2026-10-23T14:05").unwrap();
        assert_eq!(when.format("DD.MM.YYYY HH:mm"), "23.10.2026 14:05");
        assert!(DateTime::parse("2026-13-01").is_none());
        assert!(DateTime::parse("yesterday").is_none());
        assert_eq!(
            expand_variables("# {{title}}\n{{date}} {{time}} {{date:YYYY/M/D}} {{other}} {{", "Plan", &when),
            "# Plan\n2026-10-23 14:05 2026/10/23 {{other}} {{"
        );
    }
}
