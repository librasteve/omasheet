// Copyright (c) 2026 Stephen Roe

//! A length of time as a count of **microseconds**, the unit Polars holds a
//! `Duration("us")` in, written and shown as ISO 8601: `PT30M`, `PT1H30M`,
//! `P1DT6H`, `PT0.5S`, `P2W`, and `-PT30M` for a negative one (D22).
//!
//! Only the units of a fixed length are read: weeks, days, hours, minutes
//! and seconds. A year and a month are not a fixed count of microseconds, so
//! `P1Y` and `P1M` are refused rather than guessed at.

use crate::date::{DAY_MICROS, MICROS};

/// Why some text is not a duration.
#[derive(Debug, PartialEq)]
pub enum NotDuration {
    /// It is not shaped as one, and may be a name: `P1` or `Price`.
    Shape,
    /// It is one, but says why it cannot be held.
    Says(String),
}

/// Whether a length of time of `micros` microseconds has a part finer than
/// one, beyond what floating point puts there: `54ps` and `1.5e-6s` do, and
/// `0.1s` does not. Such a time is held as a quantity of seconds.
pub fn finer_than_micro(micros: f64) -> bool {
    (micros - micros.round()).abs() > micros.abs() * 8.0 * f64::EPSILON
}

/// The duration written as `text`, which starts with `P`.
pub fn parse(text: &str) -> Result<i64, NotDuration> {
    let b = text.as_bytes();
    if b.first() != Some(&b'P') {
        return Err(NotDuration::Shape);
    }
    // Each unit's letter, its length, and whether it is one of the time part
    // after the `T`. They are written in this order, each at most once.
    const UNITS: [(u8, i64, bool); 5] = [
        (b'W', 7 * DAY_MICROS, false),
        (b'D', DAY_MICROS, false),
        (b'H', 3_600 * MICROS, true),
        (b'M', 60 * MICROS, true),
        (b'S', MICROS, true),
    ];
    let mut i = 1;
    let mut timed = false;
    let mut next = 0;
    let mut total: i64 = 0;
    let mut parts = 0;
    let mut calendar = false;
    while i < b.len() {
        if b[i] == b'T' && !timed {
            timed = true;
            i += 1;
            if !b.get(i).is_some_and(u8::is_ascii_digit) {
                return Err(NotDuration::Shape);
            }
            continue;
        }
        let start = i;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if i == start {
            return Err(NotDuration::Shape);
        }
        let whole = &text[start..i];
        let mut frac = "";
        if b.get(i) == Some(&b'.') {
            let at = i + 1;
            i = at;
            while b.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
            if i == at {
                return Err(NotDuration::Shape);
            }
            frac = &text[at..i];
        }
        let Some(&letter) = b.get(i) else {
            return Err(NotDuration::Shape);
        };
        i += 1;
        if letter == b'Y' || (letter == b'M' && !timed) {
            calendar = true;
            parts += 1;
            continue;
        }
        let Some(k) = UNITS[next..]
            .iter()
            .position(|(l, _, t)| *l == letter && *t == timed)
        else {
            return Err(NotDuration::Shape);
        };
        let (_, unit, _) = UNITS[next + k];
        next += k + 1;
        parts += 1;
        if !frac.is_empty() && letter != b'S' {
            return Err(NotDuration::Says(format!(
                "only the seconds of a duration take a fraction, so `{whole}.{frac}{}` cannot be held",
                letter as char
            )));
        }
        if frac.len() > 6 {
            return Err(NotDuration::Says(format!(
                "a duration holds 6 digits of a second, so `.{frac}` is more of one than it can keep"
            )));
        }
        let micros = if frac.is_empty() {
            0
        } else {
            frac.parse::<i64>().unwrap() * 10i64.pow(6 - frac.len() as u32)
        };
        let part = whole
            .parse::<i64>()
            .ok()
            .and_then(|n| n.checked_mul(unit))
            .and_then(|n| n.checked_add(micros))
            .and_then(|n| total.checked_add(n));
        match part {
            Some(t) => total = t,
            None => {
                return Err(NotDuration::Says(format!(
                    "`{text}` is too long a duration"
                )));
            }
        }
    }
    if parts == 0 {
        return Err(NotDuration::Shape);
    }
    if calendar {
        return Err(NotDuration::Says(format!(
            "`{text}` has a year or a month in it, and a duration holds no calendar units"
        )));
    }
    Ok(total)
}

/// `micros` as ISO 8601, in days and the time after them: `P365D`,
/// `-PT1H30M`, `PT0.5S`, and `PT0S` for none. It reads back as the same
/// duration.
pub fn format(micros: i64) -> String {
    let sign = if micros < 0 { "-" } else { "" };
    let n = micros.unsigned_abs();
    let day = DAY_MICROS as u64;
    let (days, rest) = (n / day, n % day);
    let mut out = format!("{sign}P");
    if days > 0 {
        out += &format!("{days}D");
    }
    if rest > 0 || days == 0 {
        let second = MICROS as u64;
        let (h, m) = (rest / (3_600 * second), rest / (60 * second) % 60);
        let (s, frac) = (rest / second % 60, rest % second);
        out.push('T');
        if h > 0 {
            out += &format!("{h}H");
        }
        if m > 0 {
            out += &format!("{m}M");
        }
        if frac > 0 {
            let digits = format!("{frac:06}");
            out += &format!("{s}.{}S", digits.trim_end_matches('0'));
        } else if s > 0 || rest == 0 {
            out += &format!("{s}S");
        }
    }
    out
}

/// `micros` as signed hours, minutes and seconds: `+01:30:00`, `-0:00:30.5`
/// is written `-00:00:30.5`. The hours are not capped at 24, `+128:04:15`.
/// It reads back as the same duration, by [`parse_clock`].
pub fn format_clock(micros: i64) -> String {
    let sign = if micros < 0 { '-' } else { '+' };
    let n = micros.unsigned_abs();
    let second = MICROS as u64;
    let (h, m, s, frac) = (
        n / (3_600 * second),
        n / (60 * second) % 60,
        n / second % 60,
        n % second,
    );
    let mut out = format!("{sign}{h:02}:{m:02}:{s:02}");
    if frac > 0 {
        out += &format!(".{}", format!("{frac:06}").trim_end_matches('0'));
    }
    out
}

/// A conversion of a duration pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Conv {
    Hours,
    Minutes,
    Seconds,
    /// `%.f`, a fraction of a second in as many digits as it needs, or
    /// `%.3f`, in that many: the digits and their point.
    Fraction(Option<u32>),
}

/// The most places of a second a duration holds, to the microsecond.
const MOST_PLACES: u32 = 6;

/// The conversions of `pattern` in order, where it is a duration format:
/// at least one of `%H`, `%M` and `%S`, each at most once, and a fraction,
/// `%.f` or `%.3f`, at most once and only with `%S`.
fn conversions(pattern: &str) -> Option<Vec<Conv>> {
    let mut found = Vec::new();
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            continue;
        }
        let conv = match chars.next()? {
            '%' => continue,
            'H' => Conv::Hours,
            'M' => Conv::Minutes,
            'S' => Conv::Seconds,
            '.' => {
                let mut digits = String::new();
                while let Some(d) = chars.next_if(char::is_ascii_digit) {
                    digits.push(d);
                }
                if chars.next()? != 'f' {
                    return None;
                }
                Conv::Fraction(match digits.parse::<u32>() {
                    _ if digits.is_empty() => None,
                    Ok(n) if (1..=MOST_PLACES).contains(&n) => Some(n),
                    _ => return None,
                })
            }
            _ => return None,
        };
        let same = |c: &Conv| std::mem::discriminant(c) == std::mem::discriminant(&conv);
        if found.iter().any(same) {
            return None;
        }
        found.push(conv);
    }
    let has = |c: Conv| found.contains(&c);
    let fraction = found.iter().any(|c| matches!(c, Conv::Fraction(_)));
    (has(Conv::Hours) || has(Conv::Minutes) || has(Conv::Seconds))
        .then_some(())
        .filter(|_| !fraction || has(Conv::Seconds))
        .map(|_| found)
}

/// Whether `pattern` is a duration format of `%H`, `%M` and `%S`, with
/// perhaps `%.f` or `%.3f` for a fraction of a second.
pub fn is_pattern(pattern: &str) -> bool {
    conversions(pattern).is_some()
}

/// `micros` by a pattern of `%H`, `%M` and `%S`, with its sign before it.
/// Each is what is left after the larger ones the pattern has, so the
/// largest is not capped: 90 minutes by `%M:%S` is `+90:00`. The duration is
/// rounded to the smallest part shown, so `%H:%M:%S` is whole seconds, and a
/// fraction of a second is shown only by `%.f` (as many digits as it needs,
/// none for a whole second) or `%.3f` (three): `%H:%M:%S%.3f`.
pub fn format_pattern(micros: i64, pattern: &str) -> String {
    let found = conversions(pattern).unwrap_or_default();
    let second = MICROS as u64;
    let places = found.iter().find_map(|c| match c {
        Conv::Fraction(p) => Some(*p),
        _ => None,
    });
    // What the last digit shown is worth, in microseconds.
    let step = match places {
        Some(None) => 1,
        Some(Some(p)) => 10u64.pow(MOST_PLACES - p),
        None if found.contains(&Conv::Seconds) => second,
        None if found.contains(&Conv::Minutes) => 60 * second,
        None => 3_600 * second,
    };
    let n = micros.unsigned_abs();
    let n = (n / step + u64::from(n % step >= step.div_ceil(2))) * step;
    let mut rest = n / second;
    let mut values = [0; 3];
    for (k, (c, size)) in [(Conv::Hours, 3_600), (Conv::Minutes, 60), (Conv::Seconds, 1)]
        .into_iter()
        .enumerate()
    {
        if found.contains(&c) {
            values[k] = rest / size;
            rest %= size;
        }
    }
    let frac = n % second;
    let mut out = String::from(if micros < 0 && n > 0 { "-" } else { "+" });
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('H') => out += &format!("{:02}", values[0]),
            Some('M') => out += &format!("{:02}", values[1]),
            Some('S') => out += &format!("{:02}", values[2]),
            Some('.') => {
                while chars.next_if(char::is_ascii_digit).is_some() {}
                chars.next();
                let digits = format!("{frac:06}");
                match places.flatten() {
                    Some(p) => out += &format!(".{}", &digits[..p as usize]),
                    None if frac > 0 => out += &format!(".{}", digits.trim_end_matches('0')),
                    None => {}
                }
            }
            other => out.extend(other),
        }
    }
    out
}

/// `micros` as a count of seconds with its unit: `30s`, `-1.5s`.
pub fn format_seconds(micros: i64) -> String {
    let n = micros.unsigned_abs();
    let second = MICROS as u64;
    let sign = if micros < 0 { "-" } else { "" };
    let (whole, frac) = (n / second, n % second);
    if frac > 0 {
        format!(
            "{sign}{whole}.{}s",
            format!("{frac:06}").trim_end_matches('0')
        )
    } else {
        format!("{sign}{whole}s")
    }
}

/// The forms of duration written in `text`, a cell or a formula, as the
/// `KIND_*` bits of [`crate::colfmt`]: a signed clock `+17:04`, a quantity of
/// time `10s`, ISO `PT17H4M`. Nothing for text that holds none.
pub fn kinds(text: &str) -> u8 {
    use crate::colfmt::{KIND_CLOCK, KIND_ISO, KIND_SECONDS};
    use regex::Regex;
    use std::sync::OnceLock;
    static RES: OnceLock<[Regex; 3]> = OnceLock::new();
    let [clock, seconds, iso] = RES.get_or_init(|| {
        [
            Regex::new(r"(?:^|[^\w:.])[+-]\d+:\d\d(?::\d\d(?:\.\d+)?)?(?:[^\d:.]|$)").unwrap(),
            Regex::new(r"(?:^|[^\w.])\d+(?:\.\d+)?(?:us|ms|s|min|h|d|wk)(?:[^\w]|$)").unwrap(),
            Regex::new(r"(?:^|[^\w])-?P(?:\d+[WD]|T\d)").unwrap(),
        ]
    });
    let mut out = 0;
    if clock.is_match(text) {
        out |= KIND_CLOCK;
    }
    if seconds.is_match(text) {
        out |= KIND_SECONDS;
    }
    if iso.is_match(text) {
        out |= KIND_ISO;
    }
    out
}

/// The duration written as `text` in the signed colon form, `+11:30`,
/// `-0:00:30.5` or `+128:04:15`: a `+` or `-`, hours, minutes below 60, and
/// perhaps seconds below 60 with a fraction. Without the seconds it is hours
/// and minutes. `NotDuration::Shape` if `text` is not shaped as one.
pub fn parse_clock(text: &str) -> Result<i64, NotDuration> {
    let (neg, rest) = match text.as_bytes().first() {
        Some(b'+') => (false, &text[1..]),
        Some(b'-') => (true, &text[1..]),
        _ => return Err(NotDuration::Shape),
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let mut parts = rest.split(':');
    let (Some(h), Some(m)) = (parts.next(), parts.next()) else {
        return Err(NotDuration::Shape);
    };
    let sec = parts.next();
    if parts.next().is_some() || !digits(h) || !digits(m) || m.len() != 2 {
        return Err(NotDuration::Shape);
    }
    let (whole, frac) = match sec {
        None => ("0", ""),
        Some(s) => match s.split_once('.') {
            Some((w, f)) => (w, f),
            None => (s, ""),
        },
    };
    if !digits(whole)
        || (sec.is_some() && whole.len() != 2)
        || (sec.is_some_and(|s| s.contains('.')) && !digits(frac))
    {
        return Err(NotDuration::Shape);
    }
    let says = |m: &str| Err(NotDuration::Says(m.to_string()));
    let (Ok(h), Ok(m), Ok(s)) = (h.parse::<i64>(), m.parse::<i64>(), whole.parse::<i64>()) else {
        return says("the duration is out of range");
    };
    if m >= 60 {
        return says("minutes are below 60");
    }
    if s >= 60 {
        return says("seconds are below 60");
    }
    if frac.len() > 6 {
        return says("a duration is held to the microsecond");
    }
    let micros_frac: i64 = if frac.is_empty() {
        0
    } else {
        format!("{frac:0<6}").parse().unwrap_or(0)
    };
    let total = h
        .checked_mul(3_600)
        .and_then(|x| x.checked_add(m * 60 + s))
        .and_then(|x| x.checked_mul(MICROS))
        .and_then(|x| x.checked_add(micros_frac));
    match total {
        Some(t) => Ok(if neg { -t } else { t }),
        None => says("the duration is out of range"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3_600 * MICROS;

    #[test]
    fn the_signed_colon_form_reads_and_shows() {
        assert_eq!(parse_clock("+11:30"), Ok(11 * HOUR + 30 * 60 * MICROS));
        assert_eq!(parse_clock("-0:00:30.5"), Ok(-(30 * MICROS + MICROS / 2)));
        assert_eq!(
            parse_clock("+128:04:15"),
            Ok(128 * HOUR + 4 * 60 * MICROS + 15 * MICROS)
        );
        assert_eq!(parse_clock("11:30"), Err(NotDuration::Shape));
        assert!(matches!(parse_clock("+11:75"), Err(NotDuration::Says(_))));
        assert_eq!(
            format_clock(128 * HOUR + 4 * 60 * MICROS + 15 * MICROS),
            "+128:04:15"
        );
        assert_eq!(format_clock(-(30 * MICROS + MICROS / 2)), "-00:00:30.5");
        for t in [0, 5400 * MICROS, -HOUR, 1] {
            assert_eq!(parse_clock(&format_clock(t)), Ok(t));
        }
    }

    #[test]
    fn any_of_hours_minutes_and_seconds_is_a_pattern() {
        let t = 25 * HOUR + 30 * 60 * MICROS + 5 * MICROS + MICROS / 2;
        for (pattern, shown) in [
            ("%H", "+25"),
            ("%M", "+1530"),
            ("%S", "+91806"),
            ("%S%.f", "+91805.5"),
            ("%H:%M", "+25:30"),
            ("%M:%S", "+1530:06"),
            ("%M:%S%.f", "+1530:05.5"),
            ("%M:%S%.3f", "+1530:05.500"),
            ("%H%M%S", "+253006"),
            ("%H:%S", "+25:1806"),
            ("%Hh %Mm", "+25h 30m"),
        ] {
            assert_eq!(format_pattern(t, pattern), shown, "{pattern}");
        }
        assert_eq!(format_pattern(-90 * 60 * MICROS, "%M"), "-90");
        // Rounded to the smallest part shown, which carries into the next.
        assert_eq!(format_pattern(59 * 60 * MICROS + 59_600_000, "%H:%M:%S"), "+01:00:00");
        assert_eq!(format_pattern(29 * 60 * MICROS + 40 * MICROS, "%H:%M"), "+00:30");
        assert_eq!(format_pattern(-20 * MICROS, "%H:%M"), "+00:00");
        assert_eq!(format_pattern(5 * MICROS, "%S%.f"), "+05");
        assert_eq!(format_pattern(1_234_567, "%S%.2f"), "+01.23");
        for bad in ["", "H", "%d", "%H:%H", "%H %", "%%", "%H%.f", "%S%.7f", "%S%.0f", "%S%.f%.f", "%S%.3"] {
            assert!(!is_pattern(bad), "{bad}");
        }
    }

    #[test]
    fn reads_the_fixed_units() {
        assert_eq!(parse("PT30M"), Ok(30 * 60 * MICROS));
        assert_eq!(parse("PT1H30M"), Ok(HOUR * 3 / 2));
        assert_eq!(parse("P1DT6H"), Ok(DAY_MICROS + 6 * HOUR));
        assert_eq!(parse("PT0.5S"), Ok(MICROS / 2));
        assert_eq!(parse("P2W"), Ok(14 * DAY_MICROS));
        assert_eq!(parse("PT0S"), Ok(0));
    }

    #[test]
    fn a_name_is_not_a_duration() {
        for name in [
            "P", "PT", "P1", "Price", "PT1", "P1H", "PT1D", "P1D1W", "PT1M1H",
        ] {
            assert_eq!(parse(name), Err(NotDuration::Shape), "{name}");
        }
    }

    #[test]
    fn a_calendar_unit_is_refused() {
        for text in ["P1Y", "P1M", "P1Y2DT3H"] {
            assert!(matches!(parse(text), Err(NotDuration::Says(_))), "{text}");
        }
        assert!(matches!(parse("PT1.5H"), Err(NotDuration::Says(_))));
        assert!(matches!(parse("PT0.0000001S"), Err(NotDuration::Says(_))));
    }

    #[test]
    fn shown_as_it_is_written() {
        assert_eq!(format(365 * DAY_MICROS), "P365D");
        assert_eq!(format(-HOUR * 3 / 2), "-PT1H30M");
        assert_eq!(format(DAY_MICROS + 6 * HOUR), "P1DT6H");
        assert_eq!(format(MICROS / 2), "PT0.5S");
        assert_eq!(format(0), "PT0S");
        assert_eq!(format(61 * MICROS + 1), "PT1M1.000001S");
        for text in ["PT30M", "P1DT6H", "PT0.5S", "P14D", "PT1H0.25S"] {
            assert_eq!(format(parse(text).unwrap()), text);
        }
    }
}
