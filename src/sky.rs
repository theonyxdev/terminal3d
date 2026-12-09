//! The sky around the model: a panorama from a Radiance .hdr file (the format free HDRIs come in), read without
//! libraries. Each empty pixel looks along its ray, and the panorama gives the colour in that direction.
use crate::math::{V3, dot};
use crate::screen::Rgb;
use std::f32::consts::{PI, TAU};

#[derive(Debug)]
/// A panorama: every direction around us, w x h pixels.
pub struct Sky {
    pub name: String,
    pub w: usize,
    pub h: usize,
    pub id: u32, // a new number for every sky loaded, so a kept picture of the old one is not reused
    shown: Vec<V3>, // the same as screen colours 0..255, worked out once: the filmic curve costs more than the lookup
    pub sun: V3,    // towards the main light (the sun, a window, a lamp), never lower than 35 degrees: for shadows
    pub sharp: f32, // 0 = light from everywhere (overcast, soft shadows) .. 1 = one bright spot (sun, hard shadows)
    exposure: f32,  // light -> screen, the same for the sky and for the model it lights
    glow: [V3; 9],  // the light falling on a surface, as 9 numbers per colour (see `glow`)
    curve: Vec<f32>, // the filmic curve, worked out for 4096 levels of light (see `screen`)
}

const MAX_WIDTH: usize = 2048; // bigger panoramas are shrunk: the terminal cannot show more, memory can

impl Sky {
    /// The screen colour seen along direction d (any length): the panorama wrapped around us, its top row overhead.
    pub fn colour(&self, d: V3) -> Rgb {
        let d = d.map(|c| c / dot(d, d).sqrt());
        let u = 0.5 + d[0].atan2(-d[2]) / TAU; // around: 0..1
        let v = d[1].clamp(-1.0, 1.0).acos() / PI; // from straight up (0) to straight down (1)
        sample(&self.shown, self.w, self.h, u * self.w as f32 - 0.5, v * self.h as f32 - 0.5).map(|c| (c + 0.5) as u8)
    }

    /// How much light a matte surface facing direction n (unit length) sends back, per unit of its own colour,
    /// already exposed like the sky: the panorama's light from the whole half of the world in front of it, each
    /// direction counted by how straight it falls on the surface.
    pub fn light_on(&self, n: V3) -> V3 {
        let basis = harmonics(n);
        [0, 1, 2].map(|c| self.exposure * (0..9).map(|i| self.glow[i][c] * basis[i]).sum::<f32>().max(0.0))
    }

    /// Exposed light -> a screen colour 0..1, through the same filmic curve as the sky (looked up, not computed).
    pub fn screen(&self, light: V3) -> V3 {
        light.map(|x| self.curve[((x.max(0.0) / CURVE_TOP).sqrt().min(1.0) * (CURVE - 1) as f32) as usize])
    }
}

const CURVE: usize = 4096;
const CURVE_TOP: f32 = 16.0; // brighter than this is white anyway

/// The first 9 spherical harmonics at direction d: the smooth patterns a sphere of light is broken into, like a sound
/// into its lowest tones. 9 are enough for how a matte surface is lit (Ramamoorthi and Hanrahan, 2001).
fn harmonics([x, y, z]: V3) -> [f32; 9] {
    [
        0.282_095,
        0.488_603 * y,
        0.488_603 * z,
        0.488_603 * x,
        1.092_548 * x * y,
        1.092_548 * y * z,
        0.315_392 * (3.0 * z * z - 1.0),
        1.092_548 * x * z,
        0.546_274 * (x * x - y * y),
    ]
}

/// The panorama's light in 9 numbers per colour, ready for `light_on`: how much of each harmonic the sky holds,
/// times how a matte surface blurs it (pi, 2pi/3, pi/4 for the three bands), over pi (light in -> light out).
fn glow(light: &[V3], w: usize, h: usize) -> [V3; 9] {
    let mut sum = [[0.0f32; 3]; 9];
    for (i, p) in light.iter().enumerate() {
        let (u, v) = (((i % w) as f32 + 0.5) / w as f32, ((i / w) as f32 + 0.5) / h as f32);
        let (theta, phi) = (v * PI, (u - 0.5) * TAU);
        let d = [theta.sin() * phi.sin(), theta.cos(), -theta.sin() * phi.cos()]; // as `colour` reads the panorama
        let area = (TAU / w as f32) * (PI / h as f32) * theta.sin(); // the bit of sky one pixel covers
        for (k, y) in harmonics(d).into_iter().enumerate() {
            sum[k] = [0, 1, 2].map(|c| sum[k][c] + p[c] * y * area);
        }
    }
    let band = [PI, 2.0 * PI / 3.0, 2.0 * PI / 3.0, 2.0 * PI / 3.0, PI / 4.0, PI / 4.0, PI / 4.0, PI / 4.0, PI / 4.0];
    std::array::from_fn(|k| sum[k].map(|s| s * band[k] / PI))
}

/// A w x h panorama between pixels: the four nearest, blended (it wraps around left-right).
fn sample(pixels: &[V3], w: usize, h: usize, x: f32, y: f32) -> V3 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let col = |x: f32| (x as i64).rem_euclid(w as i64) as usize;
    let row = |y: f32| (y.max(0.0) as usize).min(h - 1);
    let at = |x: f32, y: f32| pixels[row(y) * w + col(x)];
    let (a, b, c, d) = (at(x0, y0), at(x0 + 1.0, y0), at(x0, y0 + 1.0), at(x0 + 1.0, y0 + 1.0));
    [0, 1, 2].map(|k| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy)
}

/// Linear light -> a screen colour 0..255: a filmic curve (bright skies roll off instead of clipping), then gamma.
fn tone(light: V3) -> V3 {
    light.map(|x| {
        let x = x.max(0.0);
        let film = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14); // the ACES curve, Narkowicz's fit
        film.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0
    })
}

/// Reads a Radiance .hdr panorama: a text header, a blank line, `-Y height +X width`, then rows of pixels as
/// red, green, blue and a shared exponent (RGBE), each row usually run-length packed channel by channel.
pub fn load_hdr(path: &str) -> Result<Sky, String> {
    let bytes = std::fs::read(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("{path}: no such file"),
        _ => format!("{path}: {e}"),
    })?;
    let bad = |what: &str| format!("{path}: not a readable .hdr ({what})");
    if !bytes.starts_with(b"#?") {
        return Err(bad("no #?RADIANCE header"));
    }
    // the header ends with a blank line; the next line is the size
    let end = bytes.windows(2).position(|w| w == b"\n\n").ok_or_else(|| bad("no end of header"))? + 2;
    let header = String::from_utf8_lossy(&bytes[..end]);
    if header.lines().any(|l| l.starts_with("FORMAT=") && l != "FORMAT=32-bit_rle_rgbe") {
        return Err(bad("only RGBE is read, not XYZE"));
    }
    let size_end = end + bytes[end..].iter().position(|&b| b == b'\n').ok_or_else(|| bad("no size"))?;
    let size = String::from_utf8_lossy(&bytes[end..size_end]);
    let (h, w) = match size.split_whitespace().collect::<Vec<_>>()[..] {
        ["-Y", h, "+X", w] => (h.parse::<usize>().map_err(|_| bad("size"))?, w.parse::<usize>().map_err(|_| bad("size"))?),
        _ => return Err(bad("only top-to-bottom, left-to-right panoramas are read")),
    };
    if w == 0 || h == 0 {
        return Err(bad("empty"));
    }
    let mut data = &bytes[size_end + 1..];
    let mut rgbe = vec![[0u8; 4]; w * h];
    for row in rgbe.chunks_mut(w) {
        data = read_row(data, row).ok_or_else(|| bad("the file ends early"))?;
    }
    let light: Vec<V3> = rgbe
        .iter()
        .map(|&[r, g, b, e]| if e == 0 { [0.0; 3] } else { [r, g, b].map(|m| m as f32 * 2f32.powi(e as i32 - 136)) })
        .collect();
    let (light, w, h) = shrink(light, w, h);
    let name = std::path::Path::new(path).file_stem().map_or(path.into(), |s| s.to_string_lossy().into_owned());
    let glow = glow(&light, w, h);
    let exposure = metered(&glow);
    let shown = light.iter().map(|p| tone(p.map(|c| c * exposure))).collect();
    let (sun, sharp) = main_light(&light, w, h);
    let curve = (0..CURVE).map(|i| tone([CURVE_TOP * (i as f32 / (CURVE - 1) as f32).powi(2); 3])[0] / 255.0).collect();
    static LOADED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let id = LOADED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    Ok(Sky { name, w, h, id, shown, sun, sharp, exposure, glow, curve })
}

/// One row of pixels. Returns what is left of the data after it.
fn read_row<'a>(mut data: &'a [u8], row: &mut [[u8; 4]]) -> Option<&'a [u8]> {
    let w = row.len();
    // a packed row starts with 2, 2 and its width; anything else is plain RGBE, 4 bytes a pixel
    if !(8..0x8000).contains(&w) || data.len() < 4 || data[..2] != [2, 2] || (data[2] as usize) << 8 | data[3] as usize != w {
        for px in row.iter_mut() {
            *px = data.get(..4)?.try_into().ok()?;
            data = &data[4..];
        }
        return Some(data);
    }
    data = &data[4..];
    for channel in 0..4 {
        let mut x = 0;
        while x < w {
            let count = *data.first()? as usize;
            if count > 128 {
                // a run: one byte, count - 128 times
                let (n, value) = (count - 128, *data.get(1)?);
                row.get_mut(x..x + n)?.iter_mut().for_each(|px| px[channel] = value);
                (x, data) = (x + n, &data[2..]);
            } else {
                // count bytes as they are
                let values = data.get(1..1 + count)?;
                row.get_mut(x..x + count)?.iter_mut().zip(values).for_each(|(px, &v)| px[channel] = v);
                (x, data) = (x + count, &data[1 + count..]);
            }
            if count == 0 {
                return None; // a broken file: no progress
            }
        }
    }
    Some(data)
}

/// Halves the panorama until it is at most MAX_WIDTH wide, each new pixel the average of four.
fn shrink(mut light: Vec<V3>, mut w: usize, mut h: usize) -> (Vec<V3>, usize, usize) {
    while w > MAX_WIDTH && h >= 2 {
        let (w2, h2) = (w / 2, h / 2);
        light = (0..w2 * h2)
            .map(|i| {
                let (x, y) = (2 * (i % w2), 2 * (i / w2));
                let px = [light[y * w + x], light[y * w + x + 1], light[(y + 1) * w + x], light[(y + 1) * w + x + 1]];
                [0, 1, 2].map(|k| px.iter().map(|p| p[k]).sum::<f32>() / 4.0)
            })
            .collect();
        (w, h) = (w2, h2);
    }
    (light, w, h)
}

/// Where the main light comes from: the average direction of the upper half of the panorama, each pixel counted by
/// its brightness squared (so the sun outweighs a bright sky), and how much of the light comes from that one side.
fn main_light(light: &[V3], w: usize, h: usize) -> (V3, f32) {
    let (mut sum, mut total) = ([0.0f32; 3], 0.0f32);
    for (i, p) in light.iter().enumerate().take(w * h / 2) {
        let (u, v) = (((i % w) as f32 + 0.5) / w as f32, ((i / w) as f32 + 0.5) / h as f32);
        let (theta, phi) = (v * PI, (u - 0.5) * TAU);
        let d = [theta.sin() * phi.sin(), theta.cos(), -theta.sin() * phi.cos()]; // as `colour` reads the panorama
        let lum = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
        let weight = lum * lum * theta.sin(); // rows near the top are squeezed: they cover less of the sky
        sum = [0, 1, 2].map(|k| sum[k] + weight * d[k]);
        total += weight;
    }
    let len = dot(sum, sum).sqrt();
    if total <= 0.0 || len <= 0.0 {
        return ([0.0, 1.0, 0.0], 0.0);
    }
    let sharp = (len / total).clamp(0.0, 1.0);
    let d = sum.map(|c| c / len);
    let lowest = 35f32.to_radians().sin(); // a sun at the horizon would throw shadows off the floor
    let side = (d[0] * d[0] + d[2] * d[2]).sqrt().max(1e-6);
    let up = d[1].max(lowest);
    let k = (1.0 - up * up).sqrt() / side;
    ([d[0] * k, up, d[2] * k], sharp)
}

/// How much to brighten or dim the panorama, metered on the model as a photographer meters on the subject: a white
/// surface standing in the scene, facing any way around or up, comes out a light grey. The sky follows: a night lit by
/// lamps stays dark around a lit figure, instead of the figure burning white in a brightened night.
fn metered(glow: &[V3; 9]) -> f32 {
    let around = [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]];
    let falls: Vec<f32> = around
        .iter()
        .map(|&n| {
            let basis = harmonics(n);
            let e = [0, 1, 2].map(|c| (0..9).map(|i| glow[i][c] * basis[i]).sum::<f32>().max(0.0));
            0.2126 * e[0] + 0.7152 * e[1] + 0.0722 * e[2]
        })
        .collect();
    // halfway between the average and the brightest side: a lamp from one side must not burn that side white
    let mean = falls.iter().sum::<f32>() / falls.len() as f32;
    let falls = (mean + falls.iter().fold(0.0f32, |a, &b| a.max(b))) / 2.0;
    if falls > 0.0 { (0.8 / falls).clamp(0.02, 50.0) } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hdr(body: &[u8], size: &str) -> Result<Sky, String> {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("terminal3d-test-{}-{n}.hdr", std::process::id()));
        let mut file = format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n{size}\n").into_bytes();
        file.extend(body);
        std::fs::write(&path, file).unwrap();
        let sky = load_hdr(path.to_str().unwrap());
        std::fs::remove_file(path).unwrap();
        sky
    }

    #[test]
    fn plain_and_packed_rows_give_the_same_light() {
        // 8 x 1: plain RGBE, every pixel (128, 64, 0) x 2^(129-136) = (1, 0.5, 0)
        let plain: Vec<u8> = (0..8).flat_map(|_| [128, 64, 0, 129]).collect();
        // the same row packed: per channel a run of 8 (136 = 128 + 8), except blue as 8 literal zeros
        let mut packed = vec![2, 2, 0, 8, 136, 128, 136, 64, 8];
        packed.extend([0; 8]);
        packed.extend([136, 129]);
        let (a, b) = (hdr(&plain, "-Y 1 +X 8").unwrap(), hdr(&packed, "-Y 1 +X 8").unwrap());
        assert_eq!(b.shown, a.shown);
        let [r, g, b] = a.shown[0];
        assert!(a.shown.iter().all(|p| *p == a.shown[0]) && r > g && g > b && b == 0.0, "{:?}", a.shown[0]);
    }

    #[test]
    fn broken_files_are_errors_not_crashes() {
        assert!(hdr(&[2, 2, 0, 8, 200], "-Y 1 +X 8").unwrap_err().contains("ends early"));
        assert!(hdr(&[], "+Y 1 +X 8").unwrap_err().contains("top-to-bottom"));
        assert!(load_hdr("no/such/sky.hdr").unwrap_err().contains("no such file"));
    }

    #[test]
    fn a_surface_is_lit_by_the_sky_it_faces() {
        // 8 x 2: a bright top half, a black bottom half: facing up gets the most light, facing down almost none
        let mut body: Vec<u8> = (0..8).flat_map(|_| [128, 128, 128, 129]).collect();
        body.extend((0..8).flat_map(|_| [0, 0, 0, 0]));
        let sky = hdr(&body, "-Y 2 +X 8").unwrap();
        let (up, side, down) = (sky.light_on([0.0, 1.0, 0.0])[0], sky.light_on([1.0, 0.0, 0.0])[0], sky.light_on([0.0, -1.0, 0.0])[0]);
        assert!(up > side && side > down && down < 0.15 * up, "{up} {side} {down}");
        // a uniform sky of light 1 lights a white surface to 1 (light in = light out), whichever way it faces
        let even = hdr(&(0..64 * 32).flat_map(|_| [128, 128, 128, 129]).collect::<Vec<u8>>(), "-Y 32 +X 64").unwrap();
        for n in [[0.0, 1.0, 0.0], [0.0, 0.0, -1.0], [0.6, -0.8, 0.0]] {
            let lit = even.light_on(n)[1] / even.exposure;
            assert!((lit - 1.0).abs() < 0.05, "{n:?} {lit}");
        }
    }

    #[test]
    fn up_is_the_top_row_and_down_the_bottom() {
        // 8 x 2: a red top row, a blue bottom row
        let mut body: Vec<u8> = (0..8).flat_map(|_| [128, 0, 0, 129]).collect();
        body.extend((0..8).flat_map(|_| [0, 0, 128, 129]));
        let sky = hdr(&body, "-Y 2 +X 8").unwrap();
        let (up, down) = (sky.colour([0.0, 1.0, 0.0]), sky.colour([0.0, -1.0, 0.0]));
        assert!(up[0] > 200 && up[2] < 20 && down[2] > 200 && down[0] < 20, "{up:?} {down:?}");
    }
}
