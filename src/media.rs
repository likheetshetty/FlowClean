use crate::{
    detect::{self, Area, Found},
    gpu::Gpu,
};
use anyhow::{ensure, Context, Result};
use image::{ImageFormat, RgbaImage};
use regex::Regex;
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
fn ff() -> Command {
    let path = std::env::current_exe()
        .unwrap()
        .with_file_name("ffmpeg.exe");
    let mut c = Command::new(if path.exists() { path } else { "ffmpeg".into() });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c.args(["-nostdin", "-hide_banner"]);
    c
}
pub struct Clip {
    pub path: PathBuf,
    pub w: usize,
    pub h: usize,
    pub samples: Vec<Vec<u8>>,
    fps: String,
    duration: f64,
    pub video: bool,
    bt709: bool,
}
impl Clip {
    pub fn open(path: &Path) -> Result<Self> {
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("mp4"))
        {
            let photo = image::open(path)?.to_rgba8();
            let (w, h) = photo.dimensions();
            return Ok(Self {
                path: path.into(),
                w: w as usize,
                h: h as usize,
                samples: vec![photo.into_raw()],
                fps: String::new(),
                duration: 0.,
                video: false,
                bt709: false,
            });
        }
        let out = ff()
            .arg("-i")
            .arg(path)
            .args([
                "-vf",
                "showinfo",
                "-frames:v",
                "1",
                "-an",
                "-f",
                "null",
                "-",
            ])
            .output()
            .context("Install FFmpeg beside FlowClean for MP4 support")?;
        let log = String::from_utf8_lossy(&out.stderr);
        let video = log
            .lines()
            .find(|l| l.contains("Video:"))
            .context("No video track")?;
        ensure!(
            Regex::new(r"\byuv420p\b")?.is_match(video)
                && !log.contains("rotation of")
                && !video.contains("bt2020"),
            "Use a non-rotated 8-bit SDR 4:2:0 MP4."
        );
        let dims = Regex::new(r" (\d+)x(\d+)[ ,]")?
            .captures(video)
            .context("Unknown video dimensions")?;
        let (w, h) = (dims[1].parse::<usize>()?, dims[2].parse::<usize>()?);
        let fps = Regex::new(r"frame_rate: (\d+/\d+)")?
            .captures(&log)
            .context("Unknown frame rate")?[1]
            .to_owned();
        let d = Regex::new(r"Duration: (\d+):(\d+):([\d.]+)")?
            .captures(&log)
            .context("Unknown duration")?;
        let duration =
            d[1].parse::<f64>()? * 3600. + d[2].parse::<f64>()? * 60. + d[3].parse::<f64>()?;
        let mut samples = vec![];
        for i in 0..7 {
            let r = ff()
                .args([
                    "-v",
                    "error",
                    "-ss",
                    &format!("{:.5}", duration * i as f64 / 7.),
                    "-i",
                ])
                .arg(path)
                .args([
                    "-frames:v",
                    "1",
                    "-pix_fmt",
                    "yuv420p",
                    "-f",
                    "rawvideo",
                    "-",
                ])
                .output()?;
            if r.stdout.len() == w * h * 3 / 2 {
                samples.push(r.stdout)
            }
        }
        ensure!(!samples.is_empty(), "Could not decode frames");
        Ok(Self {
            w,
            h,
            path: path.into(),
            fps,
            duration,
            video: true,
            samples,
            bt709: video.contains("bt709"),
        })
    }
    pub fn mid(&self) -> &[u8] {
        &self.samples[self.samples.len() / 2]
    }
    fn luma(&self, buf: &[u8], i: usize) -> u8 {
        if self.video {
            buf[i]
        } else {
            let c = &buf[i * 4..];
            ((c[0] as u32 * 77 + c[1] as u32 * 150 + c[2] as u32 * 29) / 256) as u8
        }
    }
    pub fn auto(&self) -> Option<Found> {
        let mean: Vec<u8> = (0..self.w * self.h)
            .map(|i| {
                (self
                    .samples
                    .iter()
                    .map(|s| self.luma(s, i) as usize)
                    .sum::<usize>()
                    / self.samples.len()) as u8
            })
            .collect();
        detect::search(&mean, self.w, self.h)
    }
    pub fn rgba(&self, buf: &[u8]) -> RgbaImage {
        if !self.video {
            return RgbaImage::from_raw(self.w as u32, self.h as u32, buf.to_vec()).unwrap();
        }
        RgbaImage::from_fn(self.w as u32, self.h as u32, |x, y| {
            let i = x as usize + y as usize * self.w;
            let j = self.w * self.h + (y as usize / 2) * self.w / 2 + x as usize / 2;
            let l = 1.164 * (buf[i] as f32 - 16.);
            let u = buf[j] as f32 - 128.;
            let v = buf[j + self.w * self.h / 4] as f32 - 128.;
            let (r, g, b) = if self.bt709 {
                (l + 1.793 * v, l - 0.213 * u - 0.533 * v, l + 2.112 * u)
            } else {
                (l + 1.596 * v, l - 0.392 * u - 0.813 * v, l + 2.017 * u)
            };
            image::Rgba([r as u8, g as u8, b as u8, 255])
        })
    }
    pub fn plan(&self, gpu: &Gpu, f: &Found, fill: bool) -> Result<Plan> {
        let Area { x, y, w, h } = f.area;
        ensure!(
            w >= 3 && h >= 3 && w * h < self.w * self.h / 3 && w.min(h) < 510 && w * h < 2500000,
            "Draw a smaller, tighter box around the logo."
        );
        let l = x.saturating_sub(10) & !1;
        let t = y.saturating_sub(10) & !1;
        let rw = (x + w + 11).min(self.w + 1) & !1;
        let rh = (y + h + 11).min(self.h + 1) & !1;
        let width = rw.min(self.w) - l;
        let height = rh.min(self.h) - t;
        let mut a = vec![0.; width * height];
        for j in 0..h {
            for i in 0..w {
                if f.mask[j * w + i] {
                    a[(y + j - t) * width + x + i - l] = -1.
                }
            }
        }
        let mut method = "GPU fill";
        if !fill {
            let mut estimates = vec![Vec::new(); a.len()];
            let white = if self.video { 235. } else { 255. };
            for s in &self.samples {
                let input: Vec<_> = (0..a.len())
                    .map(|i| self.luma(s, (t + i / width) * self.w + l + i % width))
                    .collect();
                let bg = gpu.run(&input, &a, width, white)?;
                for i in 0..a.len() {
                    let b = bg[i] as f32;
                    if a[i] != 0. && b < white - 28. {
                        estimates[i].push((input[i] as f32 - b) / (white - b))
                    }
                }
            }
            let mut weights = vec![0.; a.len()];
            for (i, values) in estimates.iter_mut().enumerate() {
                if values.len() < self.samples.len().min(3) {
                    continue;
                }
                values.sort_by(f32::total_cmp);
                let v = values[values.len() / 2];
                if v > 0.065
                    && values.iter().filter(|&&z| (z - v).abs() < 0.2).count() * 2 >= values.len()
                {
                    weights[i] = v.min(1.)
                }
            }
            if weights.iter().filter(|&&v| v > 0.).count() > (w * h / 45).max(4) {
                a = weights;
                method = "Reverse alpha"
            }
        }
        let mut parts = vec![];
        for c in 0..3 {
            let sub = if self.video && c > 0 { 2 } else { 1 };
            let offset = if self.video {
                [0, self.w * self.h, 5 * self.w * self.h / 4][c]
            } else {
                c
            };
            let stride = if self.video { 1 } else { 4 };
            let pw = width / sub;
            let mut indices = vec![];
            let mut alpha = vec![];
            for j in 0..height / sub {
                for i in 0..pw {
                    let idx = (j * sub) * width + i * sub;
                    alpha.push(if sub == 1 {
                        a[idx]
                    } else {
                        (a[idx] + a[idx + 1] + a[idx + width] + a[idx + width + 1]) / 4.
                    });
                    indices.push(offset + stride * ((t / sub + j) * (self.w / sub) + l / sub + i));
                }
            }
            parts.push(Part {
                indices,
                alpha,
                width: pw,
                white: if self.video {
                    [235., 128., 128.][c]
                } else {
                    255.
                },
            })
        }
        Ok(Plan { parts, method })
    }
    pub fn export(
        &self,
        plan: &Plan,
        gpu: &Gpu,
        lossless: bool,
        progress: impl Fn(f32),
    ) -> Result<PathBuf> {
        let ext = if self.video { "mp4" } else { "png" };
        let stem = self.path.file_stem().unwrap().to_string_lossy();
        let tag = if self.video && lossless {
            "lossless"
        } else {
            "clean"
        };
        let target = (0..10000)
            .map(|i| {
                self.path.with_file_name(format!(
                    "{stem} - {tag}{}.{ext}",
                    if i == 0 {
                        String::new()
                    } else {
                        format!(" ({i})")
                    }
                ))
            })
            .find(|p| !p.exists())
            .context("Too many copies")?;
        if !self.video {
            let mut raw = self.mid().to_vec();
            plan.apply(gpu, &mut raw)?;
            let mut file = std::fs::File::create_new(&target)?;
            self.rgba(&raw).write_to(&mut file, ImageFormat::Png)?;
            return Ok(target);
        }
        let mut encode = ff();
        encode
            .args([
                "-n",
                "-v",
                "error",
                "-xerror",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "yuv420p",
                "-s",
                &format!("{}x{}", self.w, self.h),
                "-framerate",
                &self.fps,
                "-i",
                "-",
                "-i",
            ])
            .arg(&self.path)
            .args(["-map", "0:v", "-map", "1:a?", "-c:a", "copy"]);
        if gpu.name.to_lowercase().contains("nvidia") {
            encode.args(["-c:v", "h264_nvenc", "-preset", "p5"]);
            if lossless {
                encode.args(["-tune", "lossless", "-rc", "constqp", "-qp", "0"]);
            } else {
                encode.args(["-profile:v", "high", "-rc", "vbr", "-cq", "15", "-b:v", "0"]);
            }
        } else {
            encode.args(["-c:v", "libx264", "-crf", if lossless { "0" } else { "15" }]);
        }
        if self.bt709 {
            encode.args([
                "-colorspace",
                "bt709",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
            ]);
        }
        let mut dec = ff()
            .args(["-v", "error", "-xerror", "-i"])
            .arg(&self.path)
            .args([
                "-map",
                "0:v:0",
                "-fps_mode",
                "passthrough",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "rawvideo",
                "-",
            ])
            .stdout(Stdio::piped())
            .spawn()?;
        let mut enc = encode
            .args(["-movflags", "+faststart"])
            .arg(&target)
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut raw = vec![0; self.w * self.h * 3 / 2];
        let mut count = 0;
        let (num, den) = self.fps.split_once('/').unwrap();
        let expected = self.duration * num.parse::<f64>()? / den.parse::<f64>()?;
        let job = (|| -> Result<()> {
            let mut stdout = dec.stdout.take().unwrap();
            let mut stdin = enc.stdin.take().unwrap();
            while stdout.read(&mut raw[..1])? > 0 {
                stdout.read_exact(&mut raw[1..])?;
                plan.apply(gpu, &mut raw)?;
                stdin.write_all(&raw)?;
                count += 1;
                if count % 6 == 0 {
                    progress((count as f64 / expected).min(0.99) as f32);
                }
            }
            Ok(())
        })();
        if job.is_err() {
            let _ = dec.kill();
        }
        let ok = dec.wait()?.success();
        let out = enc.wait_with_output()?;
        ensure!(
            out.status.success(),
            "Encoding failed. {}",
            String::from_utf8_lossy(&out.stderr)
                .chars()
                .take(220)
                .collect::<String>()
        );
        job?;
        ensure!(
            ok && count > 0,
            "Incomplete decode. Discard the partial output."
        );
        Ok(target)
    }
}
struct Part {
    indices: Vec<usize>,
    alpha: Vec<f32>,
    width: usize,
    white: f32,
}
pub struct Plan {
    parts: Vec<Part>,
    pub method: &'static str,
}
impl Plan {
    pub fn apply(&self, gpu: &Gpu, buf: &mut [u8]) -> Result<()> {
        for p in &self.parts {
            let input: Vec<_> = p.indices.iter().map(|&i| buf[i]).collect();
            let out = gpu.run(&input, &p.alpha, p.width, p.white)?;
            for (&idx, v) in p.indices.iter().zip(out) {
                buf[idx] = v;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    #[ignore = "Requires a GPU and a local input path"]
    fn local_export() -> Result<()> {
        let path = PathBuf::from(std::env::var_os("FLOWCLEAN_FIXTURE").unwrap());
        let c = Clip::open(&path)?;
        let g = Gpu::new()?;
        let f = c.auto().expect("no detection");
        println!("{} {} {:?}", g.name, f.label, f.area);
        let p = c.plan(&g, &f, false)?;
        let output = c.export(&p, &g, false, |_| {})?;
        let other = Clip::open(&output)?;
        assert_eq!((other.w, other.h), (c.w, c.h));
        assert_ne!(other.mid(), c.mid());
        println!("{} {}", p.method, output.display());
        Ok(())
    }
}
