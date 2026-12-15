//! The `strftime` dialect of [`CellFormats`](crate::CellFormats), applied through jiff.
//!
//! Formats keep the meaning they had when cells were formatted with chrono. jiff reads most
//! directives the same way; the ones it reads differently, or doesn't support, are rewritten
//! into jiff directives, or into the text chrono showed, first.

use jiff::fmt::strtime::BrokenDownTime;
use std::borrow::Cow;

/// What a pattern is rewritten for.
#[derive(Clone, Copy)]
pub(crate) enum Use<'a> {
    /// Formatting this value.
    Format(&'a BrokenDownTime),
    Parse,
}

/// `pattern` with every directive jiff reads differently replaced.
pub(crate) fn to_jiff<'a>(pattern: &'a str, to: Use<'_>) -> Cow<'a, str> {
    if !pattern.contains('%') {
        return Cow::Borrowed(pattern);
    }
    let mut out = String::with_capacity(pattern.len() + 8);
    let mut rest = pattern;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let spec = directive(&rest[start..]);
        match replacement(spec, to) {
            Some(replaced) => out.push_str(&replaced),
            None => out.push_str(spec),
        }
        rest = &rest[start + spec.len()..];
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// The directive at the start of `text`: `%`, its flags, width and colons, then one character.
fn directive(text: &str) -> &str {
    let modifiers = text[1..]
        .find(|c: char| !matches!(c, '-' | '_' | '0'..='9' | '^' | '#' | ':' | '.'))
        .map_or(text.len(), |i| i + 1);
    let end = text[modifiers..]
        .chars()
        .next()
        .map_or(modifiers, |c| modifiers + c.len_utf8());
    &text[..end]
}

fn replacement(spec: &str, to: Use<'_>) -> Option<Cow<'static, str>> {
    let fixed = match spec {
        "%c" => "%a %b %e %H:%M:%S %Y",
        "%x" => "%m/%d/%y",
        "%X" => "%H:%M:%S",
        "%v" => "%e-%b-%Y",
        "%r" => "%I:%M:%S %p",
        "%f" => "%9f",
        "%C" => "%02C",
        "%#z" => "%z",
        _ => {
            return match to {
                Use::Parse => parsed(spec).map(Cow::Borrowed),
                Use::Format(value) => formatted(spec, value),
            };
        }
    };
    Some(Cow::Borrowed(fixed))
}

fn parsed(spec: &str) -> Option<&'static str> {
    Some(match spec {
        // A zone name is skipped and the offset of the value kept; a numeric offset is read.
        "%Z" => "%:Q",
        "%+" => "%Y-%m-%dT%H:%M:%S%.f%:z",
        _ => return None,
    })
}

fn formatted(spec: &str, value: &BrokenDownTime) -> Option<Cow<'static, str>> {
    let week_year = value.to_date().ok().map(|d| d.iso_week_date().year());
    let negative = |year: Option<i16>| year.is_some_and(|y| y < 0);
    let two_digits =
        |year: Option<i16>| year.map(|y| Cow::Owned(format!("{:02}", y.rem_euclid(100))));
    let fixed = match spec {
        // The values hold fixed offsets, shown as such.
        "%Z" => "%:z",
        // Fractions in groups of 3 digits, none when zero.
        "%.f" => fraction(value),
        "%+" => match fraction(value) {
            "" => "%Y-%m-%dT%H:%M:%S%:z",
            "%.3f" => "%Y-%m-%dT%H:%M:%S%.3f%:z",
            "%.6f" => "%Y-%m-%dT%H:%M:%S%.6f%:z",
            _ => "%Y-%m-%dT%H:%M:%S%.9f%:z",
        },
        // Negative years with 4 digits after the sign, two-digit years of them modulo 100.
        "%Y" if negative(value.year()) => "%05Y",
        "%G" if negative(week_year) => "%05G",
        "%y" if negative(value.year()) => return two_digits(value.year()),
        "%g" if negative(week_year) => return two_digits(week_year),
        // Whole seconds before the instant, also before 1970.
        "%s" => {
            let instant = value.timestamp()?;
            let before = i64::from(instant.subsec_nanosecond() < 0);
            return Some(Cow::Owned((instant.as_second() - before).to_string()));
        }
        _ => return None,
    };
    Some(Cow::Borrowed(fixed))
}

fn fraction(value: &BrokenDownTime) -> &'static str {
    match value.subsec_nanosecond().unwrap_or(0) {
        0 => "",
        n if n % 1_000_000 == 0 => "%.3f",
        n if n % 1_000 == 0 => "%.6f",
        _ => "%.9f",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::{date, time};

    #[test]
    fn rewrites_only_whole_directives() {
        let value = BrokenDownTime::from(date(2026, 3, 7));
        let to = Use::Format(&value);
        assert_eq!(
            to_jiff("%%c %c %-d %3f %f", to),
            "%%c %a %b %e %H:%M:%S %Y %-d %3f %9f"
        );
        assert_eq!(to_jiff("%Y-%m-%d", to), "%Y-%m-%d");
        assert_eq!(to_jiff("100%", to), "100%");
        assert_eq!(to_jiff("%é", to), "%é");
    }

    #[test]
    fn fractions_in_groups_of_three() {
        let shown = |nanos| {
            let value = BrokenDownTime::from(time(1, 2, 3, nanos));
            to_jiff("%S%.f", Use::Format(&value)).into_owned()
        };
        assert_eq!(shown(0), "%S");
        assert_eq!(shown(250_000_000), "%S%.3f");
        assert_eq!(shown(1_000), "%S%.6f");
        assert_eq!(shown(1), "%S%.9f");
        assert_eq!(to_jiff("%S%.f", Use::Parse), "%S%.f");
    }
}
