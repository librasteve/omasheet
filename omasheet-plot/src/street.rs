// Copyright (c) 2026 Stephen Roe

//! A street map behind a plot: tiles of the Web Mercator map, redrawn as one
//! picture in the plot's own projection, so that it needs no clipping.

use super::Background;
use std::f64::consts::PI;

/// The side of a tile.
const SIDE: usize = 256;

/// The picture's pixels for each of the plot's.
const DENSITY: f64 = 1.5;

/// Where the tiles come from: the PNG of each (zoom, x, y) asked for.
pub type Tiles = fn(&[(u32, u32, u32)]) -> Vec<Option<Vec<u8>>>;

thread_local! {
    /// The pictures last made, by all that goes into one: a plot is drawn
    /// again for every change to the file, and its map is the same.
    static MADE: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// How many are kept.
const KEPT: usize = 4;

/// A tile as red, green and blue.
fn decode(png: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    if (info.width as usize, info.height as usize) != (SIDE, SIDE) {
        return None;
    }
    let mut buf = vec![0; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut buf).ok()?;
    let step = frame.color_type.samples();
    Some(
        buf[..frame.buffer_size()]
            .chunks_exact(step)
            .flat_map(|p| match step {
                1 | 2 => [p[0]; 3],
                _ => [p[0], p[1], p[2]],
            })
            .collect(),
    )
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = c
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= c.len() {
                DIGITS[(n >> (18 - 6 * i)) as usize & 63] as char
            } else {
                '='
            });
        }
    }
    out
}

/// The map of a rectangle `wide` by `high` in the plot's pixels, as a PNG in
/// a data URI, or none where a tile is missing. `at` gives the longitude and
/// latitude of a point of it, and `pixels` is how many of the plot's pixels
/// a degree of longitude takes.
pub(super) fn picture(
    fetch: Tiles,
    style: Background,
    (wide, high): (f64, f64),
    pixels: f64,
    at: impl Fn(f64, f64) -> (f64, f64),
) -> Option<String> {
    let mut zoom = (pixels * 360.0 / SIDE as f64)
        .log2()
        .round()
        .clamp(0.0, 18.0) as u32;
    // Where a longitude and latitude are on the whole map at a zoom.
    let place = |(lon, lat): (f64, f64), zoom: u32| {
        let world = (SIDE as f64) * f64::from(1u32 << zoom);
        let lat = lat.clamp(-85.0, 85.0).to_radians();
        (
            (lon + 180.0) / 360.0 * world,
            (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / PI) / 2.0 * world,
        )
    };
    let (first, last, tiles) = loop {
        let tile = |p: (f64, f64)| {
            let edge = i64::from(1u32 << zoom) - 1;
            (
                ((p.0 / SIDE as f64).floor() as i64).clamp(0, edge) as u32,
                ((p.1 / SIDE as f64).floor() as i64).clamp(0, edge) as u32,
            )
        };
        let first = tile(place(at(0.0, 0.0), zoom));
        let last = tile(place(at(wide, high), zoom));
        let tiles: Vec<(u32, u32, u32)> = (first.1..=last.1)
            .flat_map(|y| (first.0..=last.0).map(move |x| (zoom, x, y)))
            .collect();
        if tiles.len() <= 24 || zoom == 0 {
            break (first, last, tiles);
        }
        zoom -= 1;
    };
    let key = format!(
        "{style:?} {zoom} {wide} {high} {:?} {:?}",
        at(0.0, 0.0),
        at(wide, high)
    );
    let made = MADE.with_borrow(|m| m.iter().find(|p| p.0 == key).map(|p| p.1.clone()));
    if made.is_some() {
        return made;
    }
    let decoded: Vec<Vec<u8>> = fetch(&tiles)
        .into_iter()
        .map(|t| t.and_then(|png| decode(&png)))
        .collect::<Option<_>>()?;
    let across = (last.0 - first.0 + 1) as usize;
    let down = (last.1 - first.1 + 1) as usize;
    // A pixel of the tiles laid side by side.
    let dot = |x: usize, y: usize| {
        let x = x.min(across * SIDE - 1);
        let y = y.min(down * SIDE - 1);
        let tile = &decoded[y / SIDE * across + x / SIDE];
        let i = (y % SIDE * SIDE + x % SIDE) * 3;
        [tile[i], tile[i + 1], tile[i + 2]]
    };
    let (w, h) = ((wide * DENSITY) as usize, (high * DENSITY) as usize);
    let mut out = Vec::with_capacity(w * h * 3);
    for j in 0..h {
        for i in 0..w {
            let p = place(
                at((i as f64 + 0.5) / DENSITY, (j as f64 + 0.5) / DENSITY),
                zoom,
            );
            let x = (p.0 - (first.0 as usize * SIDE) as f64 - 0.5).max(0.0);
            let y = (p.1 - (first.1 as usize * SIDE) as f64 - 0.5).max(0.0);
            let (fx, fy) = (x.fract(), y.fract());
            let (x, y) = (x as usize, y as usize);
            let four = [dot(x, y), dot(x + 1, y), dot(x, y + 1), dot(x + 1, y + 1)];
            let mut rgb = [0.0; 3];
            for (c, v) in rgb.iter_mut().enumerate() {
                let upper = f64::from(four[0][c]) * (1.0 - fx) + f64::from(four[1][c]) * fx;
                let lower = f64::from(four[2][c]) * (1.0 - fx) + f64::from(four[3][c]) * fx;
                *v = upper * (1.0 - fy) + lower * fy;
            }
            if style.mono {
                rgb = [0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2]; 3];
            }
            // Muted is half way to white.
            let keep = if style.sharp { 1.0 } else { 0.5 };
            out.extend(rgb.map(|v| (255.0 - (255.0 - v) * keep).round() as u8));
        }
    }
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&out).ok()?;
    writer.finish().ok()?;
    let uri = format!("data:image/png;base64,{}", base64(&bytes));
    MADE.with_borrow_mut(|m| {
        if m.len() == KEPT {
            m.remove(0);
        }
        m.push((key, uri.clone()));
    });
    Some(uri)
}
