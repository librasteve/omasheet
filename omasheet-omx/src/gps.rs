// Copyright (c) 2026 Stephen Roe

//! A point on the Earth, as GeoArrow and GeoParquet hold one: longitude then
//! latitude in decimal degrees on WGS84, and an optional altitude in metres
//! and measure. The three point types, `GPS_PointXY`, `GPS_PointXYZ` and
//! `GPS_PointXYZM`, are the points of two, three and four parts.

/// A point of two, three or four parts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gps {
    pub lon: f64,
    pub lat: f64,
    pub alt: Option<f64>,
    pub m: Option<f64>,
}

impl Gps {
    /// The point of the longitude and latitude alone, if they are in range.
    pub fn xy(lon: f64, lat: f64) -> Option<Gps> {
        Gps::of(&[lon, lat])
    }

    /// The point of two to four parts, longitude first: `None` where a part
    /// is not finite, the longitude is past 180 or the latitude past 90.
    pub fn of(parts: &[f64]) -> Option<Gps> {
        if !(2..=4).contains(&parts.len()) || parts.iter().any(|p| !p.is_finite()) {
            return None;
        }
        (parts[0].abs() <= 180.0 && parts[1].abs() <= 90.0).then(|| Gps {
            lon: parts[0],
            lat: parts[1],
            alt: parts.get(2).copied(),
            m: parts.get(3).copied(),
        })
    }

    /// How many parts it has: 2, 3 or 4.
    pub fn dims(&self) -> usize {
        2 + usize::from(self.alt.is_some()) + usize::from(self.m.is_some())
    }

    /// The parts, longitude first.
    pub fn parts(&self) -> Vec<f64> {
        let mut out = vec![self.lon, self.lat];
        out.extend(self.alt);
        out.extend(self.m);
        out
    }

    /// As it is written in a cell, `-0.1278,51.5074`: the shortest text that
    /// reads back as the same floats, each with a point.
    pub fn text(&self) -> String {
        self.parts()
            .iter()
            .map(|p| plain(*p))
            .collect::<Vec<_>>()
            .join(",")
    }
}

/// A float as plain digits with a decimal point, never in e notation.
fn plain(x: f64) -> String {
    let t = format!("{x}");
    if t.contains('.') { t } else { format!("{t}.0") }
}

/// A float as it is written in a cell: digits, an optional sign and at most
/// one point, none of `e`, `NaN` or `inf`. Returns it and whether it had a
/// point.
fn number(p: &str) -> Option<(f64, bool)> {
    let p = p.trim();
    let digits = p.strip_prefix(['-', '+']).unwrap_or(p);
    let plain = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && digits.bytes().filter(|&b| b == b'.').count() <= 1
        && !digits.starts_with('.')
        && !digits.ends_with('.');
    plain.then(|| p.parse::<f64>().ok().map(|x| (x, digits.contains('.'))))?
}

/// A point as written, `-0.1278,51.5074`, with a third part for the altitude
/// and a fourth for the measure, a comma between them and space allowed round
/// them. Longitude is within 180 and latitude within 90.
pub fn parse(s: &str) -> Option<Gps> {
    let parts: Option<Vec<f64>> = s.split(',').map(|p| number(p).map(|n| n.0)).collect();
    Gps::of(&parts?)
}

/// As [`parse`], where the longitude and the latitude each have a decimal
/// point, so that `1,000` and `3,4` are not taken for points.
pub fn parse_inferred(s: &str) -> Option<Gps> {
    let mut it = s.split(',');
    let point = |p: Option<&str>| p.and_then(number).is_some_and(|n| n.1);
    (point(it.next()) && point(it.next())).then(|| parse(s))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_reads_in_two_to_four_parts() {
        assert_eq!(
            parse("-0.1278, 51.5074"),
            Some(Gps {
                lon: -0.1278,
                lat: 51.5074,
                alt: None,
                m: None
            })
        );
        assert_eq!(parse("1,2,3,4").map(|g| g.dims()), Some(4));
        assert_eq!(parse("1,2,3").map(|g| g.dims()), Some(3));
        assert_eq!(parse("1"), None);
        assert_eq!(parse("1,2,3,4,5"), None);
        assert_eq!(parse("0,91"), None);
        assert_eq!(parse("181,0"), None);
        assert_eq!(parse("0,0,NaN"), None);
    }

    #[test]
    fn only_a_decimal_point_makes_one_inferred() {
        assert!(parse_inferred("-0.1278,51.5074,35.2").is_some());
        assert!(parse_inferred("1,000").is_none());
        assert!(parse_inferred("3,4").is_none());
    }

    #[test]
    fn a_point_is_written_to_read_back_the_same() {
        let g = Gps::of(&[0.0, 51.5074, 35.0]).unwrap();
        assert_eq!(g.text(), "0.0,51.5074,35.0");
        assert_eq!(parse(&g.text()), Some(g));
    }
}
