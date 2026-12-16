#![windows_subsystem = "windows"]
mod detect;
mod gpu;
mod media;
use anyhow::Result;
use detect::{Area, Found};
use eframe::egui::{self, Color32 as Color, Pos2, Rect, RichText as Text, TextureHandle, Vec2};
use gpu::Gpu;
use media::{Clip, Plan};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    thread,
};
const MINT: Color = Color::from_rgb(109, 237, 192);
const INK: Color = Color::from_rgb(14, 19, 24);
const PANEL: Color = Color::from_rgb(24, 31, 38);
const MUTED: Color = Color::from_rgb(162, 177, 190);
enum Task {
    Open(PathBuf),
    Select(Option<[f32; 4]>, bool),
    Save(bool),
}
struct Preview {
    original: image::RgbaImage,
    clean: image::RgbaImage,
    area: Option<[f32; 4]>,
    note: String,
    video: bool,
    name: String,
    gpu: String,
}
enum Event {
    Ready(Preview),
    Progress(f32),
    Saved(PathBuf),
    Error(String),
}
fn worker(rx: Receiver<Task>, tx: Sender<Event>) {
    let mut clip = None;
    let mut plan: Option<Plan> = None;
    let mut gpu = None;
    for task in rx {
        let work = (|| -> Result<Event> {
            if gpu.is_none() {
                gpu = Some(Gpu::new()?);
            }
            let g = gpu.as_ref().unwrap();
            if let Task::Save(lossless) = task {
                let c: &Clip = clip.as_ref().unwrap();
                return Ok(Event::Saved(c.export(
                    plan.as_ref().unwrap(),
                    g,
                    lossless,
                    |v| {
                        let _ = tx.send(Event::Progress(v));
                    },
                )?));
            }
            let (custom, fill) = match task {
                Task::Open(path) => {
                    clip = Some(Clip::open(&path)?);
                    (None, false)
                }
                Task::Select(s, f) => (s, f),
                _ => unreachable!(),
            };
            let c = clip.as_ref().unwrap();
            let found = if let Some(a) = custom {
                Some(Found::manual(Area::from_norm(a, c.w, c.h), "Selected area"))
            } else {
                c.auto()
            };
            let mut raw = c.mid().to_vec();
            let mut note =
                "No confident match. Draw around the logo or use your saved area.".to_string();
            plan = None;
            if let Some(ref f) = found {
                let p = c.plan(g, f, fill)?;
                p.apply(g, &mut raw)?;
                note = format!("{}  /  {}", f.label, p.method);
                plan = Some(p);
            }
            Ok(Event::Ready(Preview {
                original: c.rgba(c.mid()),
                clean: c.rgba(&raw),
                area: found.map(|f| f.area.normalized(c.w, c.h)),
                note,
                video: c.video,
                name: c.path.file_name().unwrap().to_string_lossy().into(),
                gpu: g.name.clone(),
            }))
        })();
        if tx
            .send(work.unwrap_or_else(|e| Event::Error(format!("{e:#}"))))
            .is_err()
        {
            break;
        }
    }
}
fn prefs() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("FlowClean")
        .join("area.txt")
}
fn texture(ctx: &egui::Context, img: &image::RgbaImage) -> TextureHandle {
    let thumb = image::imageops::thumbnail(img, img.width().min(2000), img.height().min(2000));
    ctx.load_texture(
        "preview",
        egui::ColorImage::from_rgba_unmultiplied(
            [thumb.width() as usize, thumb.height() as usize],
            &thumb,
        ),
        Default::default(),
    )
}
struct App {
    tx: Sender<Task>,
    rx: Receiver<Event>,
    busy: bool,
    progress: f32,
    info: String,
    preview: Option<Preview>,
    pics: Vec<TextureHandle>,
    manual: Option<[f32; 4]>,
    saved: Option<[f32; 4]>,
    output: Option<PathBuf>,
    lossless: bool,
    fill: bool,
    after: bool,
    start: Option<Pos2>,
    failed: bool,
}
fn button(ui: &mut egui::Ui, name: &str, primary: bool, width: f32) -> bool {
    let text = Text::new(name)
        .size(15.)
        .strong()
        .color(if primary { INK } else { Color::WHITE });
    ui.add_sized(
        [width, 41.],
        egui::Button::new(text).corner_radius(9.).fill(if primary {
            MINT
        } else {
            Color::from_rgb(43, 55, 65)
        }),
    )
    .clicked()
}
fn sparkle(p: &egui::Painter, c: Pos2, r: f32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(c, INK);
    for i in 0..64 {
        let t = i as f32 * std::f32::consts::TAU / 64.;
        mesh.colored_vertex(c + Vec2::new(t.cos().powi(3), t.sin().powi(3)) * r, INK);
        mesh.add_triangle(0, i + 1, (i + 1) % 64 + 1);
    }
    p.add(mesh);
}
fn label(ui: &mut egui::Ui, s: &str) {
    ui.label(Text::new(s).size(13.).color(MUTED));
}
impl App {
    fn new() -> Self {
        let (tx, jobs) = mpsc::channel();
        let (out, rx) = mpsc::channel();
        thread::spawn(move || {
            let errors = out.clone();
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| worker(jobs, out))).is_err()
            {
                let _ = errors.send(Event::Error(
                    "GPU worker stopped. Restart FlowClean and check graphics support.".into(),
                ));
            }
        });
        let saved = std::fs::read_to_string(prefs()).ok().and_then(|s| {
            s.split_whitespace()
                .filter_map(|x| x.parse::<f32>().ok())
                .collect::<Vec<_>>()
                .try_into()
                .ok()
        });
        let mut app = Self {
            tx,
            rx,
            busy: false,
            progress: 0.,
            info: "Drop a photo or video into the workspace.".into(),
            preview: None,
            pics: vec![],
            manual: None,
            saved,
            output: None,
            lossless: false,
            fill: false,
            after: false,
            start: None,
            failed: false,
        };
        if let Some(path) = std::env::args_os().nth(1) {
            app.open(path.into())
        }
        app
    }
    fn send(&mut self, t: Task) {
        self.busy = true;
        self.output = None;
        self.failed = false;
        self.progress = 0.;
        self.info = match t {
            Task::Open(_) => "Checking all four corners…",
            Task::Save(_) => "Exporting beside the original…",
            _ => "Updating repair…",
        }
        .into();
        if self.tx.send(t).is_err() {
            self.busy = false;
            self.failed = true;
            self.info = "GPU worker stopped. Restart FlowClean.".into()
        }
    }
    fn open(&mut self, path: PathBuf) {
        self.manual = None;
        self.fill = false;
        self.after = false;
        self.preview = None;
        self.pics.clear();
        self.send(Task::Open(path))
    }
    fn choose(&mut self, video: bool) {
        let dialog = rfd::FileDialog::new();
        let dialog = if video {
            dialog.add_filter("Video", &["mp4"])
        } else {
            dialog.add_filter("Photo", &["png", "jpg", "jpeg", "webp"])
        };
        if let Some(p) = dialog.pick_file() {
            self.open(p)
        }
    }
    fn select(&mut self, area: Option<[f32; 4]>) {
        self.manual = area;
        self.after = false;
        self.send(Task::Select(area, self.fill))
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        while let Ok(e) = self.rx.try_recv() {
            ctx.request_repaint();
            self.busy = false;
            match e {
                Event::Progress(v) => {
                    self.progress = v;
                    self.busy = true
                }
                Event::Ready(p) => {
                    self.info = p.note.clone();
                    self.pics = vec![texture(ctx, &p.original), texture(ctx, &p.clean)];
                    self.preview = Some(p)
                }
                Event::Saved(path) => {
                    self.info = format!("Saved {}", path.file_name().unwrap().to_string_lossy());
                    self.output = Some(path);
                    self.after = true
                }
                Event::Error(msg) => {
                    self.failed = true;
                    self.info = msg
                }
            }
        }
        if self.busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        } else if let Some(p) =
            ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
        {
            self.open(p)
        }
        let frame = |color| egui::Frame::new().fill(color).inner_margin(20.);
        egui::TopBottomPanel::top("bar")
            .frame(frame(PANEL))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(38.), egui::Sense::hover());
                    ui.painter().rect_filled(r, 11., MINT);
                    let c = r.center();
                    sparkle(ui.painter(), c, 13.);
                    ui.label(Text::new("FlowClean").strong().size(24.));
                    ui.add_space(12.);
                    label(ui, "LOCAL STUDIO");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(!self.busy, |ui| {
                            if button(ui, "Open video", false, 120.) {
                                self.choose(true)
                            }
                            if button(ui, "Open photo", false, 120.) {
                                self.choose(false)
                            }
                        });
                    });
                });
            });
        egui::SidePanel::right("tools")
            .resizable(false)
            .exact_width(296.)
            .frame(frame(PANEL))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 10.;
                    ui.heading("Repair");
                    label(ui, "DETECTION");
                    let area = self.preview.as_ref().and_then(|p| p.area);
                    let video = self.preview.as_ref().is_some_and(|p| p.video);
                    ui.add_enabled_ui(!self.busy && self.preview.is_some(), |ui| {
                        ui.horizontal(|ui| {
                            if button(ui, "Auto scan", false, 120.) {
                                self.select(None)
                            }
                            ui.add_enabled_ui(self.saved.is_some(), |ui| {
                                if button(ui, "Use saved", false, 120.) {
                                    self.select(self.saved)
                                }
                            });
                        });
                        if ui.checkbox(&mut self.fill, "Fill opaque mark").changed() {
                            self.select(self.manual)
                        }
                        if let Some(a) = area {
                            if ui.link("Remember this area").clicked() {
                                let path = prefs();
                                let result = std::fs::create_dir_all(path.parent().unwrap())
                                    .and_then(|_| {
                                        std::fs::write(path, a.map(|v| v.to_string()).join(" "))
                                    });
                                if result.is_ok() {
                                    self.saved = Some(a);
                                    self.info = "Area saved for similar files.".into()
                                } else {
                                    self.info = "Unable to save area.".into()
                                }
                            }
                        }
                    });
                    ui.separator();
                    label(ui, "DETAIL   /   BEFORE & AFTER");
                    if let Some(a) = area {
                        let w = ui.available_width();
                        let p = self.preview.as_ref().unwrap();
                        let size = Vec2::new(p.original.width() as f32, p.original.height() as f32);
                        let span = Vec2::new(a[2], a[3]) * size * 1.4;
                        let center = Vec2::new(a[0] + a[2] / 2., a[1] + a[3] / 2.);
                        let uv = Rect::from_center_size(center.to_pos2(), span / size)
                            .intersect(Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)));
                        ui.horizontal(|ui| {
                            for tex in &self.pics {
                                let dim = uv.size() * size;
                                let factor = ((w - 12.) * 0.5 / dim.x).min(90. / dim.y);
                                ui.add(
                                    egui::Image::new((tex.id(), dim * factor))
                                        .uv(uv)
                                        .corner_radius(5.),
                                );
                            }
                        });
                    } else {
                        label(ui, "A close-up will appear here after selection.")
                    }
                    ui.separator();
                    label(ui, "OUTPUT");
                    if video {
                        ui.checkbox(&mut self.lossless, "Lossless archive");
                        label(
                            ui,
                            if self.lossless {
                                "Some players may show only audio."
                            } else {
                                "Compatible MP4  /  Original audio"
                            },
                        );
                    } else {
                        label(
                            ui,
                            if self.preview.is_some() {
                                "PNG  /  Original dimensions"
                            } else {
                                "PNG for photos, MP4 for video"
                            },
                        );
                    }
                    ui.add_enabled_ui(!self.busy && area.is_some() && !self.failed, |ui| {
                        if button(
                            ui,
                            if video {
                                "Export video"
                            } else if area.is_some() {
                                "Export photo"
                            } else {
                                "Export copy"
                            },
                            true,
                            ui.available_width(),
                        ) {
                            self.send(Task::Save(self.lossless))
                        }
                    });
                    if self.busy {
                        ui.add(
                            egui::ProgressBar::new(self.progress)
                                .animate(true)
                                .fill(MINT),
                        );
                    }
                    ui.label(Text::new(&self.info).size(14.).color(if self.failed {
                        Color::LIGHT_RED
                    } else {
                        MINT
                    }));
                    if let Some(p) = &self.output {
                        if ui.link("Show in folder").clicked() {
                            let _ = std::process::Command::new("explorer.exe")
                                .arg("/select,")
                                .arg(p)
                                .spawn();
                        }
                    }
                    if let Some(p) = &self.preview {
                        label(ui, &p.gpu)
                    }
                });
            });
        egui::CentralPanel::default()
            .frame(frame(INK))
            .show(ctx, |ui| {
                if let Some(p) = &self.preview {
                    ui.horizontal(|ui| {
                        if ui.selectable_label(!self.after, " Original ").clicked() {
                            self.after = false
                        }
                        if ui.selectable_label(self.after, " Repaired ").clicked() {
                            self.after = true
                        }
                        label(
                            ui,
                            &format!("{} × {}", p.original.width(), p.original.height()),
                        );
                        ui.add(egui::Label::new(&p.name).truncate());
                    });
                    ui.add_space(14.);
                    let dim = Vec2::new(p.original.width() as f32, p.original.height() as f32);
                    let avail = ui.available_size() - Vec2::new(0., 38.);
                    let rect = Rect::from_center_size(
                        ui.cursor().min + avail * 0.5,
                        dim * (avail.x / dim.x).min(avail.y / dim.y),
                    );
                    let response = ui
                        .allocate_rect(rect, egui::Sense::drag())
                        .on_hover_cursor(egui::CursorIcon::Crosshair);
                    ui.painter().image(
                        self.pics[self.after as usize].id(),
                        rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                        Color::WHITE,
                    );
                    let outline = |r| {
                        ui.painter()
                            .rect_stroke(r, 3., (2., MINT), egui::StrokeKind::Inside)
                    };
                    if let Some(a) = p.area.filter(|_| !self.after && self.start.is_none()) {
                        outline(Rect::from_min_size(
                            rect.min + rect.size() * Vec2::new(a[0], a[1]),
                            rect.size() * Vec2::new(a[2], a[3]),
                        ));
                    }
                    if response.drag_started() && !self.busy {
                        self.start = ctx.input(|i| i.pointer.press_origin());
                    }
                    if let (Some(begin), Some(end)) = (self.start, response.interact_pointer_pos())
                    {
                        let region = Rect::from_two_pos(begin, end).intersect(rect);
                        outline(region);
                        if response.drag_stopped() && region.width().min(region.height()) > 3. {
                            let a = (region.min - rect.min) / rect.size();
                            let s = region.size() / rect.size();
                            self.select(Some([a.x, a.y, s.x, s.y]));
                        }
                    }
                    if !ctx.input(|i| i.pointer.primary_down()) {
                        self.start = None
                    }
                    ui.add_space(10.);
                    label(
                        ui,
                        "Drag a box to adjust the area. Your original stays unchanged.",
                    );
                } else {
                    let r = ui.available_rect_before_wrap().shrink(14.);
                    let painter = ui.painter();
                    painter.rect_filled(r, 20., Color::from_rgb(18, 25, 31));
                    painter.rect_stroke(
                        r,
                        20.,
                        (1., Color::from_rgb(50, 71, 77)),
                        egui::StrokeKind::Inside,
                    );
                    let c = r.center();
                    for i in 0..3 {
                        let q =
                            c + Vec2::new((i as f32 - 1.) * 12., -78. + (i as f32 - 1.).abs() * 7.);
                        let card = Rect::from_center_size(q, Vec2::new(80., 64.));
                        painter.rect_filled(
                            card,
                            12.,
                            if i == 2 {
                                MINT
                            } else {
                                Color::from_rgb(44, 76 + i * 24, 77)
                            },
                        );
                    }
                    sparkle(painter, c + Vec2::new(12., -72.), 23.);
                    painter.text(
                        c,
                        egui::Align2::CENTER_CENTER,
                        if self.busy {
                            "Scanning media…"
                        } else {
                            "Drop a photo or video"
                        },
                        egui::FontId::proportional(29.),
                        Color::WHITE,
                    );
                    painter.text(
                        c + Vec2::new(0., 40.),
                        egui::Align2::CENTER_CENTER,
                        "PNG    /    JPEG    /    WEBP    /    MP4",
                        egui::FontId::proportional(14.),
                        MUTED,
                    );
                }
            });
    }
}
fn main() -> eframe::Result {
    eframe::run_native(
        "FlowClean",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1100., 760.])
                .with_min_inner_size([830., 590.]),
            ..Default::default()
        },
        Box::new(|cc| {
            let mut style = (*cc.egui_ctx.style()).clone();
            style.visuals = egui::Visuals::dark();
            style.visuals.selection.bg_fill = Color::from_rgb(32, 103, 87);
            style.visuals.hyperlink_color = MINT;
            style
                .text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(15.));
            cc.egui_ctx.set_style(style);
            Ok(Box::new(App::new()))
        }),
    )
}
