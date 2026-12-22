// Copyright (c) 2026 Stephen Roe

//! Contours of a value at GPS points: `xs` their longitudes, `ys` their
//! latitudes and the first series their values. The points are joined into
//! triangles (Delaunay) and the value is taken as linear across each, so the
//! lines go through what was measured and nothing outside it is made up.

use super::*;
use delaunator::{Point, triangulate};

/// The kilometres in a degree of latitude.
const KM: f64 = 111.195;

#[derive(Clone, Copy)]
struct Vertex {
    x: f64,
    y: f64,
    v: f64,
}

/// Where the value is `level` on the way from `a` to `b`.
fn cross(a: Vertex, b: Vertex, level: f64) -> Vertex {
    let t = (level - a.v) / (b.v - a.v);
    Vertex {
        x: a.x + t * (b.x - a.x),
        y: a.y + t * (b.y - a.y),
        v: level,
    }
}

/// The part of a polygon on one side of `level`.
fn clip(poly: &[Vertex], level: f64, above: bool) -> Vec<Vertex> {
    let inside = |p: Vertex| if above { p.v >= level } else { p.v <= level };
    let mut out = Vec::new();
    for (i, &a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        if inside(a) {
            out.push(a);
        }
        if inside(a) != inside(b) {
            out.push(cross(a, b, level));
        }
    }
    out
}

/// Natural Earth's coastlines at 1:10m (public domain), thinned to about a
/// kilometre. Each line is its count of points, its first as two `i32` and
/// the steps to the rest as two `i16`, all in thousandths of a degree,
/// longitude first and little-endian.
const COAST: &[u8] = include_bytes!("coastline.bin");

/// The parts of the coastlines inside `frame` (left, top, right, bottom), as
/// the path of an SVG. They are cut here, since not every viewer clips.
fn coast(frame: [f64; 4], at: impl Fn(f64, f64) -> (f64, f64)) -> String {
    let mut d = String::new();
    let mut rest = COAST;
    let take = |rest: &mut &[u8], n: usize| {
        let (head, tail) = rest.split_at(n);
        *rest = tail;
        let mut b = [0; 4];
        b[..n].copy_from_slice(head);
        // The sign of the top byte taken is kept.
        i32::from_le_bytes(b) << (8 * (4 - n)) >> (8 * (4 - n))
    };
    while !rest.is_empty() {
        let n = take(&mut rest, 4);
        let (mut lon, mut lat) = (take(&mut rest, 4), take(&mut rest, 4));
        let mut from = at(f64::from(lon) / 1000.0, f64::from(lat) / 1000.0);
        // Where the path stands, so that a line that goes on is not restarted.
        let mut pen = None;
        for _ in 1..n {
            lon += take(&mut rest, 2);
            lat += take(&mut rest, 2);
            let to = at(f64::from(lon) / 1000.0, f64::from(lat) / 1000.0);
            if let Some((a, b)) = within(frame, from, to) {
                if pen != Some(a) {
                    let _ = write!(d, "M{:.1} {:.1}", a.0, a.1);
                }
                let _ = write!(d, "L{:.1} {:.1}", b.0, b.1);
                pen = Some(b);
            }
            from = to;
        }
    }
    d
}

/// The part of a polygon inside `frame` (left, top, right, bottom): the
/// parts that are not are cut here, since not every viewer clips.
fn cut(poly: &[(f64, f64)], [left, top, right, bottom]: [f64; 4]) -> Vec<(f64, f64)> {
    let mut out = poly.to_vec();
    for edge in 0..4 {
        let input = std::mem::take(&mut out);
        let inside = |p: (f64, f64)| match edge {
            0 => p.0 >= left,
            1 => p.0 <= right,
            2 => p.1 >= top,
            _ => p.1 <= bottom,
        };
        let meet = |a: (f64, f64), b: (f64, f64)| match edge {
            0 | 1 => {
                let x = if edge == 0 { left } else { right };
                (x, a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0))
            }
            _ => {
                let y = if edge == 2 { top } else { bottom };
                (a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1), y)
            }
        };
        for (i, &a) in input.iter().enumerate() {
            let b = input[(i + 1) % input.len()];
            if inside(a) {
                out.push(a);
            }
            if inside(a) != inside(b) {
                out.push(meet(a, b));
            }
        }
    }
    out
}

/// The part of the segment from `a` to `b` inside `frame`, if any.
fn within(
    [left, top, right, bottom]: [f64; 4],
    a: (f64, f64),
    b: (f64, f64),
) -> Option<((f64, f64), (f64, f64))> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut from, mut to) = (0f64, 1f64);
    for (step, room) in [
        (-dx, a.0 - left),
        (dx, right - a.0),
        (-dy, a.1 - top),
        (dy, bottom - a.1),
    ] {
        if step == 0.0 {
            if room < 0.0 {
                return None;
            }
        } else if step < 0.0 {
            from = from.max(room / step);
        } else {
            to = to.min(room / step);
        }
    }
    let point = |t: f64| (a.0 + t * dx, a.1 + t * dy);
    (from <= to).then(|| (point(from), point(to)))
}

/// Degrees along an axis, with the side of the world.
fn degrees(v: f64, step: f64, sides: [&str; 2]) -> String {
    let side = if v.abs() < step / 1e6 {
        ""
    } else if v > 0.0 {
        sides[0]
    } else {
        sides[1]
    };
    format!("{}°{side}", tick_text(v.abs(), step))
}

/// The room round the frame of a contour plot, to the left, right and below.
const LEFT: f64 = 58.0;
const RIGHT: f64 = 74.0;
const BOTTOM: f64 = 26.0;

/// The top of its frame, below a title if there is one.
fn above(titled: bool) -> f64 {
    if titled { 38.0 } else { 14.0 }
}

/// The middle of the frame of a contour plot `width` by `height`, in its
/// pixels, for a zoom about a point of it.
pub fn middle(width: f64, height: f64, titled: bool) -> (f64, f64) {
    let top = above(titled);
    (
        LEFT + (width - LEFT - RIGHT) / 2.0,
        top + (height - top - BOTTOM) / 2.0,
    )
}

pub(super) fn draw(
    spec: &Spec,
    table: &Table,
    text: &mut String,
    hits: &mut Vec<Hit>,
) -> Result<(), String> {
    let (Some(lons), Some(lats), Some(series)) = (&table.xs, &table.ys, table.series.first())
    else {
        return Err("a contour plot needs GPS points in `x`".to_string());
    };
    // Each row that has a point and a value: longitude, latitude, value, row.
    let found: Vec<(f64, f64, f64, usize)> = lons
        .iter()
        .zip(lats)
        .zip(&series.values)
        .enumerate()
        .filter_map(|(row, ((lon, lat), v))| {
            Some(((*lon)?, (*lat)?, (*v)?, row)).filter(|p| p.2.is_finite())
        })
        .collect();
    let range = |at: fn(&(f64, f64, f64, usize)) -> f64| {
        found
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
                (a.min(at(p)), b.max(at(p)))
            })
    };
    let none = || "a contour plot needs at least three points, not all in a line".to_string();
    if found.len() < 3 {
        return Err(none());
    }
    let (west, east) = range(|p| p.0);
    let (south, north) = range(|p| p.1);
    let (lo, hi) = range(|p| p.2);
    if east - west > 180.0 {
        return Err("a contour plot cannot cross the 180° meridian".to_string());
    }
    if north > 85.0 || south < -85.0 {
        return Err("a contour plot cannot reach the poles".to_string());
    }
    // A degree of longitude is this much of a degree of latitude, here.
    let narrow = ((south + north) / 2.0).to_radians().cos();

    // Points at one place are one, with the mean of their values.
    let mut places: Vec<(f64, f64, f64, usize)> = Vec::new();
    let mut sorted = found.clone();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    for p in sorted {
        match places.last_mut() {
            Some(q) if q.0 == p.0 && q.1 == p.1 => {
                q.2 += p.2;
                q.3 += 1;
            }
            _ => places.push((p.0, p.1, p.2, 1)),
        }
    }
    let vertices: Vec<Vertex> = places
        .iter()
        .map(|&(lon, lat, sum, n)| Vertex {
            x: lon * narrow,
            y: lat,
            v: sum / n as f64,
        })
        .collect();
    let joined: Vec<Point> = vertices.iter().map(|p| Point { x: p.x, y: p.y }).collect();
    let triangles = triangulate(&joined).triangles;
    if triangles.is_empty() {
        return Err(none());
    }

    // The frame, the same scale each way.
    let (w, h) = (spec.width as f64, spec.height as f64);
    let top = above(spec.title.is_some());
    let (left, right, bottom) = (LEFT, RIGHT, BOTTOM);
    let (aw, ah) = (w - left - right, h - top - bottom);
    if aw < 40.0 || ah < 40.0 {
        return Err("there is no room for the plot: make it larger".to_string());
    }
    let (dx, dy) = ((east - west) * narrow, north - south);
    let fit = (aw / (dx * 1.1)).min(ah / (dy * 1.1));
    let scale = fit * spec.view.zoom;
    let (cx, cy) = (
        (west + east) / 2.0 * narrow + spec.view.pan.0 / fit,
        (south + north) / 2.0 + spec.view.pan.1 / fit,
    );
    let px = |x: f64| left + aw / 2.0 + (x - cx) * scale;
    let py = |y: f64| top + ah / 2.0 - (y - cy) * scale;

    // The map first, under everything. Over it the ink is dark whatever the
    // page is, for the map is light.
    let detail = spec.background.filter(|b| b.detail).zip(spec.tiles);
    let mapped = detail.and_then(|(style, tiles)| {
        street::picture(tiles, style, (aw, ah), scale * narrow, |x, y| {
            (
                (cx + (x - aw / 2.0) / scale) / narrow,
                cy - (y - ah / 2.0) / scale,
            )
        })
    });
    if let Some(uri) = &mapped {
        let _ = writeln!(
            text,
            "<image xmlns:xlink=\"http://www.w3.org/1999/xlink\" x=\"{left}\" y=\"{top}\" width=\"{aw:.1}\" height=\"{ah:.1}\" preserveAspectRatio=\"none\" xlink:href=\"{uri}\"/>"
        );
    } else if detail.is_some() {
        let _ = writeln!(
            text,
            "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"10\">The street map could not be fetched</text>",
            left + 6.0,
            top + 14.0
        );
    }
    let ink = if mapped.is_some() {
        "#000001"
    } else {
        "#000000"
    };

    let _ = writeln!(
        text,
        "<rect x=\"{left}\" y=\"{top}\" width=\"{aw:.1}\" height=\"{ah:.1}\" fill=\"none\" stroke=\"#000000\" stroke-opacity=\"0.3\"/>"
    );
    let (ticks, step) = nice_ticks(
        (cx - aw / 2.0 / scale) / narrow,
        (cx + aw / 2.0 / scale) / narrow,
        ((aw / 90.0) as usize).max(2),
    );
    for t in ticks {
        let x = px(t * narrow);
        if x >= left && x <= left + aw {
            let _ = writeln!(
                text,
                "<text x=\"{x:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10\" opacity=\"0.75\">{}</text>",
                top + ah + 15.0,
                degrees(t, step, ["E", "W"])
            );
        }
    }
    let (ticks, step) = nice_ticks(
        cy - ah / 2.0 / scale,
        cy + ah / 2.0 / scale,
        ((ah / 60.0) as usize).max(2),
    );
    for t in ticks {
        let y = py(t);
        if y >= top && y <= top + ah {
            let _ = writeln!(
                text,
                "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" font-size=\"10\" opacity=\"0.75\">{}</text>",
                left - 5.0,
                y + 3.5,
                degrees(t, step, ["N", "S"])
            );
        }
    }

    // What is drawn from here to the scale lies in the frame, and is cut at
    // its edge where it is zoomed in.
    let frame = [left, top, left + aw, top + ah];

    // The levels, on round numbers, and the bands between them.
    let (mut levels, step) = nice_ticks(lo, hi, spec.levels.unwrap_or(8));
    levels.retain(|l| *l > lo && *l < hi);
    let mut bounds = vec![lo];
    bounds.extend(&levels);
    bounds.push(hi);
    let bands = bounds.len() - 1;
    // Thinner over a street map, which is to show through.
    let (faint, dense) = if mapped.is_some() {
        (0.1, 0.45)
    } else {
        (0.08, 0.84)
    };
    let shade = |k: usize| faint + dense * (k as f64 + 0.5) / bands as f64;
    let corners = |t: &[usize]| [vertices[t[0]], vertices[t[1]], vertices[t[2]]];
    for k in (0..bands).filter(|_| spec.shade) {
        // One path to a band, so that no seams show between its triangles.
        let mut d = String::new();
        for t in triangles.as_chunks::<3>().0 {
            let part = clip(&clip(&corners(t), bounds[k], true), bounds[k + 1], false);
            if part.len() < 3 {
                continue;
            }
            let part: Vec<(f64, f64)> = part.iter().map(|p| (px(p.x), py(p.y))).collect();
            let part = cut(&part, frame);
            if part.len() < 3 {
                continue;
            }
            for (i, p) in part.iter().enumerate() {
                let c = if i == 0 { 'M' } else { 'L' };
                let _ = write!(d, "{c}{:.1} {:.1}", p.0, p.1);
            }
            d.push('Z');
        }
        if !d.is_empty() {
            let _ = writeln!(
                text,
                "<path d=\"{d}\" fill=\"{}\" fill-opacity=\"{:.2}\"/>",
                hex(0),
                shade(k)
            );
        }
    }
    for &level in levels.iter().filter(|_| spec.lines) {
        let mut d = String::new();
        // The longest piece of the line carries its value.
        let mut longest = (0.0, 0.0, 0.0);
        for t in triangles.as_chunks::<3>().0 {
            let c = corners(t);
            let ends: Vec<Vertex> = (0..3)
                .map(|i| (c[i], c[(i + 1) % 3]))
                .filter(|(a, b)| (a.v >= level) != (b.v >= level))
                .map(|(a, b)| cross(a, b, level))
                .collect();
            let [a, b] = ends[..] else { continue };
            let Some(((ax, ay), (bx, by))) =
                within(frame, (px(a.x), py(a.y)), (px(b.x), py(b.y)))
            else {
                continue;
            };
            let _ = write!(d, "M{ax:.1} {ay:.1}L{bx:.1} {by:.1}");
            let length = (bx - ax).hypot(by - ay);
            if length > longest.0 {
                longest = (length, (ax + bx) / 2.0, (ay + by) / 2.0);
            }
        }
        if d.is_empty() {
            continue;
        }
        let (stroke, opacity) = if spec.shade {
            (ink.to_string(), 0.55)
        } else {
            (hex(0), 1.0)
        };
        let _ = writeln!(
            text,
            "<path d=\"{d}\" fill=\"none\" stroke=\"{stroke}\" stroke-opacity=\"{opacity}\"/>",
        );
        let value = tick_text(level, step);
        let (x, y) = (longest.1, longest.2 - 2.0);
        if mapped.is_some() {
            // So that it is read over whatever the map has there.
            let wide = value.len() as f64 * 6.0 + 4.0;
            let _ = writeln!(
                text,
                "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{wide:.1}\" height=\"11\" fill=\"#ffffff\" fill-opacity=\"0.75\"/>",
                x - wide / 2.0,
                y - 9.0
            );
        }
        let _ = writeln!(
            text,
            "<text x=\"{x:.1}\" y=\"{y:.1}\" text-anchor=\"middle\" font-size=\"10\" fill=\"{ink}\">{value}</text>"
        );
    }

    // Over the shades, so that it is seen.
    if let Some(style) = spec.background.filter(|b| !b.detail) {
        let stroke = if style.mono { ink } else { "#2b6cb0" };
        let (width, opacity) = if style.sharp { (1.4, 1.0) } else { (0.8, 0.4) };
        let d = coast([left, top, left + aw, top + ah], |lon, lat| {
            (px(lon * narrow), py(lat))
        });
        if !d.is_empty() {
            let _ = writeln!(
                text,
                "<path d=\"{d}\" fill=\"none\" stroke=\"{stroke}\" stroke-opacity=\"{opacity}\" stroke-width=\"{width}\" stroke-linejoin=\"round\"/>"
            );
        }
    }

    for &(lon, lat, _, row) in &found {
        let (x, y) = (px(lon * narrow), py(lat));
        if x < left || x > left + aw || y < top || y > top + ah {
            continue;
        }
        let _ = writeln!(
            text,
            "<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"2\" fill=\"{ink}\"/>"
        );
        if let Some(name) = table.labels.get(row).filter(|_| spec.names) {
            let _ = writeln!(
                text,
                "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"9\" fill=\"{ink}\">{}</text>",
                x + 4.0,
                y + 3.0,
                escape(name)
            );
        }
        hits.push(Hit {
            x: x - 5.0,
            y: y - 5.0,
            w: 10.0,
            h: 10.0,
            row,
            series: 0,
        });
    }

    // The scale of the shades, the lowest at the bottom.
    let (sx, sh) = (w - right + 14.0, ah.min(180.0));
    for k in (0..bands).filter(|_| spec.shade) {
        let at = |v: f64| top + sh - sh * (v - lo) / (hi - lo).max(f64::MIN_POSITIVE);
        let _ = writeln!(
            text,
            "<rect x=\"{sx:.1}\" y=\"{:.1}\" width=\"12\" height=\"{:.1}\" fill=\"{}\" fill-opacity=\"{:.2}\"/>",
            at(bounds[k + 1]),
            at(bounds[k]) - at(bounds[k + 1]),
            hex(0),
            shade(k)
        );
    }
    let unit = series
        .unit
        .as_ref()
        .map(|u| format!(" {u}"))
        .unwrap_or_default();
    if spec.shade {
        let _ = writeln!(
            text,
            "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"10\" opacity=\"0.75\">{}{}</text>\n<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"10\" opacity=\"0.75\">{}</text>",
            sx + 16.0,
            top + 8.0,
            short(hi),
            escape(&unit),
            sx + 16.0,
            top + sh,
            short(lo)
        );
    }

    // How far it is, along the bottom left.
    let km_per_pixel = KM / scale;
    let raw = km_per_pixel * aw / 4.0;
    let mag = 10f64.powf(raw.log10().floor());
    let km = [5.0, 2.0, 1.0]
        .iter()
        .map(|m| m * mag)
        .find(|km| *km <= raw)
        .unwrap_or(mag);
    let (x, y) = (left + 8.0, top + ah - 8.0);
    let long = km / km_per_pixel;
    let _ = writeln!(
        text,
        "<path d=\"M{x:.1} {:.1}V{y:.1}H{:.1}V{:.1}\" fill=\"none\" stroke=\"{ink}\"/>\n<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10\" fill=\"{ink}\">{} km</text>",
        y - 5.0,
        x + long,
        y - 5.0,
        x + long / 2.0,
        y - 4.0,
        short(km)
    );
    if mapped.is_some() {
        let _ = writeln!(
            text,
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"152\" height=\"13\" fill=\"#ffffff\" fill-opacity=\"0.8\"/>\n<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" font-size=\"9\" fill=\"{ink}\">© OpenStreetMap contributors</text>",
            left + aw - 152.0,
            top + ah - 13.0,
            left + aw - 4.0,
            top + ah - 3.5
        );
    }
    Ok(())
}
