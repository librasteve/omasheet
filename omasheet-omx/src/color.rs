//! Colors as CSS Color Level 4 has them, held in OKLab with an alpha.
//!
//! OKLCH is the same space with `a` and `b` written as a chroma and a hue.
//! The numbers of the conversions are those of the CSS sample code.

use std::sync::Arc;

/// A color: OKLab lightness, `a`, `b` and an alpha, and the text it was
/// written as, if it was written. Arithmetic does not clip, so any of the
/// four may be out of range until the color is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Color {
    pub l: f64,
    pub a: f64,
    pub b: f64,
    pub alpha: f64,
    pub written: Option<Arc<str>>,
}

/// How near two coordinates are to be the same color.
const SAME: f64 = 1e-7;

type M = [[f64; 3]; 3];

const SRGB_TO_XYZ: M = [
    [506752.0 / 1228815.0, 87881.0 / 245763.0, 12673.0 / 70218.0],
    [87098.0 / 409605.0, 175762.0 / 245763.0, 12673.0 / 175545.0],
    [7918.0 / 409605.0, 87881.0 / 737289.0, 1001167.0 / 1053270.0],
];
const XYZ_TO_SRGB: M = [
    [12831.0 / 3959.0, -329.0 / 214.0, -1974.0 / 3959.0],
    [
        -851781.0 / 878810.0,
        1648619.0 / 878810.0,
        36519.0 / 878810.0,
    ],
    [705.0 / 12673.0, -2585.0 / 12673.0, 705.0 / 667.0],
];
const D50_TO_D65: M = [
    [0.955473421488075, -0.02309845494876471, 0.06325924320057072],
    [
        -0.0283697093338637,
        1.0099953980813041,
        0.021041441191917323,
    ],
    [
        0.012314014864481998,
        -0.020507649298898964,
        1.330365926242124,
    ],
];
const XYZ_TO_LMS: M = [
    [0.819022437996703, 0.3619062600528904, -0.1288737815209879],
    [0.0329836539323885, 0.9292868615863434, 0.0361446663506424],
    [0.0481771893596242, 0.2642395317527308, 0.6335478284694309],
];
const LMS_TO_XYZ: M = [
    [1.2268798758459243, -0.5578149944602171, 0.2813910456659647],
    [-0.0405757452148008, 1.112286803280317, -0.0717110580655164],
    [-0.0763729366746601, -0.4214933324022432, 1.5869240198367816],
];
const LMS_TO_OKLAB: M = [
    [0.210454268309314, 0.7936177747023054, -0.0040720430116193],
    [1.9779985324311684, -2.428_592_242_048_58, 0.450593709617411],
    [0.0259040424655478, 0.7827717124575296, -0.8086757549230774],
];
const OKLAB_TO_LMS: M = [
    [1.0, 0.3963377773761749, 0.2158037573099136],
    [1.0, -0.1055613458156586, -0.0638541728258133],
    [1.0, -0.0894841775298119, -1.2914855480194092],
];

fn times(m: &M, v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|r| m[r][0] * v[0] + m[r][1] * v[1] + m[r][2] * v[2])
}

fn to_linear(v: f64) -> f64 {
    let a = v.abs();
    if a <= 0.04045 {
        v / 12.92
    } else {
        v.signum() * ((a + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(v: f64) -> f64 {
    let a = v.abs();
    if a > 0.0031308 {
        v.signum() * (1.055 * a.powf(1.0 / 2.4) - 0.055)
    } else {
        12.92 * v
    }
}

fn lab_of_xyz(xyz: [f64; 3]) -> [f64; 3] {
    times(&LMS_TO_OKLAB, times(&XYZ_TO_LMS, xyz).map(f64::cbrt))
}

/// CIE Lab, with the D50 white CSS gives it, as XYZ under D65.
fn xyz_of_cielab(l: f64, a: f64, b: f64) -> [f64; 3] {
    const K: f64 = 24389.0 / 27.0;
    const E: f64 = 216.0 / 24389.0;
    let white = [0.3457 / 0.3585, 1.0, (1.0 - 0.3457 - 0.3585) / 0.3585];
    let fy = (l + 16.0) / 116.0;
    let fx = a / 500.0 + fy;
    let fz = fy - b / 200.0;
    let part = |f: f64| {
        if f.powi(3) > E {
            f.powi(3)
        } else {
            (116.0 * f - 16.0) / K
        }
    };
    let y = if l > K * E { fy.powi(3) } else { l / K };
    let d50 = [part(fx) * white[0], y * white[1], part(fz) * white[2]];
    times(&D50_TO_D65, d50)
}

fn polar(chroma: f64, hue: f64) -> (f64, f64) {
    let h = hue.to_radians();
    (chroma * h.cos(), chroma * h.sin())
}

impl Color {
    pub fn oklab(l: f64, a: f64, b: f64, alpha: f64) -> Color {
        Color {
            l,
            a,
            b,
            alpha,
            written: None,
        }
    }

    /// `oklch(l, c, h)`, with the ranges checked.
    pub fn oklch(l: f64, c: f64, h: f64, alpha: f64) -> Result<Color, String> {
        check("lightness", l, 1.0)?;
        if c.is_nan() || c < 0.0 {
            return Err(format!("a chroma is not negative, found {c}"));
        }
        if !h.is_finite() {
            return Err("a hue is a number of degrees".to_string());
        }
        check("alpha", alpha, 1.0)?;
        let (a, b) = polar(c, h);
        Ok(Color::oklab(l, a, b, alpha))
    }

    /// From sRGB channels of 0 to 1.
    fn srgb(rgb: [f64; 3], alpha: f64) -> Color {
        let [l, a, b] = lab_of_xyz(times(&SRGB_TO_XYZ, rgb.map(to_linear)));
        Color::oklab(l, a, b, alpha)
    }

    /// The sRGB channels, which are outside 0 to 1 where sRGB has not got
    /// the color.
    fn channels(l: f64, a: f64, b: f64) -> [f64; 3] {
        let lms = times(&OKLAB_TO_LMS, [l, a, b]).map(|v| v.powi(3));
        times(&XYZ_TO_SRGB, times(&LMS_TO_XYZ, lms)).map(from_linear)
    }

    pub fn chroma(&self) -> f64 {
        self.a.hypot(self.b)
    }

    /// Degrees from 0 to 360; 0 for a grey, which has none.
    pub fn hue(&self) -> f64 {
        if self.chroma() < 4e-6 {
            return 0.0;
        }
        self.b.atan2(self.a).to_degrees().rem_euclid(360.0)
    }

    /// The difference of two colors, ΔE OK: the distance in OKLab.
    pub fn distance(&self, other: &Color) -> f64 {
        let (l, a, b) = (self.l - other.l, self.a - other.a, self.b - other.b);
        (l * l + a * a + b * b).sqrt()
    }

    /// `share` of `other` in `self`, in OKLab.
    pub fn mix(&self, other: &Color, share: f64) -> Color {
        let part = |x: f64, y: f64| x + (y - x) * share;
        Color::oklab(
            part(self.l, other.l),
            part(self.a, other.a),
            part(self.b, other.b),
            part(self.alpha, other.alpha),
        )
    }

    pub fn add(&self, o: &Color) -> Color {
        Color::oklab(
            self.l + o.l,
            self.a + o.a,
            self.b + o.b,
            self.alpha + o.alpha,
        )
    }

    pub fn scale(&self, n: f64) -> Color {
        Color::oklab(self.l * n, self.a * n, self.b * n, self.alpha * n)
    }

    pub fn same(&self, o: &Color) -> bool {
        [
            self.l - o.l,
            self.a - o.a,
            self.b - o.b,
            self.alpha - o.alpha,
        ]
        .iter()
        .all(|d| d.abs() < SAME)
    }

    /// The color in sRGB, by the CSS Color 4 gamut mapping: the chroma is
    /// reduced until clipping what is left is not seen.
    pub fn to_srgb(&self) -> [u8; 3] {
        let byte = |c: [f64; 3]| c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        if self.l >= 1.0 {
            return [255; 3];
        }
        if self.l <= 0.0 {
            return [0; 3];
        }
        let inside = |c: &[f64; 3]| c.iter().all(|v| (-1e-6..=1.0 + 1e-6).contains(v));
        let first = Self::channels(self.l, self.a, self.b);
        if inside(&first) {
            return byte(first);
        }
        const JND: f64 = 0.02;
        const EPSILON: f64 = 0.0001;
        let hue = self.hue();
        let clip = |c: [f64; 3]| c.map(|v| v.clamp(0.0, 1.0));
        let off = |chroma: f64| {
            let (a, b) = polar(chroma, hue);
            let raw = Self::channels(self.l, a, b);
            let clipped = clip(raw);
            let far = Self::srgb(clipped, 1.0).distance(&Color::oklab(self.l, a, b, 1.0));
            (raw, clipped, far)
        };
        let (_, mut clipped, far) = off(self.chroma());
        if far < JND {
            return byte(clipped);
        }
        let (mut low, mut high, mut low_inside) = (0.0, self.chroma(), true);
        while high - low > EPSILON {
            let chroma = (low + high) / 2.0;
            let (raw, next, far) = off(chroma);
            if low_inside && inside(&raw) {
                low = chroma;
                continue;
            }
            clipped = next;
            if far < JND {
                if JND - far < EPSILON {
                    break;
                }
                low_inside = false;
                low = chroma;
            } else {
                high = chroma;
            }
        }
        byte(clipped)
    }

    /// `#rrggbb`, with `aa` where the color is not opaque.
    pub fn hex(&self) -> String {
        let [r, g, b] = self.to_srgb();
        let alpha = (self.alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        let mut text = format!("#{r:02x}{g:02x}{b:02x}");
        if alpha < 255 {
            text.push_str(&format!("{alpha:02x}"));
        }
        text
    }

    /// `oklch(62.8% 0.2577 29.23)`.
    pub fn oklch_text(&self) -> String {
        let n = |v: f64, places: usize| {
            let text = format!("{v:.places$}");
            let text = if text.contains('.') {
                text.trim_end_matches('0').trim_end_matches('.')
            } else {
                &text
            };
            if text == "-0" {
                "0".to_string()
            } else {
                text.to_string()
            }
        };
        let alpha = if (self.alpha - 1.0).abs() < SAME {
            String::new()
        } else {
            format!(" / {}", n(self.alpha, 4))
        };
        format!(
            "oklch({}% {} {}{alpha})",
            n(self.l * 100.0, 3),
            n(self.chroma(), 5),
            n(self.hue(), 3)
        )
    }

    /// As it was written, or in OKLCH.
    pub fn text(&self) -> String {
        match &self.written {
            Some(w) => w.to_string(),
            None => self.oklch_text(),
        }
    }
}

fn check(what: &str, v: f64, most: f64) -> Result<(), String> {
    if (0.0..=most).contains(&v) {
        Ok(())
    } else {
        Err(format!("{what} is from 0 to {most}, found {v}"))
    }
}

/// A color as a cell writes it: `#ff8800`, `oklch(70% 0.15 30)`, `<red>`.
/// `None` if the text is not of a color's form, and the reason if it is but
/// a part of it is wrong.
pub fn parse(text: &str) -> Option<Result<Color, String>> {
    let text = text.trim();
    let read = if let Some(hex) = text.strip_prefix('#') {
        Ok(of_hex(hex)?)
    } else if let Some(name) = text.strip_prefix('<').and_then(|t| t.strip_suffix('>')) {
        Ok(named(name)?)
    } else {
        let (name, rest) = text.split_once('(')?;
        let body = rest.strip_suffix(')')?;
        of_function(&name.to_ascii_lowercase(), body)?
    };
    Some(read.map(|mut c| {
        c.written = Some(text.into());
        c
    }))
}

/// As [`parse`], for where a color is what was asked for: a bare name is
/// one too.
pub fn read(text: &str) -> Option<Result<Color, String>> {
    let text = text.trim();
    parse(text).or_else(|| {
        let mut c = named(text)?;
        c.written = Some(text.into());
        Some(Ok(c))
    })
}

/// Whether an undeclared cell of this text is a color. `#123` and `#add`
/// are more often something else, so a short hex needs a `Color` column.
pub fn inferred(text: &str) -> Option<Color> {
    let text = text.trim();
    if text.starts_with('#') && !matches!(text.len(), 7 | 9) {
        return None;
    }
    parse(text)?.ok()
}

fn of_hex(hex: &str) -> Option<Color> {
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) || !matches!(hex.len(), 3 | 4 | 6 | 8) {
        return None;
    }
    let short = hex.len() < 6;
    let wide = if short { 1 } else { 2 };
    let part = |i: usize| {
        let v = u8::from_str_radix(&hex[i * wide..(i + 1) * wide], 16).ok()?;
        let v = if short { v * 17 } else { v };
        Some(v as f64 / 255.0)
    };
    let alpha = if hex.len() == 4 || hex.len() == 8 {
        part(3)?
    } else {
        1.0
    };
    Some(Color::srgb([part(0)?, part(1)?, part(2)?], alpha))
}

/// One argument: a number, `none`, or a percentage of `full`.
fn part(text: &str, full: f64) -> Option<f64> {
    if text == "none" {
        return Some(0.0);
    }
    let (number, percent) = match text.strip_suffix('%') {
        Some(n) => (n, true),
        None => (text, false),
    };
    if !number
        .bytes()
        .all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b))
    {
        return None;
    }
    let v: f64 = number.parse().ok()?;
    Some(if percent { v * full / 100.0 } else { v })
}

fn degrees(text: &str) -> Option<f64> {
    for (unit, scale) in [
        ("deg", 1.0),
        ("grad", 0.9),
        ("rad", 180.0 / std::f64::consts::PI),
        ("turn", 360.0),
    ] {
        if let Some(n) = text.strip_suffix(unit) {
            return part(n, 360.0).map(|v| v * scale);
        }
    }
    part(text, 360.0)
}

fn of_function(name: &str, body: &str) -> Option<Result<Color, String>> {
    let legacy = matches!(name, "rgb" | "rgba" | "hsl" | "hsla");
    if !legacy && !matches!(name, "lab" | "lch" | "oklab" | "oklch") {
        return None;
    }
    let (parts, alpha): (Vec<&str>, Option<&str>) = if legacy && body.contains(',') {
        let mut parts: Vec<&str> = body.split(',').map(str::trim).collect();
        let alpha = if parts.len() == 4 { parts.pop() } else { None };
        (parts, alpha)
    } else {
        let (main, alpha) = match body.split_once('/') {
            Some((m, a)) => (m, Some(a.trim())),
            None => (body, None),
        };
        (main.split_whitespace().collect(), alpha)
    };
    let [x, y, z] = parts[..] else {
        return None;
    };
    let alpha = match alpha {
        Some(a) => part(a, 1.0)?,
        None => 1.0,
    };
    if let Err(e) = check("alpha", alpha, 1.0) {
        return Some(Err(e));
    }
    Some(match name {
        "rgb" | "rgba" => {
            let rgb = [part(x, 255.0)?, part(y, 255.0)?, part(z, 255.0)?];
            match rgb.iter().try_for_each(|v| check("a channel", *v, 255.0)) {
                Ok(()) => Ok(Color::srgb(rgb.map(|v| v / 255.0), alpha)),
                Err(e) => Err(e),
            }
        }
        "hsl" | "hsla" => {
            let (h, s, l) = (degrees(x)?, part(y, 100.0)?, part(z, 100.0)?);
            check("saturation", s, 100.0)
                .and_then(|()| check("lightness", l, 100.0))
                .map(|()| {
                    let (s, l) = (s / 100.0, l / 100.0);
                    let channel = |n: f64| {
                        let k = (n + h.rem_euclid(360.0) / 30.0) % 12.0;
                        let a = s * l.min(1.0 - l);
                        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
                    };
                    Color::srgb([channel(0.0), channel(8.0), channel(4.0)], alpha)
                })
        }
        "oklab" => {
            let (l, a, b) = (part(x, 1.0)?, part(y, 0.4)?, part(z, 0.4)?);
            check("lightness", l, 1.0).map(|()| Color::oklab(l, a, b, alpha))
        }
        "oklch" => Color::oklch(part(x, 1.0)?, part(y, 0.4)?, degrees(z)?, alpha),
        _ => {
            let l = part(x, 100.0)?;
            let (a, b) = if name == "lab" {
                (part(y, 125.0)?, part(z, 125.0)?)
            } else {
                let c = part(y, 150.0)?;
                if c < 0.0 {
                    return Some(Err(format!("a chroma is not negative, found {c}")));
                }
                polar(c, degrees(z)?)
            };
            check("lightness", l, 100.0).map(|()| {
                let [l, a, b] = lab_of_xyz(xyz_of_cielab(l, a, b));
                Color::oklab(l, a, b, alpha)
            })
        }
    })
}

/// A CSS named color.
pub fn named(name: &str) -> Option<Color> {
    let name = name.to_ascii_lowercase();
    if name == "transparent" {
        return Some(Color::srgb([0.0; 3], 0.0));
    }
    let at = NAMES.binary_search_by_key(&name.as_str(), |n| n.0).ok()?;
    let v = NAMES[at].1;
    let channel = |shift: u32| ((v >> shift) & 0xff) as f64 / 255.0;
    Some(Color::srgb([channel(16), channel(8), channel(0)], 1.0))
}

#[rustfmt::skip]
const NAMES: [(&str, u32); 148] = [
    ("aliceblue", 0xf0f8ff), ("antiquewhite", 0xfaebd7), ("aqua", 0x00ffff), ("aquamarine", 0x7fffd4),
    ("azure", 0xf0ffff), ("beige", 0xf5f5dc), ("bisque", 0xffe4c4), ("black", 0x000000),
    ("blanchedalmond", 0xffebcd), ("blue", 0x0000ff), ("blueviolet", 0x8a2be2), ("brown", 0xa52a2a),
    ("burlywood", 0xdeb887), ("cadetblue", 0x5f9ea0), ("chartreuse", 0x7fff00), ("chocolate", 0xd2691e),
    ("coral", 0xff7f50), ("cornflowerblue", 0x6495ed), ("cornsilk", 0xfff8dc), ("crimson", 0xdc143c),
    ("cyan", 0x00ffff), ("darkblue", 0x00008b), ("darkcyan", 0x008b8b), ("darkgoldenrod", 0xb8860b),
    ("darkgray", 0xa9a9a9), ("darkgreen", 0x006400), ("darkgrey", 0xa9a9a9), ("darkkhaki", 0xbdb76b),
    ("darkmagenta", 0x8b008b), ("darkolivegreen", 0x556b2f), ("darkorange", 0xff8c00), ("darkorchid", 0x9932cc),
    ("darkred", 0x8b0000), ("darksalmon", 0xe9967a), ("darkseagreen", 0x8fbc8f), ("darkslateblue", 0x483d8b),
    ("darkslategray", 0x2f4f4f), ("darkslategrey", 0x2f4f4f), ("darkturquoise", 0x00ced1), ("darkviolet", 0x9400d3),
    ("deeppink", 0xff1493), ("deepskyblue", 0x00bfff), ("dimgray", 0x696969), ("dimgrey", 0x696969),
    ("dodgerblue", 0x1e90ff), ("firebrick", 0xb22222), ("floralwhite", 0xfffaf0), ("forestgreen", 0x228b22),
    ("fuchsia", 0xff00ff), ("gainsboro", 0xdcdcdc), ("ghostwhite", 0xf8f8ff), ("gold", 0xffd700),
    ("goldenrod", 0xdaa520), ("gray", 0x808080), ("green", 0x008000), ("greenyellow", 0xadff2f),
    ("grey", 0x808080), ("honeydew", 0xf0fff0), ("hotpink", 0xff69b4), ("indianred", 0xcd5c5c),
    ("indigo", 0x4b0082), ("ivory", 0xfffff0), ("khaki", 0xf0e68c), ("lavender", 0xe6e6fa),
    ("lavenderblush", 0xfff0f5), ("lawngreen", 0x7cfc00), ("lemonchiffon", 0xfffacd), ("lightblue", 0xadd8e6),
    ("lightcoral", 0xf08080), ("lightcyan", 0xe0ffff), ("lightgoldenrodyellow", 0xfafad2), ("lightgray", 0xd3d3d3),
    ("lightgreen", 0x90ee90), ("lightgrey", 0xd3d3d3), ("lightpink", 0xffb6c1), ("lightsalmon", 0xffa07a),
    ("lightseagreen", 0x20b2aa), ("lightskyblue", 0x87cefa), ("lightslategray", 0x778899), ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xb0c4de), ("lightyellow", 0xffffe0), ("lime", 0x00ff00), ("limegreen", 0x32cd32),
    ("linen", 0xfaf0e6), ("magenta", 0xff00ff), ("maroon", 0x800000), ("mediumaquamarine", 0x66cdaa),
    ("mediumblue", 0x0000cd), ("mediumorchid", 0xba55d3), ("mediumpurple", 0x9370db), ("mediumseagreen", 0x3cb371),
    ("mediumslateblue", 0x7b68ee), ("mediumspringgreen", 0x00fa9a), ("mediumturquoise", 0x48d1cc), ("mediumvioletred", 0xc71585),
    ("midnightblue", 0x191970), ("mintcream", 0xf5fffa), ("mistyrose", 0xffe4e1), ("moccasin", 0xffe4b5),
    ("navajowhite", 0xffdead), ("navy", 0x000080), ("oldlace", 0xfdf5e6), ("olive", 0x808000),
    ("olivedrab", 0x6b8e23), ("orange", 0xffa500), ("orangered", 0xff4500), ("orchid", 0xda70d6),
    ("palegoldenrod", 0xeee8aa), ("palegreen", 0x98fb98), ("paleturquoise", 0xafeeee), ("palevioletred", 0xdb7093),
    ("papayawhip", 0xffefd5), ("peachpuff", 0xffdab9), ("peru", 0xcd853f), ("pink", 0xffc0cb),
    ("plum", 0xdda0dd), ("powderblue", 0xb0e0e6), ("purple", 0x800080), ("rebeccapurple", 0x663399),
    ("red", 0xff0000), ("rosybrown", 0xbc8f8f), ("royalblue", 0x4169e1), ("saddlebrown", 0x8b4513),
    ("salmon", 0xfa8072), ("sandybrown", 0xf4a460), ("seagreen", 0x2e8b57), ("seashell", 0xfff5ee),
    ("sienna", 0xa0522d), ("silver", 0xc0c0c0), ("skyblue", 0x87ceeb), ("slateblue", 0x6a5acd),
    ("slategray", 0x708090), ("slategrey", 0x708090), ("snow", 0xfffafa), ("springgreen", 0x00ff7f),
    ("steelblue", 0x4682b4), ("tan", 0xd2b48c), ("teal", 0x008080), ("thistle", 0xd8bfd8),
    ("tomato", 0xff6347), ("turquoise", 0x40e0d0), ("violet", 0xee82ee), ("wheat", 0xf5deb3),
    ("white", 0xffffff), ("whitesmoke", 0xf5f5f5), ("yellow", 0xffff00), ("yellowgreen", 0x9acd32),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn c(text: &str) -> Color {
        parse(text).unwrap().unwrap()
    }

    #[test]
    fn the_forms_agree() {
        assert!(NAMES.windows(2).all(|w| w[0].0 < w[1].0));
        for text in [
            "<red>",
            "#f00",
            "rgb(255 0 0)",
            "rgb(255, 0, 0)",
            "hsl(0 100% 50%)",
        ] {
            assert!(c(text).same(&c("#ff0000")), "{text}");
        }
        assert_eq!(c("#ff0000").oklch_text(), "oklch(62.796% 0.25768 29.234)");
        // CSS gives red as these in CIE Lab and LCH under D50.
        for text in ["lab(54.29 80.8 69.89)", "lch(54.29 106.84 40.86)"] {
            assert_eq!(c(text).hex(), "#ff0000", "{text}");
        }
        assert_eq!(c("oklab(62.796% 0.22486 0.12585)").hex(), "#ff0000");
        assert_eq!(c("#11223344").hex(), "#11223344");
        assert_eq!(c("oklch(70% 0.15 30)").text(), "oklch(70% 0.15 30)");
    }

    #[test]
    fn ranges_are_checked() {
        let wrong = |t: &str| parse(t).unwrap().unwrap_err();
        assert!(wrong("oklch(1.2 0.1 30)").starts_with("lightness"));
        assert!(wrong("oklch(0.5 -0.1 30)").contains("chroma"));
        assert!(wrong("oklch(0.5 0.1 30 / 2)").starts_with("alpha"));
        assert!(parse("max(1 2 3)").is_none());
        assert!(parse("<1/3>").is_none());
        assert!(inferred("#123").is_none() && inferred("red").is_none());
        assert!(read("red").is_some());
    }

    #[test]
    fn a_wide_color_is_brought_into_srgb() {
        let wide = c("oklch(70% 0.4 150)");
        let mapped = c(&wide.hex());
        assert!((mapped.l - 0.7).abs() < 0.03 && (mapped.hue() - 150.0).abs() < 5.0);
        assert!((wide.chroma() - 0.4).abs() < 1e-9);
        assert_eq!(c("oklch(100% 0.4 150)").hex(), "#ffffff");
    }
}
