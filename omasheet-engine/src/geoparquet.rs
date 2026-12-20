// Copyright (c) 2026 Stephen Roe

//! GeoParquet points: a point column as Well-Known Binary with the file's
//! `geo` metadata, which is how Parquet files of other tools hold one, and
//! the struct of floats, `x`, `y` and where it has them `z` and `m`, that
//! omasheet holds it as (GeoArrow's native point, [`crate::dtype::gps_dtype`]).
//!
//! Only points are read: any other geometry is left to the caller to say.
//! The bytes are read by the `wkb` crate, in either byte order and with the
//! empty point, which Well-Known Binary writes as NaNs.

use crate::dtype::gps_dims;
use geo_traits::{CoordTrait, Dimensions, GeometryTrait, GeometryType, PointTrait};
use omasheet_omx::Gps;
use polars::prelude::*;
use std::path::Path;

/// What a Well-Known Binary value holds, when it holds a point.
#[derive(Debug, PartialEq)]
pub enum WkbPoint {
    /// A point of two, three or four parts.
    Point(Gps),
    /// `POINT EMPTY`: no point at all.
    Empty,
}

/// A point as Well-Known Binary, little-endian, the way GeoParquet holds
/// one: `Point`, `Point Z` or `Point ZM` by its parts.
pub fn point_wkb(g: &Gps) -> Vec<u8> {
    let kind: u32 = match g.dims() {
        2 => 1,
        3 => 1001,
        _ => 3001,
    };
    let mut out = vec![1u8];
    out.extend(kind.to_le_bytes());
    for part in g.parts() {
        out.extend(part.to_le_bytes());
    }
    out
}

/// The point that Well-Known Binary holds: `None` for what is not a point of
/// two, three or four parts (a measure alone, `Point M`, included) or is not
/// in range.
pub fn wkb_point(bytes: &[u8]) -> Option<WkbPoint> {
    let geometry = wkb::reader::read_wkb(bytes).ok()?;
    let GeometryType::Point(point) = geometry.as_type() else {
        return None;
    };
    let dims = match point.dim() {
        Dimensions::Xy => 2,
        Dimensions::Xyz => 3,
        Dimensions::Xyzm => 4,
        _ => return None,
    };
    let Some(coord) = point.coord() else {
        return Some(WkbPoint::Empty);
    };
    let parts: Vec<f64> = (0..dims).map(|i| coord.nth_or_panic(i)).collect();
    // A point of NaNs is how some writers say empty.
    if parts.iter().all(|v| v.is_nan()) {
        return Some(WkbPoint::Empty);
    }
    Gps::of(&parts).map(WkbPoint::Point)
}

/// How GeoParquet holds a column of points of so many parts: natively, as
/// the struct of floats Polars and GeoArrow have, except with a measure,
/// which GeoParquet 1.1 takes only as Well-Known Binary.
pub fn encoding(dims: usize) -> &'static str {
    if dims < 4 { "point" } else { "WKB" }
}

/// The `geo` metadata of a GeoParquet file whose geometry columns are the
/// point columns named, each with its number of parts: the first is the
/// primary geometry. The CRS is left out, which GeoParquet takes as
/// OGC:CRS84, longitude then latitude on WGS84.
pub fn geo_metadata(columns: &[(String, usize)]) -> Option<String> {
    let (primary, _) = columns.first()?;
    let mut map = serde_json::Map::new();
    for (name, dims) in columns {
        let kind = match dims {
            2 => "Point",
            3 => "Point Z",
            _ => "Point ZM",
        };
        map.insert(
            name.clone(),
            serde_json::json!({"encoding": encoding(*dims), "geometry_types": [kind]}),
        );
    }
    Some(
        serde_json::json!({"version": "1.1.0", "primary_column": primary, "columns": map})
            .to_string(),
    )
}

/// The geometry columns a `geo` metadata value names, each with its encoding
/// and, where it names one geometry type that is a point, its number of
/// parts.
pub fn geo_columns(json: &str) -> Vec<(String, String, Option<usize>)> {
    let Ok(serde_json::Value::Object(root)) = serde_json::from_str::<serde_json::Value>(json)
    else {
        return Vec::new();
    };
    let Some(serde_json::Value::Object(columns)) = root.get("columns") else {
        return Vec::new();
    };
    columns
        .iter()
        .map(|(name, meta)| {
            let encoding = meta["encoding"].as_str().unwrap_or("").to_string();
            let types = meta["geometry_types"].as_array();
            let dims = types
                .filter(|t| t.len() == 1)
                .and_then(|t| t[0].as_str())
                .and_then(|t| match t {
                    "Point" => Some(2),
                    "Point Z" => Some(3),
                    "Point ZM" => Some(4),
                    _ => None,
                });
            (name.clone(), encoding, dims)
        })
        .collect()
}

/// The columns of the file at `path` that GeoParquet's `geo` metadata names
/// as Well-Known Binary points, each with its number of parts. Where the
/// metadata names no one geometry type, as the writers of some tools do, the
/// first rows say.
pub fn geo_points(path: &Path) -> Vec<(String, usize)> {
    let Ok(file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let mut reader = ParquetReader::new(file);
    let Ok(meta) = reader.get_metadata() else {
        return Vec::new();
    };
    let named = meta
        .key_value_metadata
        .iter()
        .flatten()
        .find(|kv| kv.key == "geo")
        .and_then(|kv| kv.value.clone())
        .map(|v| geo_columns(&v))
        .unwrap_or_default();
    named
        .into_iter()
        .filter(|(_, encoding, _)| encoding == "WKB")
        .filter_map(|(name, _, dims)| {
            let dims = dims.or_else(|| sniffed_dims(path, &name))?;
            Some((name, dims))
        })
        .collect()
}

/// The number of parts of the points in the first rows of a Well-Known Binary
/// column, or `None` where they are not all points of one kind.
fn sniffed_dims(path: &Path, name: &str) -> Option<usize> {
    let frame = ParquetReader::new(std::fs::File::open(path).ok()?)
        .with_columns(Some(vec![name.to_string()]))
        .with_slice(Some((0, 256)))
        .finish()
        .ok()?;
    let points = points_from_wkb(frame.column(name).ok()?.as_materialized_series())?;
    gps_dims(points.dtype())
}

/// A column of Well-Known Binary points as the struct of floats a point is
/// held as in [`crate::dtype::gps_dtype`], of the most parts any point of it has, or `None`
/// where it is not binary or holds what is not a point.
pub fn points_from_wkb(column: &Series) -> Option<Series> {
    // An Arrow extension type, as `geoarrow.wkb`, is read for its storage.
    let binary = column.to_storage().binary().ok()?;
    let points: Vec<Option<Gps>> = binary
        .iter()
        .map(|b| match b.map(wkb_point) {
            None | Some(Some(WkbPoint::Empty)) => Some(None),
            Some(Some(WkbPoint::Point(g))) => Some(Some(g)),
            Some(None) => None,
        })
        .collect::<Option<_>>()?;
    let dims = points.iter().flatten().map(|g| g.dims()).max().unwrap_or(2);
    // A column has one type: its points all have the same parts.
    if points.iter().flatten().any(|g| g.dims() != dims) {
        return None;
    }
    let part = |i: usize, name: &str| {
        let v: Vec<Option<f64>> = points.iter().map(|g| g.map(|g| g.parts()[i])).collect();
        Series::new(name.into(), v)
    };
    let parts: Vec<Series> = ["x", "y", "z", "m"]
        .iter()
        .take(dims)
        .enumerate()
        .map(|(i, n)| part(i, n))
        .collect();
    StructChunked::from_series(column.name().clone(), column.len(), parts.iter())
        .ok()
        .map(|s| s.into_series())
}

/// The Well-Known Binary of a column of points held as in [`crate::dtype::gps_dtype`].
pub fn points_to_wkb(column: &Series) -> Option<Series> {
    gps_dims(column.dtype())?;
    let strukt = column.struct_().ok()?;
    let fields = strukt.fields_as_series();
    let parts: Vec<Vec<Option<f64>>> = fields
        .iter()
        .map(|f| f.f64().ok().map(|c| c.iter().collect::<Vec<_>>()))
        .collect::<Option<_>>()?;
    let rows: Vec<Option<Vec<u8>>> = (0..column.len())
        .map(|i| {
            let row: Option<Vec<f64>> = parts.iter().map(|p| p[i]).collect();
            row.and_then(|r: Vec<f64>| Gps::of(&r))
                .map(|g| point_wkb(&g))
        })
        .collect();
    let ca: BinaryChunked = rows
        .iter()
        .map(|r| r.as_deref())
        .collect_ca(column.name().clone());
    Some(ca.into_series())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_is_written_and_read_back_at_each_width() {
        for parts in [
            vec![-0.1278, 51.5074],
            vec![1.0, 2.0, 3.5],
            vec![1.0, 2.0, 3.5, 9.0],
        ] {
            let g = Gps::of(&parts).unwrap();
            assert_eq!(wkb_point(&point_wkb(&g)), Some(WkbPoint::Point(g)));
        }
    }

    #[test]
    fn either_byte_order_and_the_empty_point_are_read() {
        let mut big = vec![0u8, 0, 0, 0, 1];
        big.extend(2.3522f64.to_be_bytes());
        big.extend(48.8566f64.to_be_bytes());
        assert_eq!(
            wkb_point(&big),
            Some(WkbPoint::Point(Gps::of(&[2.3522, 48.8566]).unwrap()))
        );
        let mut empty = vec![1u8, 1, 0, 0, 0];
        empty.extend(f64::NAN.to_le_bytes());
        empty.extend(f64::NAN.to_le_bytes());
        assert_eq!(wkb_point(&empty), Some(WkbPoint::Empty));
    }

    #[test]
    fn what_is_not_a_point_is_refused() {
        // A line string, a measure alone, an out-of-range point, and bytes.
        let mut line = vec![1u8, 2, 0, 0, 0, 0, 0, 0, 0];
        line.truncate(9);
        assert_eq!(wkb_point(&line), None);
        let mut m = vec![1u8];
        m.extend(2001u32.to_le_bytes());
        for v in [1.0f64, 2.0, 3.0] {
            m.extend(v.to_le_bytes());
        }
        assert_eq!(wkb_point(&m), None);
        let mut far = vec![1u8, 1, 0, 0, 0];
        far.extend(200.0f64.to_le_bytes());
        far.extend(0.0f64.to_le_bytes());
        assert_eq!(wkb_point(&far), None);
        assert_eq!(wkb_point(b"nope"), None);
    }

    #[test]
    fn the_geo_metadata_names_the_point_columns() {
        let json = geo_metadata(&[("A".into(), 2), ("B".into(), 4)]).unwrap();
        assert_eq!(
            geo_columns(&json),
            [
                ("A".to_string(), "point".to_string(), Some(2)),
                ("B".to_string(), "WKB".to_string(), Some(4))
            ]
        );
    }
}
