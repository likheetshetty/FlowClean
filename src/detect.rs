use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use image::{imageops, GrayImage, Luma};
#[derive(Clone, Copy, Debug)]
pub struct Area {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}
impl Area {
    pub fn normalized(self, w: usize, h: usize) -> [f32; 4] {
        [
            self.x as f32 / w as f32,
            self.y as f32 / h as f32,
            self.w as f32 / w as f32,
            self.h as f32 / h as f32,
        ]
    }
    pub fn from_norm(a: [f32; 4], w: usize, h: usize) -> Self {
        let x = ((a[0] * w as f32).round() as usize).min(w - 1);
        let y = ((a[1] * h as f32).round() as usize).min(h - 1);
        Self {
            x,
            y,
            w: ((a[2] * w as f32).round() as usize).clamp(1, w - x),
            h: ((a[3] * h as f32).round() as usize).clamp(1, h - y),
        }
    }
}
pub struct Found {
    pub area: Area,
    pub label: String,
    pub mask: Vec<bool>,
}
impl Found {
    pub fn manual(area: Area, label: &str) -> Self {
        Self {
            area,
            label: label.into(),
            mask: vec![true; area.w * area.h],
        }
    }
}
fn word() -> Option<GrayImage> {
    let bytes = std::fs::read("C:/Windows/Fonts/arial.ttf").ok()?;
    let f = FontRef::try_from_slice(&bytes).ok()?;
    let font = f.as_scaled(PxScale::from(90.));
    let mut im = GrayImage::new(240, 120);
    let mut x = 6.;
    for c in "Veo".chars() {
        let id = font.glyph_id(c);
        let g = f.outline_glyph(id.with_scale_and_position(font.scale(), point(x, 90.)))?;
        let b = g.px_bounds();
        g.draw(|i, j, v| {
            im.put_pixel(
                i + b.min.x as u32,
                j + b.min.y as u32,
                Luma([(255. * v) as u8]),
            )
        });
        x += font.h_advance(id);
    }
    let mut l = 240;
    let mut r = 0;
    let mut t = 120;
    let mut b = 0;
    for (x, y, p) in im.enumerate_pixels() {
        if p[0] > 90 {
            l = l.min(x);
            r = r.max(x);
            t = t.min(y);
            b = b.max(y)
        }
    }
    Some(imageops::crop_imm(&im, l, t, r - l + 1, b - t + 1).to_image())
}
fn shape(power: f32) -> GrayImage {
    GrayImage::from_fn(81, 81, |x, y| {
        let v = |a: u32| ((a as f32 - 40.) / 40.).abs().powf(power);
        Luma([if v(x) + v(y) <= 1.001 { 255 } else { 0 }])
    })
}
// Compare opposite sides of the expected boundary. Local differences
// suppress gradients, and the paired samples reject uniform bright areas.
pub fn search(gray: &[u8], w: usize, h: usize) -> Option<Found> {
    let scale = (w.min(h) as f32 / 540.).max(1.);
    let sw = (w as f32 / scale) as usize;
    let sh = (h as f32 / scale) as usize;
    if sw.min(sh) < 60 {
        return None;
    }
    let im = GrayImage::from_raw(w as u32, h as u32, gray.to_vec())?;
    let small = imageops::resize(&im, sw as u32, sh as u32, imageops::FilterType::Triangle);
    let data = small.as_raw();
    let mut templates = vec![shape(0.58), shape(0.71), shape(0.84)];
    if let Some(v) = word() {
        templates.push(v)
    }
    let mut best = 0.;
    let mut hit = None;
    for (kind, t) in templates.iter().enumerate() {
        let mut size = 9.0f32;
        while size <= (sw.min(sh) as f32 * 0.21).min(94.) {
            let b = size.round() as usize;
            size *= 1.135;
            let a = (b as f32 * t.width() as f32 / t.height() as f32).round() as usize;
            let pad = (b / 9).max(2);
            let tw = a + pad * 2;
            let th = b + pad * 2;
            if tw >= sw || th >= sh {
                continue;
            }
            let tmp = imageops::resize(t, a as u32, b as u32, imageops::FilterType::Triangle);
            let mut inside = vec![false; tw * th];
            for (x, y, p) in tmp.enumerate_pixels() {
                inside[(y as usize + pad) * tw + x as usize + pad] = p[0] > 95;
            }
            let mut pairs = Vec::new();
            for j in pad..th - pad {
                for i in pad..tw - pad {
                    let k = j * tw + i;
                    if !inside[k] {
                        continue;
                    }
                    for (dx, dy) in [(0, 1), (1, 0), (-1, 0), (0, -1)] {
                        let q = (k as isize + dy * tw as isize + dx) as usize;
                        if inside[q] {
                            continue;
                        }
                        let d = (pad as isize - 1).max(1);
                        let u = (k as isize - (dy * tw as isize + dx) * (d - 1)) as usize;
                        if !inside[u] {
                            continue;
                        }
                        let off = (j * sw + i) as isize;
                        let delta = dy * sw as isize + dx;
                        pairs.push(((off - delta * (d - 1)) as usize, (off + delta * d) as usize))
                    }
                }
            }
            if pairs.len() < 12 {
                continue;
            }
            let pairs: Vec<_> = (0..48).map(|i| pairs[i * pairs.len() / 48]).collect();
            let score = |x: usize, y: usize| {
                let k = y * sw + x;
                let mut sum = 0f32;
                let mut sq = 0f32;
                for &(u, v) in &pairs {
                    let diff = data[k + u] as f32 - data[k + v] as f32;
                    sum += diff;
                    sq += diff * diff
                }
                if sum < 48. * 14. {
                    0.
                } else {
                    sum / (48. * (sq + 48. * 36.)).sqrt()
                }
            };
            let step = (b / 15).max(1);
            let mx = (sw / 3).min(190).min(sw - tw);
            let my = (sh / 3).min(155).min(sh - th);
            for (lx, ly) in [
                (sw - tw - mx, sh - th - my),
                (0, sh - th - my),
                (sw - tw - mx, 0),
                (0, 0),
            ] {
                let mut local = (0., 0, 0);
                for y in (ly..=ly + my).step_by(step) {
                    for x in (lx..=lx + mx).step_by(step) {
                        let s = score(x, y);
                        if s > local.0 {
                            local = (s, x, y)
                        }
                    }
                }
                if local.0 < 0.31 {
                    continue;
                }
                for y in local.2.saturating_sub(step)..=(local.2 + step).min(sh - th) {
                    for x in local.1.saturating_sub(step)..=(local.1 + step).min(sw - tw) {
                        let s = score(x, y);
                        if s > best {
                            best = s;
                            hit = Some((x, y, tw, th, kind, inside.clone()));
                        }
                    }
                }
            }
        }
    }
    let (x, y, tw, th, kind, inside) = hit?;
    if best < 0.62 {
        return None;
    }
    let area = Area::from_norm(
        [
            x as f32 / sw as f32,
            y as f32 / sh as f32,
            tw as f32 / sw as f32,
            th as f32 / sh as f32,
        ],
        w,
        h,
    );
    let mut mask = vec![false; area.w * area.h];
    let d = (th / 13).max(2);
    for j in 0..area.h {
        for i in 0..area.w {
            let u = i * tw / area.w;
            let v = j * th / area.h;
            // Keep the thin tips in the matte, including pixels lost during downsampling.
            let tip = kind != 3 && (u.abs_diff(tw / 2) <= d || v.abs_diff(th / 2) <= d);
            mask[j * area.w + i] = tip
                || (v.saturating_sub(d)..=(v + d).min(th - 1)).any(|row| {
                    inside[row * tw + u.saturating_sub(d)..=row * tw + (u + d).min(tw - 1)]
                        .contains(&true)
                });
        }
    }
    Some(Found {
        area,
        mask,
        label: if kind == 3 {
            "Veo text"
        } else {
            "Four-point sparkle"
        }
        .into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sparkle_corners_and_clean_frames() {
        for (w, h, x, y, r) in [
            (720, 1280, 663, 1220, 24),
            (1280, 720, 50, 53, 18),
            (512, 512, 460, 44, 21),
            (540, 960, 42, 913, 17),
        ] {
            let mut gray: Vec<u8> = (0..w * h)
                .map(|i| {
                    (80. + 20. * (i as f32 % w as f32 / 25.).sin()
                        + 15. * ((i / w) as f32 / 21.).cos()) as u8
                })
                .collect();
            assert!(search(&gray, w, h).is_none());
            for j in y - r..=y + r {
                for i in x - r..=x + r {
                    let u = (i as f32 - x as f32).abs() / r as f32;
                    let v = (j as f32 - y as f32).abs() / r as f32;
                    if (1. - u).powi(2) + (1. - v).powi(2) > 1. {
                        let value = &mut gray[j * w + i];
                        *value = (*value as f32 * 0.55 + 255. * 0.45) as u8;
                    }
                }
            }
            let f = search(&gray, w, h).expect("missed sparkle");
            println!("{} {} {:?}", w, h, f.area);
            assert_eq!(f.label, "Four-point sparkle");
            assert!(
                (f.area.x + f.area.w / 2).abs_diff(x) < 5
                    && (f.area.y + f.area.h / 2).abs_diff(y) < 5
            );
        }
    }
}
