//! `CellFormats` (EDIT-13): what each format directive shows and what the editor parses, pinned as text.

use egui_tabular::CellFormats;
use egui_tabular::rvariant::{Variant, VariantTy};

const Date: VariantTy = VariantTy::Date;
const Time: VariantTy = VariantTy::Time;
const DateTime: VariantTy = VariantTy::DateTime;

fn value(ty: &VariantTy, text: &str) -> Variant {
    Variant::try_from_str(text, ty).unwrap()
}

/// `formats` with `format` for values of type `ty`.
fn with_format(ty: &VariantTy, format: &str) -> CellFormats {
    let mut formats = CellFormats::default();
    match ty {
        VariantTy::Date => formats.date = format.into(),
        VariantTy::Time => formats.time = format.into(),
        _ => formats.datetime = format.into(),
    }
    formats
}

/// (type, format, value, shown)
const SHOWN: &[(VariantTy, &str, &str, &str)] = &[
    (Date, "%Y-%m-%d", "2026-03-07", "2026-03-07"),
    (Date, "%Y-%m-%d", "2026-12-31", "2026-12-31"),
    (Date, "%d.%m.%Y", "2026-03-07", "07.03.2026"),
    (Date, "%d.%m.%Y", "2026-12-31", "31.12.2026"),
    (Date, "%d/%m/%y", "2026-03-07", "07/03/26"),
    (Date, "%d/%m/%y", "2026-12-31", "31/12/26"),
    (Date, "%e %b %Y", "2026-03-07", " 7 Mar 2026"),
    (Date, "%e %b %Y", "2026-12-31", "31 Dec 2026"),
    (
        Date,
        "%A, %B %d, %Y",
        "2026-03-07",
        "Saturday, March 07, 2026",
    ),
    (
        Date,
        "%A, %B %d, %Y",
        "2026-12-31",
        "Thursday, December 31, 2026",
    ),
    (Date, "%a %d %b", "2026-03-07", "Sat 07 Mar"),
    (Date, "%a %d %b", "2026-12-31", "Thu 31 Dec"),
    (Date, "%-d.%-m.%Y", "2026-03-07", "7.3.2026"),
    (Date, "%-d.%-m.%Y", "2026-12-31", "31.12.2026"),
    (Date, "%j", "2026-03-07", "066"),
    (Date, "%j", "2026-12-31", "365"),
    (Date, "%F", "2026-03-07", "2026-03-07"),
    (Date, "%F", "2026-12-31", "2026-12-31"),
    (Date, "%D", "2026-03-07", "03/07/26"),
    (Date, "%D", "2026-12-31", "12/31/26"),
    (Date, "%x", "2026-03-07", "03/07/26"),
    (Date, "%x", "2026-12-31", "12/31/26"),
    (Date, "%G-W%V-%u", "2026-03-07", "2026-W10-6"),
    (Date, "%G-W%V-%u", "2026-12-31", "2026-W53-4"),
    (Date, "%U %W %w", "2026-03-07", "09 09 6"),
    (Date, "%U %W %w", "2026-12-31", "52 52 4"),
    (Date, "%C %y", "2026-03-07", "20 26"),
    (Date, "%C %y", "2026-12-31", "20 26"),
    (Date, "%h", "2026-03-07", "Mar"),
    (Date, "%h", "2026-12-31", "Dec"),
    (Date, "%_m/%_d", "2026-03-07", " 3/ 7"),
    (Date, "%_m/%_d", "2026-12-31", "12/31"),
    (Date, "%Y年%m月%d日", "2026-03-07", "2026年03月07日"),
    (Date, "%Y年%m月%d日", "2026-12-31", "2026年12月31日"),
    (Date, "%%Y", "2026-03-07", "%Y"),
    (Date, "%%Y", "2026-12-31", "%Y"),
    (Date, "%v", "2026-03-07", " 7-Mar-2026"),
    (Date, "%v", "2026-12-31", "31-Dec-2026"),
    (Date, "%-j", "2026-03-07", "66"),
    (Date, "%-j", "2026-12-31", "365"),
    (Time, "%H:%M:%S", "09:05:03.25", "09:05:03"),
    (Time, "%H:%M:%S", "21:45:00", "21:45:00"),
    (Time, "%H:%M", "09:05:03.25", "09:05"),
    (Time, "%H:%M", "21:45:00", "21:45"),
    (Time, "%I:%M %p", "09:05:03.25", "09:05 AM"),
    (Time, "%I:%M %p", "21:45:00", "09:45 PM"),
    (Time, "%l:%M %P", "09:05:03.25", " 9:05 am"),
    (Time, "%l:%M %P", "21:45:00", " 9:45 pm"),
    (Time, "%H:%M:%S%.f", "09:05:03.25", "09:05:03.250"),
    (Time, "%H:%M:%S%.f", "21:45:00", "21:45:00"),
    (Time, "%H:%M:%S%.3f", "09:05:03.25", "09:05:03.250"),
    (Time, "%H:%M:%S%.3f", "21:45:00", "21:45:00.000"),
    (Time, "%H:%M:%S%.6f", "09:05:03.25", "09:05:03.250000"),
    (Time, "%H:%M:%S%.6f", "21:45:00", "21:45:00.000000"),
    (Time, "%H:%M:%S%.9f", "09:05:03.25", "09:05:03.250000000"),
    (Time, "%H:%M:%S%.9f", "21:45:00", "21:45:00.000000000"),
    (Time, "%T", "09:05:03.25", "09:05:03"),
    (Time, "%T", "21:45:00", "21:45:00"),
    (Time, "%R", "09:05:03.25", "09:05"),
    (Time, "%R", "21:45:00", "21:45"),
    (Time, "%k", "09:05:03.25", " 9"),
    (Time, "%k", "21:45:00", "21"),
    (Time, "%r", "09:05:03.25", "09:05:03 AM"),
    (Time, "%r", "21:45:00", "09:45:00 PM"),
    (Time, "%X", "09:05:03.25", "09:05:03"),
    (Time, "%X", "21:45:00", "21:45:00"),
    (Time, "%f", "09:05:03.25", "250000000"),
    (Time, "%f", "21:45:00", "000000000"),
    (Time, "%3f", "09:05:03.25", "250"),
    (Time, "%3f", "21:45:00", "000"),
    (Time, "%-H:%M", "09:05:03.25", "9:05"),
    (Time, "%-H:%M", "21:45:00", "21:45"),
    (Time, "%S%.f", "09:05:03.25", "03.250"),
    (Time, "%S%.f", "21:45:00", "00"),
    (
        DateTime,
        "%Y-%m-%d %H:%M:%S",
        "2026-03-07T09:05:03.25+05:30",
        "2026-03-07 09:05:03",
    ),
    (
        DateTime,
        "%Y-%m-%d %H:%M:%S",
        "2026-12-31T21:45:00Z",
        "2026-12-31 21:45:00",
    ),
    (
        DateTime,
        "%Y-%m-%d %H:%M:%S %:z",
        "2026-03-07T09:05:03.25+05:30",
        "2026-03-07 09:05:03 +05:30",
    ),
    (
        DateTime,
        "%Y-%m-%d %H:%M:%S %:z",
        "2026-12-31T21:45:00Z",
        "2026-12-31 21:45:00 +00:00",
    ),
    (
        DateTime,
        "%Y-%m-%dT%H:%M:%S%z",
        "2026-03-07T09:05:03.25+05:30",
        "2026-03-07T09:05:03+0530",
    ),
    (
        DateTime,
        "%Y-%m-%dT%H:%M:%S%z",
        "2026-12-31T21:45:00Z",
        "2026-12-31T21:45:00+0000",
    ),
    (
        DateTime,
        "%+",
        "2026-03-07T09:05:03.25+05:30",
        "2026-03-07T09:05:03.250+05:30",
    ),
    (
        DateTime,
        "%+",
        "2026-12-31T21:45:00Z",
        "2026-12-31T21:45:00+00:00",
    ),
    (
        DateTime,
        "%c",
        "2026-03-07T09:05:03.25+05:30",
        "Sat Mar  7 09:05:03 2026",
    ),
    (
        DateTime,
        "%c",
        "2026-12-31T21:45:00Z",
        "Thu Dec 31 21:45:00 2026",
    ),
    (DateTime, "%s", "2026-03-07T09:05:03.25+05:30", "1772854503"),
    (DateTime, "%s", "2026-12-31T21:45:00Z", "1798753500"),
    (
        DateTime,
        "%d.%m.%Y %H:%M",
        "2026-03-07T09:05:03.25+05:30",
        "07.03.2026 09:05",
    ),
    (
        DateTime,
        "%d.%m.%Y %H:%M",
        "2026-12-31T21:45:00Z",
        "31.12.2026 21:45",
    ),
    (DateTime, "%Z", "2026-03-07T09:05:03.25+05:30", "+05:30"),
    (DateTime, "%Z", "2026-12-31T21:45:00Z", "+00:00"),
    (
        DateTime,
        "%::z",
        "2026-03-07T09:05:03.25+05:30",
        "+05:30:00",
    ),
    (DateTime, "%::z", "2026-12-31T21:45:00Z", "+00:00:00"),
    (
        DateTime,
        "%a, %d %b %Y %H:%M:%S %z",
        "2026-03-07T09:05:03.25+05:30",
        "Sat, 07 Mar 2026 09:05:03 +0530",
    ),
    (
        DateTime,
        "%a, %d %b %Y %H:%M:%S %z",
        "2026-12-31T21:45:00Z",
        "Thu, 31 Dec 2026 21:45:00 +0000",
    ),
];

/// (type, format, typed text, value parsed or `None`). `DateTime` edits start from a value at -08:00, the
/// offset kept when the text has none.
const PARSED: &[(VariantTy, &str, &str, Option<&str>)] = &[
    (Date, "%Y-%m-%d", "2026-03-07", Some("2026-03-07")),
    (Date, "%Y-%m-%d", "2026-3-7", Some("2026-03-07")),
    (Date, "%d.%m.%Y", "07.03.2026", Some("2026-03-07")),
    (Date, "%d.%m.%Y", "7.3.2026", Some("2026-03-07")),
    (Date, "%d.%m.%Y", "2026-03-07", Some("2026-03-07")),
    (Date, "%d.%m.%Y", "07.03.26", Some("0026-03-07")),
    (Date, "%d/%m/%y", "07/03/26", Some("2026-03-07")),
    (Date, "%d/%m/%y", "07/03/2026", None),
    (Date, "%e %b %Y", "7 Mar 2026", Some("2026-03-07")),
    (Date, "%e %b %Y", " 7 mar 2026", Some("2026-03-07")),
    (Date, "%e %b %Y", "7 March 2026", None),
    (
        Date,
        "%A, %B %d, %Y",
        "Saturday, March 07, 2026",
        Some("2026-03-07"),
    ),
    (Date, "%A, %B %d, %Y", "Sunday, March 07, 2026", None),
    (Date, "%F", "2026-03-07", Some("2026-03-07")),
    (Date, "%Y-%m-%d", "07.03.2026", None),
    (Date, "%Y-%m-%d", "2026-03-07 ", Some("2026-03-07")),
    (Date, "%Y-%m-%d", "x", None),
    (Date, "%d.%m.%Y", "07.03.2026x", None),
    (Date, "%Y %j", "2026 066", Some("2026-03-07")),
    (Date, "%m/%d", "03/07", None),
    (Date, "%d.%m.%Y", "07. 03. 2026", Some("2026-03-07")),
    (Time, "%H:%M:%S", "09:05:03", Some("09:05:03")),
    (Time, "%H:%M:%S", "09:05", Some("09:05:00")),
    (Time, "%H:%M:%S", "09:05:03.25", Some("09:05:03.250")),
    (Time, "%H:%M:%S", "9:5:3", Some("09:05:03")),
    (Time, "%I:%M %p", "09:05 PM", Some("21:05:00")),
    (Time, "%I:%M %p", "9:05 pm", Some("21:05:00")),
    (Time, "%I:%M %p", "21:05", Some("21:05:00")),
    (Time, "%H:%M", "21:05", Some("21:05:00")),
    (Time, "%H:%M", "21:05:07", Some("21:05:07")),
    (Time, "%H:%M:%S", "24:00:00", None),
    (Time, "%H:%M:%S", "23:59:60", Some("23:59:60")),
    (Time, "%H:%M:%S", "x", None),
    (Time, "%H.%M", "21.05", Some("21:05:00")),
    (Time, "%T", "21:05:07", Some("21:05:07")),
    (
        DateTime,
        "%Y-%m-%d %H:%M:%S",
        "2026-03-07 09:05:03",
        Some("2026-03-07T09:05:03-08:00"),
    ),
    (DateTime, "%Y-%m-%d %H:%M:%S", "2026-03-07 09:05", None),
    (
        DateTime,
        "%Y-%m-%d %H:%M:%S",
        "2026-03-07T09:05:03+01:00",
        Some("2026-03-07T09:05:03+01:00"),
    ),
    (
        DateTime,
        "%Y-%m-%d %H:%M:%S",
        "2026-03-07T09:05:03Z",
        Some("2026-03-07T09:05:03Z"),
    ),
    (
        DateTime,
        "%Y-%m-%d %H:%M:%S",
        "2026-03-07 09:05:03 +01:00",
        None,
    ),
    (
        DateTime,
        "%Y-%m-%d %H:%M:%S %:z",
        "2026-03-07 09:05:03 +01:00",
        Some("2026-03-07T09:05:03+01:00"),
    ),
    (
        DateTime,
        "%Y-%m-%d %H:%M:%S %:z",
        "2026-03-07 09:05:03",
        Some("2026-03-07T09:05:03-08:00"),
    ),
    (
        DateTime,
        "%Y-%m-%d %H:%M:%S %z",
        "2026-03-07 09:05:03 +0100",
        Some("2026-03-07T09:05:03+01:00"),
    ),
    (
        DateTime,
        "%d.%m.%Y %H:%M",
        "07.03.2026 09:05",
        Some("2026-03-07T09:05:00-08:00"),
    ),
    (DateTime, "%d.%m.%Y %H:%M", "07.03.2026", None),
    (
        DateTime,
        "%d.%m.%Y %H:%M",
        "2026-03-07 09:05:03",
        Some("2026-03-07T09:05:03-08:00"),
    ),
    (DateTime, "%s", "1772874303", Some("2026-03-07T09:05:03Z")),
    (DateTime, "%Y-%m-%d %H:%M:%S", "x", None),
    (DateTime, "%Y-%m-%d %H:%M:%S", "2026-03-07", None),
    (DateTime, "%Y-%m-%d %H:%M:%S", "2026-03-07 09:05:03.5", None),
    (
        DateTime,
        "%Y-%m-%dT%H:%M:%S%.f%:z",
        "2026-03-07T09:05:03.5+01:00",
        Some("2026-03-07T09:05:03.500+01:00"),
    ),
    (
        DateTime,
        "%c",
        "Sat Mar  7 09:05:03 2026",
        Some("2026-03-07T09:05:03-08:00"),
    ),
    (
        DateTime,
        "%Y-%m-%d %H:%M:%S",
        "Sat, 7 Mar 2026 09:05:03 +0100",
        None,
    ),
];

#[test]
fn formats_show_values() {
    for (ty, format, v, shown) in SHOWN {
        assert_eq!(
            with_format(ty, format).absolute(&value(ty, v)),
            *shown,
            "{format:?} {v:?}"
        );
    }
}

#[test]
fn editor_parses_formats() {
    for (ty, format, text, parsed) in PARSED {
        let like = match ty {
            VariantTy::Date => value(ty, "2000-01-01"),
            VariantTy::Time => value(ty, "00:00"),
            _ => value(ty, "2000-01-01T00:00:00-08:00"),
        };
        let got = with_format(ty, format)
            .parse(text, &like)
            .map(|v| v.to_string());
        assert_eq!(got.as_deref(), *parsed, "{format:?} {text:?}");
    }
}

#[test]
fn relative_days_on_date_times_use_the_value_offset() {
    let formats = CellFormats {
        relative_days: true,
        today: Some(match value(&Date, "2026-10-21") {
            Variant::Date(d) => d,
            _ => unreachable!("a Date parses to Variant::Date"),
        }),
        ..CellFormats::default()
    };
    // 23:30 at -08:00 is the 22nd in UTC; the day shown is the value's own.
    let late = value(&DateTime, "2026-10-21T23:30:00-08:00");
    assert_eq!(formats.display(&late), "today");
    assert_eq!(
        formats.display(&value(&DateTime, "2026-10-18T00:00:00Z")),
        "3 d ago"
    );
    assert_eq!(formats.absolute(&late), "2026-10-21 23:30:00");
    let parsed = formats.parse("in 2 d", &late).map(|v| v.to_string());
    assert_eq!(parsed.as_deref(), Some("2026-10-23T00:00:00-08:00"));
    let parsed = formats.parse("Yesterday", &value(&Date, "2000-01-01"));
    assert_eq!(parsed.map(|v| v.to_string()).as_deref(), Some("2026-10-20"));
    assert_eq!(formats.parse("in x d", &late), None);
}
