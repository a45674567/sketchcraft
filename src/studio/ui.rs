use super::{
    editor::{Editor, Panel, SideButton, SECTORS},
    model::*,
};
use egui::{pos2, vec2, Color32, Pos2, RichText, ScrollArea, Slider, Stroke, Ui};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
};
use vello_gpu::kurbo::{self, BezPath, PathEl, Point};
const TEAL: Color32 = Color32::from_rgb(14, 124, 113);
const TOOLS: [(&str, &str); 15] = [
    ("select", "Select"),
    ("ink", "Ink"),
    ("pencil", "Pencil"),
    ("marker", "Marker"),
    ("paint", "Paint"),
    ("soft", "Airbrush"),
    ("erase", "Eraser"),
    ("fill", "Fill"),
    ("smudge", "Smudge"),
    ("lasso", "Lasso"),
    ("curve", "Bézier"),
    ("line", "Line"),
    ("rect", "Rectangle"),
    ("ellipse", "Ellipse"),
    ("hand", "Pan"),
];
type Lines = HashMap<String, Vec<Vec<Pos2>>>;
static ICONS: LazyLock<Lines> = LazyLock::new(|| {
    let paths: HashMap<String, String> =
        serde_json::from_str(include_str!("../../assets/icons.json")).unwrap();
    paths
        .into_iter()
        .map(|(key, d)| {
            let path = BezPath::from_svg(&d).unwrap();
            let mut lines = Vec::<Vec<Pos2>>::new();
            kurbo::flatten(path, 0.16, |el| match el {
                PathEl::MoveTo(p) => lines.push(vec![pos2(p.x as f32, p.y as f32)]),
                PathEl::LineTo(p) => {
                    if let Some(s) = lines.last_mut() {
                        s.push(pos2(p.x as f32, p.y as f32))
                    }
                }
                PathEl::ClosePath => {
                    if let Some(s) = lines.last_mut() {
                        s.push(s[0])
                    }
                }
                _ => (),
            });
            (key, lines)
        })
        .collect()
});
fn icon(ui: &mut Ui, key: &str, title: &str, on: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(38., 38.), egui::Sense::click());
    if on || response.hovered() {
        ui.painter().rect_filled(
            r,
            9.,
            if on {
                TEAL
            } else {
                ui.visuals().widgets.hovered.bg_fill
            },
        );
    }
    let stroke = Stroke::new(
        1.75,
        if on {
            Color32::WHITE
        } else {
            ui.visuals().text_color()
        },
    );
    draw_icon(ui.painter(), key, r.center(), stroke);
    response.on_hover_text(title).clicked()
}
fn draw_icon(painter: &egui::Painter, key: &str, center: Pos2, stroke: Stroke) {
    let key = match key {
        "marker" => "ink",
        "soft" => "paint",
        k => k,
    };
    for line in &ICONS[key] {
        let pts = line
            .iter()
            .map(|p| center + (p.to_vec2() - vec2(12., 12.)) * 0.86)
            .collect();
        painter.add(egui::Shape::line(pts, stroke));
    }
}
fn button(ui: &mut Ui, title: &str) -> bool {
    ui.add_sized([ui.available_width(), 36.], egui::Button::new(title))
        .clicked()
}
impl Editor {
    pub fn ui(&mut self, ui: &mut Ui) {
        if self.workspace.device_theme {
            self.dark = self.device_dark
        }
        if self.panel != Panel::Color {
            self.reset_mixer()
        }
        ui.ctx().set_theme(if self.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        let wide = ui.available_width() > 715.;
        ui.spacing_mut().interact_size.y = 32.;
        egui::Panel::top("header")
            .exact_size(54.)
            .resizable(false)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.;
                    if wide {
                        ui.label(
                            RichText::new("  SketchCraft  ")
                                .size(19.)
                                .strong()
                                .color(TEAL),
                        );
                        ui.separator();
                    }
                    if ui
                        .button(if wide {
                            format!(
                                "{}  ...",
                                self.state.doc.name.chars().take(23).collect::<String>()
                            )
                        } else {
                            "Files".into()
                        })
                        .clicked()
                    {
                        self.panel = Panel::Files
                    }
                    if icon(ui, "undo", "Undo", false) {
                        self.undo(false)
                    }
                    if icon(ui, "redo", "Redo", false) {
                        self.undo(true)
                    }
                    if ui.available_width() > 550. {
                        ui.separator();
                        for (label, hidden) in [
                            ("Tools", &mut self.workspace.hide_tools),
                            ("Inspector", &mut self.workspace.hide_inspector),
                        ] {
                            if ui
                                .selectable_label(self.panels && !*hidden, label)
                                .clicked()
                            {
                                if self.panels {
                                    *hidden = !*hidden
                                } else {
                                    self.panels = true;
                                    *hidden = false
                                }
                            }
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon(ui, "share", "Export", false) {
                            self.panel = Panel::Export
                        }
                        if icon(ui, "panels", "Hide panels", !self.panels) {
                            self.toggle_panels()
                        }
                        if icon(ui, "quick", "Quick tools", false) {
                            self.quick_center = None;
                            self.panel = Panel::Quick
                        }
                        if wide {
                            if icon(ui, if self.dark { "sun" } else { "moon" }, "Theme", false) {
                                self.panel = Panel::View
                            }
                            if icon(
                                ui,
                                "grid",
                                "Shapes & snapping",
                                self.snap.show || self.snap.grid,
                            ) {
                                self.panel = Panel::Snap
                            }
                            if icon(ui, "fit", "Fit paper", false) {
                                self.fit()
                            }
                            ui.label(format!("{:.0}%", self.zoom * 100.));
                            if ui.available_width() > 155. {
                                ui.label(self.status.chars().take(30).collect::<String>());
                            }
                        }
                    });
                });
            });
        if self.panels && !self.workspace.hide_tools {
            (if self.workspace.left_handed {
                egui::Panel::right("tools")
            } else {
                egui::Panel::left("tools")
            })
            .exact_size(56.)
            .resizable(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (t, name) in TOOLS {
                            if icon(ui, t, name, self.tool == t) {
                                self.tool(t)
                            }
                        }
                        if icon(ui, "picker", "Eyedropper", self.tool == "picker") {
                            self.tool("picker")
                        }
                        if icon(ui, "image", "Open image", false) {
                            self.place = true;
                            self.panel = Panel::Files
                        }
                    });
            });
        }
        if self.panels && !self.workspace.hide_inspector {
            if wide {
                (if self.workspace.left_handed {
                    egui::Panel::left("inspector")
                } else {
                    egui::Panel::right("inspector")
                })
                .exact_size(225.)
                .resizable(false)
                .show(ui, |ui| {
                    ScrollArea::vertical().show(ui, |ui| {
                        self.inspector(ui);
                        ui.separator();
                        self.layers(ui)
                    });
                });
            } else {
                egui::Panel::bottom("brush")
                    .exact_size(52.)
                    .resizable(false)
                    .show(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            if icon(ui, "layers", "Layers", false) {
                                self.panel = Panel::Layers
                            }
                            self.swatch(ui);
                            if icon(ui, "tune", "Brush", false) {
                                self.panel = Panel::Brush
                            }
                            ui.add(
                                Slider::new(&mut self.width, 1.0..=180.)
                                    .logarithmic(true)
                                    .suffix(" px"),
                            );
                        });
                    });
            }
        }
        let r = ui.available_rect_before_wrap();
        self.stage = kurbo::Rect::new(
            r.left() as f64,
            r.top() as f64,
            r.right() as f64,
            r.bottom() as f64,
        );
        if self.fit_next {
            self.fit()
        }
        let painter = ui.painter().with_clip_rect(r);
        let screen = |p: Point| {
            let p = self.camera() * p;
            pos2(p.x as f32, p.y as f32)
        };
        if let Some(points) = self.outline_preview() {
            painter.add(egui::Shape::line(
                points
                    .iter()
                    .map(|p| screen(Point::new(p[0], p[1])))
                    .collect(),
                Stroke::new(1.5, TEAL),
            ));
        }
        if self.snap.show && self.snap.step as f64 * self.zoom > 8. {
            let d = &self.state.doc;
            let step = self.snap.step as usize;
            for x in (0..d.width).step_by(step.max(1)) {
                painter.line_segment(
                    [
                        screen(Point::new(x as f64, 0.)),
                        screen(Point::new(x as f64, d.height as f64)),
                    ],
                    Stroke::new(0.5, Color32::from_black_alpha(48)),
                );
            }
            for y in (0..d.height).step_by(step.max(1)) {
                painter.line_segment(
                    [
                        screen(Point::new(0., y as f64)),
                        screen(Point::new(d.width as f64, y as f64)),
                    ],
                    Stroke::new(0.5, Color32::from_black_alpha(48)),
                );
            }
        }
        if matches!(self.tool, "select" | "curve") {
            if let Some(m) = self.preview.as_ref().or_else(|| self.state.selection()) {
                let delta = self.move_delta();
                let rect = m.rect().inflate(2. / self.zoom, 2. / self.zoom) + delta;
                let mut corners: Vec<_> = [
                    (rect.x0, rect.y0),
                    (rect.x1, rect.y0),
                    (rect.x1, rect.y1),
                    (rect.x0, rect.y1),
                ]
                .into_iter()
                .map(|p| screen(p.into()))
                .collect();
                corners.push(corners[0]);
                painter.add(egui::Shape::line(corners, Stroke::new(1., TEAL)));
                let map = |[x, y]: [f64; 2]| screen(m.transform() * Point::new(x, y) + delta);
                for (i, n) in m.nodes.iter().enumerate() {
                    for h in m.handles(i, self.zoom).into_iter().skip(1) {
                        painter.line_segment([map(n.p), map(h)], Stroke::new(1.3, TEAL));
                        painter.circle(map(h), 4.5, Color32::WHITE, Stroke::new(1.5, TEAL));
                    }
                    painter.rect_filled(
                        egui::Rect::from_center_size(map(n.p), vec2(9., 9.)),
                        2.,
                        TEAL,
                    );
                }
            }
            if let Some(n) = self.first.first().filter(|_| self.first.len() == 1) {
                painter.circle_filled(screen(Point::new(n.p[0], n.p[1])), 5., TEAL);
            }
        }
        for target in self.guides() {
            painter.circle(screen(target), 6., Color32::WHITE, Stroke::new(2., TEAL));
        }
        if let Some((p, [red, green, blue], pixels, sample)) = self.sample_preview() {
            let tip = pos2(p.x as f32, p.y as f32);
            painter.circle_stroke(tip, 5., Stroke::new(2., TEAL));
            let center = tip + vec2(0., if tip.y < r.top() + 130. { 72. } else { -72. });
            let cell = vec2(8., 8.);
            painter.rect_filled(
                egui::Rect::from_center_size(center, vec2(98., 98.)),
                6.,
                Color32::from_rgb(red, green, blue),
            );
            for dy in -5..=5 {
                for dx in -5..=5 {
                    let pixel = pixels
                        .get_pixel((sample.x as i32 + dx) as u32, (sample.y as i32 + dy) as u32);
                    let [red, green, blue, alpha] = pixel.0;
                    let pos = center + vec2(dx as f32, dy as f32) * 8.;
                    painter.rect_filled(
                        egui::Rect::from_center_size(pos, cell),
                        0.,
                        Color32::from_rgba_unmultiplied(red, green, blue, alpha),
                    );
                }
            }
            painter.circle_stroke(center, 5., Stroke::new(3., Color32::WHITE));
            painter.circle_stroke(center, 6., Stroke::new(1., Color32::BLACK));
        } else if let Some(p) = self.cursor.filter(|_| self.pen.hover) {
            if self.panel == Panel::None && self.stage.contains(p) {
                let pos = pos2(p.x as f32, p.y as f32);
                let radius = (self.width * self.zoom * 0.5).clamp(3., 180.) as f32;
                painter.circle_stroke(pos, radius, Stroke::new(2., Color32::WHITE));
                painter.circle_stroke(pos, radius, Stroke::new(1., TEAL));
            }
        }
        if self.panel == Panel::Quick {
            let layout = self.wheel_layout();
            let center = |p: Point| pos2(p.x as f32, p.y as f32);
            let radius = layout.radius as f32;
            let bg = ui.visuals().window_fill();
            let fg = ui.visuals().strong_text_color();
            let border = Stroke::new(1., ui.visuals().widgets.noninteractive.bg_stroke.color);
            let painter = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("tool-wheel"),
            ));
            let hub = center(layout.center);
            painter.circle_filled(
                hub + vec2(0., 3.),
                radius + 3.,
                Color32::from_black_alpha(40),
            );
            painter.circle(hub, radius, bg, border);
            for (i, (tool, _)) in SECTORS.iter().enumerate() {
                let pos = center(layout.icon(i));
                let active = self.aim.map_or(*tool == self.tool, |j| j == i);
                painter.circle(
                    pos,
                    radius * 0.218,
                    if active {
                        TEAL
                    } else {
                        ui.visuals().widgets.inactive.bg_fill
                    },
                    border,
                );
                draw_icon(
                    &painter,
                    tool,
                    pos,
                    Stroke::new(2., if active { Color32::WHITE } else { fg }),
                );
            }
            let [r, g, b] = self.color;
            painter.circle(
                hub,
                radius * 0.25,
                Color32::from_rgb(r, g, b),
                Stroke::new(2., fg),
            );
            let more = center(layout.more);
            painter.rect_filled(
                egui::Rect::from_center_size(more, vec2(170., 38.)),
                18.,
                TEAL,
            );
            painter.text(
                more,
                egui::Align2::CENTER_CENTER,
                self.wheel_label(),
                egui::FontId::proportional(15.),
                Color32::WHITE,
            );
        } else if self.panel != Panel::None {
            self.popup(ui)
        }
    }
    fn swatch(&mut self, ui: &mut Ui) {
        let [r, g, b] = self.color;
        if ui
            .add_sized(
                [36., 34.],
                egui::Button::new("").fill(Color32::from_rgb(r, g, b)),
            )
            .clicked()
        {
            self.panel = Panel::Color
        }
    }
    fn inspector(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            self.swatch(ui);
            ui.strong(
                TOOLS
                    .iter()
                    .find(|(key, _)| *key == self.tool)
                    .map_or(self.tool, |p| p.1),
            );
            if icon(ui, "picker", "Eyedropper", false) {
                self.tool("picker")
            }
            if icon(ui, "tune", "Brush and pen", false) {
                self.panel = Panel::Brush
            }
        });
        ui.spacing_mut().slider_width = 120.;
        ui.label("Size");
        ui.add(
            Slider::new(&mut self.width, 1.0..=256.)
                .logarithmic(true)
                .suffix(" px"),
        );
        ui.label("Opacity");
        ui.add(Slider::new(&mut self.alpha, 0.01..=1.0).fixed_decimals(2));
        ui.horizontal(|ui| {
            for color in self.workspace.palette.clone().into_iter().take(6) {
                let [r, g, b] = color;
                if ui
                    .add_sized(
                        [23., 24.],
                        egui::Button::new("").fill(Color32::from_rgb(r, g, b)),
                    )
                    .clicked()
                {
                    self.apply_color(color)
                }
            }
        });
        if self.tool == "curve" {
            ui.horizontal(|ui| {
                if ui.button("Close path").clicked() {
                    self.close_curve()
                }
                if ui.button("Finish").clicked() {
                    self.tool("select")
                }
            });
        }
        if self.tool == "select" {
            if let Some(selected) = self
                .state
                .selected
                .and_then(|j| self.state.current().items.get(j))
                .cloned()
            {
                let m = selected.as_ref();
                ui.horizontal(|ui| {
                    if icon(ui, "minus", "Scale down", false) && self.writable() {
                        let mut a = m.clone();
                        a.scale = (a.scale / 1.15).max(0.01);
                        self.update(a)
                    }
                    if icon(ui, "plus", "Scale up", false) && self.writable() {
                        let mut a = m.clone();
                        a.scale = (a.scale * 1.15).min(100.);
                        self.update(a)
                    }
                    if icon(ui, "copy", "Duplicate", false) {
                        let mut a = m.clone();
                        a.renew();
                        a.x += 15.;
                        a.y += 15.;
                        self.append(a)
                    }
                    if icon(ui, "trash", "Delete", false) && self.writable() {
                        self.change(|s| {
                            if let Some(i) = s.selected.take() {
                                s.edit().items.remove(i);
                            }
                        })
                    }
                });
                if m.vector() && m.kind != "curve" && button(ui, "Edit vector points") {
                    let mut curve = m.clone();
                    match curve.convert_shape() {
                        Ok(()) => self.update(curve),
                        Err(e) => self.status = e,
                    }
                }
                if m.kind == "curve" {
                    if !m.closed && button(ui, "Continue curve") {
                        self.extend_curve()
                    }
                    let idx = self.node.min(m.nodes.len() - 1);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("Point {}", idx + 1));
                        if ui
                            .button(if m.nodes[idx].smooth {
                                "Unlink"
                            } else {
                                "Link"
                            })
                            .clicked()
                        {
                            let mut a = m.clone();
                            a.toggle_smooth(idx);
                            if a.curve().is_ok() {
                                self.update(a)
                            }
                        }
                        if ui.button("Split").clicked() {
                            let mut a = m.clone();
                            let idx = if !m.closed && idx + 1 == m.nodes.len() {
                                idx - 1
                            } else {
                                idx
                            };
                            match a.split(idx) {
                                Ok(()) => {
                                    self.node = idx + 1;
                                    self.update(a)
                                }
                                Err(e) => self.status = e,
                            }
                        }
                        if m.nodes.len() > 2 && ui.button("Remove").clicked() {
                            let mut a = m.clone();
                            a.nodes.remove(idx);
                            if a.nodes.len() == 2 {
                                a.closed = false
                            }
                            if a.curve().is_ok() {
                                self.update(a)
                            }
                        }
                        if m.nodes.len() > 2
                            && ui
                                .button(if m.closed { "Open path" } else { "Close path" })
                                .clicked()
                        {
                            let mut a = m.clone();
                            a.closed = !a.closed;
                            if a.curve().is_ok() {
                                self.update(a)
                            }
                        }
                    });
                }
                if button(
                    ui,
                    if m.tiles.is_empty() {
                        "Apply width, color and opacity"
                    } else {
                        "Apply opacity"
                    },
                ) {
                    if let Err(e) = self.apply_style() {
                        self.status = e
                    }
                }
                if button(ui, "Deselect") {
                    self.state.selected = None
                }
            }
        }
    }
    fn layers(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading("Layers");
            if icon(ui, "plus", "New layer", false) {
                self.change(|s| {
                    let i = s.layer;
                    s.doc.layers.insert(
                        i,
                        Arc::new(Layer::new(&format!("Layer {}", s.doc.layers.len() + 1))),
                    );
                    s.selected = None
                })
            }
            if icon(ui, "mask", "Mask", self.tool.starts_with("mask")) {
                self.mask_tool(self.tool == "maskHide")
            }
            if icon(ui, "more", "Layer options", false) {
                self.panel = Panel::Layers
            }
        });
        for i in 0..self.state.doc.layers.len() {
            let l = self.state.doc.layers[i].clone();
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    if icon(
                        ui,
                        if l.off { "hidden" } else { "eye" },
                        "Visibility",
                        false,
                    ) {
                        self.change(|s| s.doc.layer(i).off = !l.off)
                    }
                    if ui
                        .selectable_label(
                            i == self.state.layer,
                            l.name.chars().take(19).collect::<String>(),
                        )
                        .clicked()
                    {
                        self.state.layer = i;
                        self.state.selected = None;
                        self.first.clear()
                    }
                });
            });
        }
    }
    fn control_panel(&mut self, ui: &mut Ui, which: Panel) {
        match which {
            Panel::Clipboard => {
                let selection = self.tool == "select" && self.state.selection().is_some();
                let target = if selection {
                    "selection"
                } else {
                    "layer contents"
                };
                if button(ui, &format!("Copy {target}")) {
                    self.copy_content(false, selection)
                }
                if button(ui, &format!("Cut {target}")) {
                    self.copy_content(true, selection)
                }
                if button(ui, "Paste as new layer") {
                    self.paste_layer()
                }
            }
            Panel::Snap => {
                ui.checkbox(&mut self.snap.show, "Show grid");
                ui.checkbox(&mut self.snap.grid, "Snap to grid");
                ui.add(
                    Slider::new(&mut self.snap.step, 2..=1024)
                        .logarithmic(true)
                        .text("Spacing")
                        .suffix(" px"),
                );
                ui.horizontal(|ui| {
                    if ui.button("−").clicked() {
                        self.snap.step = self.snap.step.saturating_sub(1).max(2)
                    }
                    for n in [10, 20, 25, 40, 80] {
                        ui.selectable_value(&mut self.snap.step, n, n.to_string());
                    }
                    if ui.button("+").clicked() {
                        self.snap.step = (self.snap.step + 1).min(1024)
                    }
                });
                ui.separator();
                ui.checkbox(&mut self.snap.objects, "Snap to shapes and curve anchors");
                ui.checkbox(&mut self.snap.equal, "Straighten near-squares and circles");
                ui.add(
                    Slider::new(&mut self.snap.radius, 2..=40)
                        .text("Snap radius")
                        .suffix(" px"),
                );
                ui.label("Line angle lock");
                ui.horizontal_wrapped(|ui| {
                    for n in [0, 15, 30, 45, 90] {
                        ui.selectable_value(
                            &mut self.snap.angle,
                            n,
                            if n == 0 {
                                "Off".into()
                            } else {
                                format!("{n}°")
                            },
                        );
                    }
                });
                ui.separator();
                ui.checkbox(&mut self.recognize, "Hold to recognize shapes");
                ui.add(
                    Slider::new(&mut self.delay, 0.25..=0.9)
                        .text("Hold delay")
                        .suffix(" s"),
                );
                ui.horizontal(|ui| {
                    for (t, name) in [(0.25, "Fast"), (0.45, "Standard"), (0.70, "Slow")] {
                        ui.selectable_value(&mut self.delay, t, name);
                    }
                });
                ui.label("Pause after drawing to straighten. Move again to return to freehand.");
            }
            Panel::Pen => {
                #[cfg(target_os = "android")]
                {
                    ui.label(self.renderer_name);
                    ui.checkbox(&mut self.workspace.software, "Use software renderer");
                    ui.small("Takes effect when the drawing surface reopens. Vulkan is faster on supported tablets.");
                }
                ui.label("Pen pressure");
                ui.horizontal(|ui| {
                    for (label, value) in [("Light", 0.65), ("Linear", 1.), ("Firm", 1.55)] {
                        ui.selectable_value(&mut self.pressure, value, label);
                    }
                });
                ui.label("Side button held at contact");
                ui.horizontal_wrapped(|ui| {
                    for (mode, name) in [
                        (SideButton::Erase, "Erase"),
                        (SideButton::Picker, "Eyedropper"),
                        (SideButton::Pan, "Pan"),
                        (SideButton::Actions, "All actions"),
                        (SideButton::Ignore, "Ignore"),
                    ] {
                        ui.selectable_value(&mut self.pen.button, mode, name);
                    }
                });
                ui.checkbox(&mut self.pen.prediction, "S Pen motion prediction");
                if self.pen.prediction {
                    ui.small(self.prediction_source);
                }
                ui.checkbox(&mut self.pen.hover, "Show hover cursor");
                ui.checkbox(&mut self.pen.radial, "Click while hovering for quick tools");
                ui.checkbox(&mut self.pen.hold, "Hold pen tip for quick tools");
                ui.label("Slide to a tool and lift. Drag the center sideways for size or vertically for opacity.");
                ui.separator();
                ui.checkbox(&mut self.pen.guard, "Palm rejection");
                ui.add_enabled_ui(self.pen.guard, |ui| {
                    ui.checkbox(
                        &mut self.pen.hover_pan,
                        "Two-finger navigation during hover",
                    );
                });
                ui.checkbox(&mut self.finger_ink, "Draw with a finger");
                ui.checkbox(&mut self.pen.gestures, "Extra touch gestures");
                ui.label("Tap with two fingers to undo or three to redo. Hold to repeat.");
                ui.label("Swipe three down for the clipboard, scrub three to clear, tap four to hide panels.");
                ui.label(
                    "With finger drawing off, hold and drag one finger to sample color on lift.",
                );
            }
            Panel::Actions => {
                ui.horizontal_wrapped(|ui| {
                    for (t, name) in TOOLS {
                        if ui.selectable_label(self.tool == t, name).clicked() {
                            self.tool(t)
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for (name, p) in [
                        ("Pen and gestures", Panel::Pen),
                        ("Shapes & snapping", Panel::Snap),
                        ("Clipboard", Panel::Clipboard),
                        ("Gesture guide", Panel::Guide),
                        ("Brush", Panel::Brush),
                        ("Brush studio", Panel::Studio),
                        ("Layers", Panel::Layers),
                        ("Color", Panel::Color),
                        ("Files", Panel::Files),
                        ("Export", Panel::Export),
                    ] {
                        if ui.button(name).clicked() {
                            self.panel = p
                        }
                    }
                    if ui.button("Eyedropper").clicked() {
                        self.tool("picker")
                    }
                    if ui.button("Place image").clicked() {
                        self.place = true;
                        self.panel = Panel::Files
                    }
                    if ui.button("Undo").clicked() {
                        self.undo(false);
                        self.panel = Panel::None
                    }
                    if ui.button("Redo").clicked() {
                        self.undo(true);
                        self.panel = Panel::None
                    }
                    if ui.button("Panels").clicked() {
                        self.toggle_panels();
                        self.panel = Panel::None
                    }
                    if ui.button("View and panels").clicked() {
                        self.panel = Panel::View
                    }
                    if ui.button("Pen zoom and rotate").clicked() {
                        self.navigate_once()
                    }
                    if ui.button("Fit").clicked() {
                        self.fit();
                        self.panel = Panel::None
                    }
                });
            }

            _ => unreachable!(),
        }
    }
    fn popup(&mut self, ui: &mut Ui) {
        let which = self.panel;
        let mut open = true;
        let title = match which {
            Panel::Actions => "All actions",
            Panel::Pen => "Pen and gestures",
            Panel::Snap => "Shapes & snapping",
            Panel::Clipboard => "Clipboard",
            Panel::Studio => "Brush studio",
            Panel::Brush => "Brush and pen",
            Panel::Layers => "Layers",
            Panel::New => "New drawing",
            Panel::Artboard => "Drawing and artboard",
            Panel::RenameLayer => "Rename layer",
            Panel::SaveBrush => "Save brush",
            Panel::View => "View and panels",
            Panel::Guide => "Gesture guide",
            Panel::Licenses => "Licenses",
            Panel::Color => "Color",
            Panel::Files => "Drawings",
            _ => "Export",
        };
        let win = egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(if matches!(which, Panel::Pen | Panel::Snap) {
                360.
            } else {
                318.
            })
            .default_height(710.)
            .max_height((ui.ctx().content_rect().height() - 80.).max(80.))
            .vscroll(true);
        let window = win.show(ui.ctx(), |ui| {
            ui.spacing_mut().interact_size.y = 36.;
            match which {
                Panel::New | Panel::Artboard | Panel::SaveBrush | Panel::RenameLayer => {
                    self.form(ui)
                }
                Panel::View => self.view_panel(ui),
                Panel::Guide | Panel::Licenses => self.help(ui),
                Panel::Quick | Panel::Pen | Panel::Clipboard | Panel::Snap | Panel::Actions => {
                    self.control_panel(ui, which)
                }
                Panel::Brush => {
                    self.inspector(ui);
                    if button(ui, "Brush studio") {
                        self.panel = Panel::Studio
                    }
                    ui.add(Slider::new(&mut self.smoothing, 0.0..=1.).text("Smoothing"));
                    ui.add(Slider::new(&mut self.pressure, 0.45..=2.).text("Pressure"));
                    ui.checkbox(&mut self.finger_ink, "Draw with a finger");
                    if button(ui, "Pen and gestures") {
                        self.panel = Panel::Pen
                    }
                    if button(ui, "Shapes & snapping") {
                        self.panel = Panel::Snap
                    }
                }
                Panel::Studio => {
                    ui.add(Slider::new(&mut self.width, 1.0..=128.).text("Size"));
                    self.brush_ui(ui)
                }
                Panel::Layers => {
                    self.layers(ui);
                    ui.separator();
                    let i = self.state.layer;
                    let l = self.state.doc.layers[i].clone();
                    ui.horizontal(|ui| {
                        if ui.button("Up").clicked() && i > 0 {
                            self.change(|s| {
                                s.doc.layers.swap(i, i - 1);
                                s.layer -= 1
                            })
                        }
                        if ui.button("Down").clicked() && i + 1 < self.state.doc.layers.len() {
                            self.change(|s| {
                                s.doc.layers.swap(i, i + 1);
                                s.layer += 1
                            })
                        }
                        if ui
                            .button(if l.locked { "Unlock" } else { "Lock" })
                            .clicked()
                        {
                            self.change(|s| s.edit().locked = !l.locked)
                        }
                        if ui.button("Delete").clicked()
                            && !l.locked
                            && self.state.doc.layers.len() > 1
                        {
                            self.change(|s| {
                                s.doc.layers.remove(i);
                                s.layer = i.saturating_sub(1);
                                s.selected = None
                            })
                        }
                    });
                    if i != self.state.layer {
                        return;
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Rename").clicked() {
                            self.begin_form(Panel::RenameLayer)
                        }
                        if ui.button("Duplicate").clicked() {
                            self.duplicate_layer()
                        }
                        if ui.button("Clear paint").clicked() {
                            self.clear_layer(false)
                        }
                    });
                    let mut o = l.opacity;
                    if ui
                        .add(Slider::new(&mut o, 0.0..=1.0).text("Opacity"))
                        .changed()
                    {
                        self.change(|s| s.edit().opacity = o)
                    }
                    ui.horizontal_wrapped(|ui| {
                        for name in BLENDS {
                            if ui.selectable_label(l.blend == name, name).clicked() {
                                self.change(|s| s.edit().blend = name.into())
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Paint mask").clicked() {
                            self.mask_tool(false)
                        }
                        if ui.button("Restore mask").clicked() {
                            self.mask_tool(true)
                        }
                        if ui
                            .button(if l.mask_off {
                                "Enable mask"
                            } else {
                                "Disable mask"
                            })
                            .clicked()
                            && !l.locked
                        {
                            self.change(|s| s.edit().mask_off = !l.mask_off);
                            if self.tool.starts_with("mask") {
                                self.tool("ink")
                            }
                        }
                        if ui.button("Remove mask").clicked() {
                            self.clear_layer(true)
                        }
                        if ui.button("Copy layer").clicked() {
                            self.copy_content(false, false)
                        }
                        if ui.button("Paste layer").clicked() {
                            self.paste_layer()
                        }
                    });
                }
                Panel::Color => self.color_panel(ui),
                Panel::Files => {
                    if button(ui, "All actions") {
                        self.panel = Panel::Actions
                    }
                    if button(ui, "New drawing") {
                        self.begin_form(Panel::New)
                    }
                    if button(ui, "Save a copy") {
                        self.export("sketchcraft")
                    }
                    if button(ui, "Rename drawing / Artboard settings") {
                        self.begin_form(Panel::Artboard)
                    }
                    if button(ui, "View and panels") {
                        self.panel = Panel::View
                    }
                    if button(ui, "Help and licenses") {
                        self.panel = Panel::Guide
                    }
                    if button(ui, "Open Alpine Lake") {
                        self.replace(Document::sample())
                    }
                    ui.separator();
                    ui.checkbox(&mut self.place, "Place as one image");
                    #[cfg(target_os = "android")]
                    if ui.button(format!("PDF page  {}", self.pdf_page)).clicked() {
                        self.drafts.field = Some((super::controls::Field::Page, false))
                    }
                    #[cfg(not(target_os = "android"))]
                    ui.add(
                        egui::DragValue::new(&mut self.pdf_page)
                            .range(1..=100000)
                            .prefix("PDF page  "),
                    );
                    #[cfg(target_os = "android")]
                    if button(
                        ui,
                        if self.place {
                            "Place from Android Files…"
                        } else {
                            "Open from Android Files…"
                        },
                    ) {
                        self.open_picker()
                    }
                    ui.separator();
                    ui.label(self.dir.display().to_string());
                    if let Ok(dir) = std::fs::read_dir(&self.dir) {
                        let mut entries: Vec<_> = dir
                            .flatten()
                            .map(|e| e.path())
                            .filter(|p| {
                                p.is_file()
                                    && !p.file_name().unwrap().to_string_lossy().starts_with('.')
                            })
                            .collect();
                        entries.sort();
                        for p in entries {
                            if button(ui, &p.file_name().unwrap().to_string_lossy()) {
                                self.open_local(p);
                            }
                        }
                    }
                }
                Panel::Export => {
                    ui.label("Save a new copy");
                    #[cfg(target_os = "android")]
                    ui.checkbox(&mut self.use_picker, "Choose destination in Android Files");
                    #[cfg(target_os = "android")]
                    if !self.use_picker {
                        ui.label(self.dir.display().to_string());
                    }
                    #[cfg(not(target_os = "android"))]
                    ui.label(self.dir.display().to_string());
                    for (key, label) in [
                        ("sketchcraft", "SketchCraft project"),
                        ("dxf", "DXF centerlines"),
                        ("psd", "Photoshop layers"),
                        ("ora", "OpenRaster layers"),
                        ("svg", "SVG"),
                        ("svgz", "SVGZ"),
                        ("pdf", "PDF"),
                        ("png", "PNG"),
                        ("transparent", "Transparent PNG"),
                        ("jpg", "JPEG"),
                        ("webp", "WebP"),
                        ("bmp", "BMP"),
                        ("gif", "GIF"),
                        ("tiff", "TIFF"),
                        ("tga", "TGA"),
                    ] {
                        if button(ui, label) {
                            self.export(key)
                        }
                    }
                }
                Panel::None => (),
            }
            ui.separator();
            ui.label(&self.status);
            if button(
                ui,
                if matches!(
                    which,
                    Panel::New
                        | Panel::Artboard
                        | Panel::Color
                        | Panel::RenameLayer
                        | Panel::SaveBrush
                ) {
                    "Cancel"
                } else {
                    "Done"
                },
            ) {
                self.panel = Panel::None
            }
        });
        let outside = window.is_some_and(|w| {
            ui.input(|e| {
                e.pointer.primary_pressed()
                    && e.pointer.interact_pos().is_some_and(|p| {
                        !w.response.rect.contains(p)
                            && self.stage.contains(Point::new(p.x as f64, p.y as f64))
                    })
            })
        });
        if !open || outside {
            self.panel = Panel::None
        }
    }
}
