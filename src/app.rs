use crate::config::{
    client_binary_path, is_valid_kingpin_dir, load_config, save_config, Channel, LauncherConfig,
    Renderer,
};
use crate::updater::{UpdatePhase, UpdaterHandle};
use eframe::egui::{self, Color32, RichText, Rounding, Stroke, Vec2};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const BG_DARK: Color32 = Color32::from_rgb(24, 26, 31);
const PANEL_BG: Color32 = Color32::from_rgb(31, 34, 41);
const BORDER_COLOR: Color32 = Color32::from_rgb(46, 51, 61);
const AMBER: Color32 = Color32::from_rgb(217, 155, 38);
const AMBER_HOVER: Color32 = Color32::from_rgb(235, 173, 54);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(235, 238, 245);
const TEXT_MUTED: Color32 = Color32::from_rgb(148, 156, 170);
const GREEN_OK: Color32 = Color32::from_rgb(92, 194, 118);
const WARN_AMBER: Color32 = Color32::from_rgb(228, 170, 62);
const ERR_RED: Color32 = Color32::from_rgb(224, 92, 92);

pub struct LauncherApp {
    config: LauncherConfig,
    updater: UpdaterHandle,
    launch_after_download: Arc<AtomicBool>,
    launch_error: Option<String>,
    header_icon: Option<egui::TextureHandle>,
    initial_check_done: bool,
}

impl LauncherApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_theme(&cc.egui_ctx);

        let header_icon = load_header_texture(&cc.egui_ctx);
        let config = load_config();

        Self {
            config,
            updater: UpdaterHandle::new(),
            launch_after_download: Arc::new(AtomicBool::new(false)),
            launch_error: None,
            header_icon,
            initial_check_done: false,
        }
    }

    fn trigger_check(&self, ctx: &egui::Context) {
        let bin_exists = client_binary_path().exists();
        self.updater.check(
            self.config.channel,
            self.config.installed_revision,
            bin_exists,
            ctx.clone(),
        );
    }

    fn launch_client(&mut self, ctx: &egui::Context) {
        let bin_path = client_binary_path();
        if !bin_path.exists() {
            self.launch_error = Some("OpenKP binary not found yet. Click Update & Play.".into());
            return;
        }
        if !is_valid_kingpin_dir(&self.config.kingpin_dir) {
            self.launch_error =
                Some("Please select a valid Kingpin folder containing main/.".into());
            return;
        }

        let mut cmd = Command::new(&bin_path);
        cmd.arg("+set")
            .arg("r_backend")
            .arg(self.config.renderer.r_backend_value())
            .arg("+set")
            .arg("sys_basedir")
            .arg(self.config.kingpin_dir.trim());

        match cmd.spawn() {
            Ok(_) => {
                self.launch_error = None;
                save_config(&self.config);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => {
                self.launch_error = Some(format!("Failed to launch {}: {e}", bin_path.display()));
            }
        }
    }
}

impl eframe::App for LauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.initial_check_done {
            self.initial_check_done = true;
            self.trigger_check(ctx);
        }

        if let Some((rev, ver)) = self.updater.take_completed_revision() {
            self.config.installed_revision = rev;
            self.config.installed_version = ver;
            save_config(&self.config);

            if self.launch_after_download.swap(false, Ordering::Relaxed) {
                self.launch_client(ctx);
            }
        }

        let snapshot = self.updater.snapshot();
        let valid_dir = is_valid_kingpin_dir(&self.config.kingpin_dir);
        let bin_exists = client_binary_path().exists();

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG_DARK).inner_margin(20.0))
            .show(ctx, |ui| {
                // Header
                ui.horizontal(|ui| {
                    if let Some(tex) = &self.header_icon {
                        ui.image((tex.id(), Vec2::new(28.0, 28.0)));
                        ui.add_space(6.0);
                    }
                    ui.label(
                        RichText::new("OpenKP Launcher")
                            .size(19.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                                .size(12.0)
                                .color(TEXT_MUTED),
                        );
                    });
                });

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(12.0);

                // Channel
                ui.label(RichText::new("CHANNEL").size(11.0).strong().color(TEXT_MUTED));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let prev = self.config.channel;
                    ui.radio_value(
                        &mut self.config.channel,
                        Channel::Nightly,
                        "Nightly (latest fixes & Vulkan)",
                    );
                    ui.add_space(16.0);
                    ui.radio_value(&mut self.config.channel, Channel::Latest, "Stable");
                    if self.config.channel != prev {
                        save_config(&self.config);
                        self.trigger_check(ctx);
                    }
                });

                ui.add_space(14.0);

                // Renderer
                ui.label(RichText::new("RENDERER").size(11.0).strong().color(TEXT_MUTED));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let prev = self.config.renderer;
                    ui.radio_value(
                        &mut self.config.renderer,
                        Renderer::Vulkan,
                        "Vulkan (Recommended)",
                    );
                    ui.add_space(16.0);
                    ui.radio_value(&mut self.config.renderer, Renderer::OpenGL, "OpenGL");
                    if self.config.renderer != prev {
                        save_config(&self.config);
                    }
                });

                ui.add_space(14.0);

                // Kingpin Data Folder
                ui.label(
                    RichText::new("KINGPIN DATA (main/)")
                        .size(11.0)
                        .strong()
                        .color(TEXT_MUTED),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let input = egui::TextEdit::singleline(&mut self.config.kingpin_dir)
                        .desired_width(ui.available_width() - 96.0)
                        .hint_text("Select your Kingpin folder containing main/");
                    if ui.add(input).changed() {
                        save_config(&self.config);
                    }
                    if ui
                        .add_sized([88.0, 26.0], egui::Button::new("Browse..."))
                        .clicked()
                    {
                        if let Some(folder) = rfd::FileDialog::new()
                            .set_title("Select Kingpin: Life of Crime Folder")
                            .pick_folder()
                        {
                            self.config.kingpin_dir = folder.to_string_lossy().into_owned();
                            self.launch_error = None;
                            save_config(&self.config);
                        }
                    }
                });
                ui.add_space(6.0);
                draw_status_badge(
                    ui,
                    valid_dir,
                    if valid_dir {
                        "Valid main/ directory detected"
                    } else {
                        "Select the Kingpin folder containing main/"
                    },
                );

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(12.0);

                // Status & Progress
                let installed_str = if self.config.installed_version.is_empty() {
                    if bin_exists {
                        "Local build".to_string()
                    } else {
                        "Not installed".to_string()
                    }
                } else {
                    self.config.installed_version.clone()
                };

                match &snapshot.phase {
                    UpdatePhase::Downloading => {
                        let total = snapshot.bytes_total;
                        let dl = snapshot.bytes_downloaded;
                        let frac = if total > 0 {
                            (dl as f32 / total as f32).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let pct = (frac * 100.0) as u32;
                        let ver_label = snapshot
                            .remote_version
                            .as_deref()
                            .unwrap_or("update");
                        let status_text = if total > 0 {
                            format!(
                                "Downloading {ver_label}... {pct}% ({:.1} MB / {:.1} MB)",
                                dl as f64 / 1_048_576.0,
                                total as f64 / 1_048_576.0
                            )
                        } else {
                            format!(
                                "Downloading {ver_label}... {:.1} MB",
                                dl as f64 / 1_048_576.0
                            )
                        };
                        ui.label(RichText::new(status_text).size(12.5).color(TEXT_PRIMARY));
                        ui.add_space(6.0);
                        ui.add(
                            egui::ProgressBar::new(frac)
                                .desired_height(10.0)
                                .fill(AMBER),
                        );
                    }
                    UpdatePhase::Checking => {
                        ui.label(
                            RichText::new(format!(
                                "Installed: {installed_str}   Checking for updates..."
                            ))
                            .size(12.5)
                            .color(TEXT_MUTED),
                        );
                    }
                    UpdatePhase::UpToDate | UpdatePhase::ReadyToPlay => {
                        let latest = snapshot
                            .remote_version
                            .as_deref()
                            .unwrap_or(&installed_str);
                        ui.label(
                            RichText::new(format!(
                                "Installed: {installed_str}   Latest: {latest} (Up to date)"
                            ))
                            .size(12.5)
                            .color(TEXT_MUTED),
                        );
                    }
                    UpdatePhase::UpdateAvailable => {
                        let latest = snapshot
                            .remote_version
                            .as_deref()
                            .unwrap_or("new build");
                        ui.label(
                            RichText::new(format!(
                                "Installed: {installed_str}   Available: {latest}"
                            ))
                            .size(12.5)
                            .color(AMBER),
                        );
                    }
                    UpdatePhase::Offline(msg) => {
                        ui.label(
                            RichText::new(format!("Installed: {installed_str}   ({msg})"))
                                .size(12.0)
                                .color(TEXT_MUTED),
                        );
                    }
                    UpdatePhase::Error(err) => {
                        ui.label(RichText::new(err).size(12.0).color(ERR_RED));
                    }
                    UpdatePhase::Idle => {
                        ui.label(
                            RichText::new(format!("Installed: {installed_str}"))
                                .size(12.5)
                                .color(TEXT_MUTED),
                        );
                    }
                }

                if let Some(err) = &self.launch_error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).size(12.0).color(ERR_RED));
                }

                // Bottom Action Bar
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.horizontal(|ui| {
                        let is_downloading = matches!(snapshot.phase, UpdatePhase::Downloading);
                        let is_checking = matches!(snapshot.phase, UpdatePhase::Checking);

                        if is_downloading {
                            if ui
                                .add_sized([110.0, 34.0], egui::Button::new("Cancel"))
                                .clicked()
                            {
                                self.updater.cancel();
                            }
                        } else {
                            let check_btn = ui.add_enabled(
                                !is_checking,
                                egui::Button::new("Check for Updates").min_size(Vec2::new(145.0, 34.0)),
                            );
                            if check_btn.clicked() {
                                self.trigger_check(ctx);
                            }
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let needs_update = matches!(snapshot.phase, UpdatePhase::UpdateAvailable)
                                || !bin_exists;

                            let (btn_text, enabled) = if is_downloading {
                                ("Updating...", false)
                            } else if !valid_dir {
                                ("Select Folder...", false)
                            } else if needs_update && snapshot.download_url.is_some() {
                                ("UPDATE & PLAY", true)
                            } else if bin_exists {
                                ("PLAY OPENKP", true)
                            } else {
                                ("PLAY OPENKP", false)
                            };

                            let primary_btn = egui::Button::new(
                                RichText::new(btn_text)
                                    .strong()
                                    .size(13.5)
                                    .color(if enabled { Color32::BLACK } else { TEXT_MUTED }),
                            )
                            .fill(if enabled { AMBER } else { PANEL_BG })
                            .stroke(Stroke::new(1.0_f32, if enabled { AMBER_HOVER } else { BORDER_COLOR }))
                            .rounding(Rounding::same(5.0))
                            .min_size(Vec2::new(160.0, 34.0));

                            if ui.add_enabled(enabled, primary_btn).clicked() {
                                self.launch_error = None;
                                if needs_update && snapshot.download_url.is_some() {
                                    self.updater.download_and_install(
                                        client_binary_path(),
                                        true,
                                        ctx.clone(),
                                        Arc::clone(&self.launch_after_download),
                                    );
                                } else {
                                    self.launch_client(ctx);
                                }
                            }
                        });
                    });
                });
            });
    }
}

fn apply_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    let r = Rounding::same(5.0);
    visuals.window_fill = BG_DARK;
    visuals.panel_fill = BG_DARK;
    visuals.extreme_bg_color = Color32::from_rgb(16, 18, 22);
    visuals.widgets.noninteractive.bg_fill = PANEL_BG;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_COLOR);
    visuals.widgets.noninteractive.rounding = r;
    visuals.widgets.inactive.bg_fill = PANEL_BG;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_COLOR);
    visuals.widgets.inactive.rounding = r;
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(42, 46, 56);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, AMBER);
    visuals.widgets.hovered.rounding = r;
    visuals.widgets.active.bg_fill = AMBER;
    visuals.widgets.active.rounding = r;
    visuals.selection.bg_fill = AMBER;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::BLACK);
    ctx.set_visuals(visuals);
}

fn draw_status_badge(ui: &mut egui::Ui, ok: bool, text: &str) {
    let color = if ok { GREEN_OK } else { WARN_AMBER };
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), egui::Sense::hover());
        let painter = ui.painter();
        let c = rect.center();
        if ok {
            painter.circle_filled(c, 5.5, Color32::from_rgba_unmultiplied(92, 194, 118, 36));
            let pts = [
                egui::pos2(c.x - 3.2, c.y + 0.2),
                egui::pos2(c.x - 0.8, c.y + 2.8),
                egui::pos2(c.x + 3.6, c.y - 2.6),
            ];
            painter.line_segment([pts[0], pts[1]], Stroke::new(1.6_f32, color));
            painter.line_segment([pts[1], pts[2]], Stroke::new(1.6_f32, color));
        } else {
            painter.circle_filled(c, 5.5, Color32::from_rgba_unmultiplied(228, 170, 62, 36));
            painter.line_segment(
                [egui::pos2(c.x, c.y - 3.0), egui::pos2(c.x, c.y + 0.8)],
                Stroke::new(1.6_f32, color),
            );
            painter.circle_filled(egui::pos2(c.x, c.y + 2.8), 1.0, color);
        }
        ui.add_space(2.0);
        ui.label(RichText::new(text).size(12.0).color(color));
    });
}

fn load_header_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let bytes = include_bytes!("../assets/openkp.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture("openkp_logo", color_image, egui::TextureOptions::LINEAR))
}
