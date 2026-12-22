//! Pen-accessible dialogs shared by the two native hosts.
use super::{
    editor::{Editor, Panel},
    model::rgb,
};
use egui::{vec2, Color32, Slider, Stroke, Ui};

#[cfg(target_os = "android")]
#[derive(Clone, Copy)]
pub(super) enum Field {
    Name,
    Hex,
    Width,
    Height,
    Page,
}

#[derive(Default)]
pub(super) struct Drafts {
    pub paper: String,
    pub grain: bool,
    old: Option<[u8; 3]>,
    mixed: egui::ecolor::Hsva,
    pub hex: String,
    pub licenses: String,
    license_page: usize,
    #[cfg(target_os = "android")]
    pub field: Option<(Field, bool)>,
}
fn swatch(ui: &mut Ui, c: [u8; 3], size: f32) -> bool {
    let [r, g, b] = c;
    ui.add_sized(
        [size, 30.],
        egui::Button::new("")
            .fill(Color32::from_rgb(r, g, b))
            .stroke(Stroke::new(1., ui.visuals().weak_text_color())),
    )
    .clicked()
}
// Interpolate the wheel in display RGB, as in the original color picker.
fn hsv(c: [u8; 3]) -> egui::ecolor::Hsva {
    egui::ecolor::Hsva::from_rgb(c.map(|v| v as f32 / 255.))
}
fn channels(c: egui::ecolor::Hsva) -> [u8; 3] {
    c.to_rgb().map(|v| (v * 255.).round() as u8)
}
fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}
fn parse(text: &str) -> crate::Result<[u8; 3]> {
    let s = text.trim();
    rgb(&format!("#{}", s.strip_prefix('#').unwrap_or(s)))
}
impl Editor {
    pub(super) fn begin_form(&mut self, p: Panel) {
        let doc = &self.state.doc;
        self.next_name = match p {
            Panel::New => {
                self.new_size = [1600, 1200];
                "Untitled".into()
            }
            Panel::Artboard => {
                self.new_size = [doc.width, doc.height];
                self.drafts.paper = doc.paper.clone();
                self.drafts.grain = doc.grain;
                doc.name.clone()
            }
            Panel::SaveBrush => self.library.suggest_name(),
            Panel::RenameLayer => self.state.current().name.clone(),
            _ => return,
        };
        self.panel = p;
    }
    pub(super) fn form(&mut self, ui: &mut Ui) {
        let p = self.panel;
        ui.label("Name");
        #[cfg(target_os = "android")]
        if ui.button(&self.next_name).clicked() {
            self.drafts.field = Some((Field::Name, false))
        }
        #[cfg(not(target_os = "android"))]
        ui.add(egui::TextEdit::singleline(&mut self.next_name).char_limit(100));
        if matches!(p, Panel::New | Panel::Artboard) {
            for (i, label) in ["Width", "Height"].iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(*label);
                    ui.add(
                        Slider::new(
                            &mut self.new_size[i],
                            (if p == Panel::New { 16 } else { 1 })..=8192,
                        )
                        .show_value(!cfg!(target_os = "android")),
                    );
                    #[cfg(target_os = "android")]
                    if ui.button(format!("{} px", self.new_size[i])).clicked() {
                        self.drafts.field =
                            Some((if i == 0 { Field::Width } else { Field::Height }, false))
                    }
                });
            }
            if p == Panel::Artboard {
                ui.label("Paper color");
                ui.horizontal(|ui| {
                    #[cfg(not(target_os = "android"))]
                    ui.add(egui::TextEdit::singleline(&mut self.drafts.paper).desired_width(92.));
                    #[cfg(target_os = "android")]
                    if ui.button(&self.drafts.paper).clicked() {
                        self.drafts.field = Some((Field::Hex, false))
                    }
                    if let Ok(c) = parse(&self.drafts.paper) {
                        swatch(ui, c, 36.);
                    }
                    if ui.button("Use brush color").clicked() {
                        self.drafts.paper = self.hex()
                    }
                });
                ui.checkbox(&mut self.drafts.grain, "Paper grain");
                ui.small("Changing the paper size preserves artwork beyond its edges.");
            } else {
                ui.small("Save a copy to keep the current drawing.");
            }
        }
        if ui
            .button(if p == Panel::New { "Create" } else { "Apply" })
            .clicked()
        {
            let name = self.next_name.trim().to_string();
            let result = match p {
                Panel::New => self.create_drawing(&name),
                Panel::Artboard => parse(&self.drafts.paper).and_then(|c| {
                    self.set_artboard(&name, self.new_size, &hex(c), self.drafts.grain)
                }),
                Panel::SaveBrush => self.library.save_copy(&name, self.width, &self.dir),
                Panel::RenameLayer => self.rename_layer(&name),
                _ => unreachable!(),
            };
            match result {
                Ok(()) => {
                    self.panel = match p {
                        Panel::SaveBrush => Panel::Studio,
                        Panel::RenameLayer => Panel::Layers,
                        _ => Panel::None,
                    }
                }
                Err(e) => self.status = e,
            }
        }
    }
    fn create_drawing(&mut self, name: &str) -> crate::Result<()> {
        if name.encode_utf16().count() > 100 {
            return Err("Use a shorter name".into());
        }
        self.replace(super::model::Document::blank(
            if name.is_empty() { "Untitled" } else { name },
            self.new_size[0],
            self.new_size[1],
        ));
        Ok(())
    }
    pub(super) fn reset_mixer(&mut self) {
        self.drafts.old = None;
        self.drafts.hex.clear()
    }
    pub(super) fn mix(&mut self, c: [u8; 3]) {
        self.drafts.mixed = hsv(c);
        self.drafts.hex = hex(c)
    }
    pub(super) fn color_panel(&mut self, ui: &mut Ui) {
        let old = self.color;
        if self.drafts.old.is_none() {
            self.drafts.old = Some(old);
            self.mix(old)
        }
        let mut c = channels(self.drafts.mixed);
        ui.horizontal(|ui| {
            ui.label("Original");
            if swatch(ui, old, 58.) {
                self.mix(old);
                c = old
            }
            ui.label("New");
            swatch(ui, c, 58.);
        });
        let (rect, response) = ui
            .horizontal(|ui| {
                ui.add_space(((ui.available_width() - 186.) * 0.5).max(0.));
                ui.allocate_exact_size(vec2(186., 186.), egui::Sense::click_and_drag())
            })
            .inner;
        let center = rect.center();
        let radius = rect.width() / 2. - 5.;
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(center, Color32::WHITE);
        for i in 0..=72 {
            let h = i as f32 / 72.;
            let pos = center + egui::Vec2::angled(h * std::f32::consts::TAU) * radius;
            let [r, g, b] = channels(egui::ecolor::Hsva::new(h, 1., 1., 1.));
            mesh.colored_vertex(pos, Color32::from_rgb(r, g, b));
            if i > 0 {
                mesh.add_triangle(0, i, i + 1)
            }
        }
        ui.painter().add(mesh);
        let hsv = &mut self.drafts.mixed;
        if let Some(pos) = response.interact_pointer_pos() {
            let d = pos - center;
            hsv.s = (d.length() / radius).min(1.);
            hsv.h = (d.angle() / std::f32::consts::TAU).rem_euclid(1.);
        }
        let marker = center + egui::Vec2::angled(hsv.h * std::f32::consts::TAU) * radius * hsv.s;
        ui.painter()
            .circle_stroke(marker, 6., Stroke::new(3., Color32::BLACK));
        ui.painter()
            .circle_stroke(marker, 6., Stroke::new(1.5, Color32::WHITE));
        // Keep display RGB exact when opening the wheel. A two-decimal
        // floating point slider would round brightness on its first frame.
        let mut value = (hsv.v * 255.).round() as u8;
        if ui
            .add(Slider::new(&mut value, 0..=255).text("Brightness"))
            .changed()
            || response.interact_pointer_pos().is_some()
        {
            hsv.v = value as f32 / 255.;
            c = channels(*hsv);
            self.drafts.hex = hex(c)
        }
        for (i, n) in ["Red", "Green", "Blue"].iter().enumerate() {
            if ui.add(Slider::new(&mut c[i], 0..=255).text(*n)).changed() {
                self.mix(c)
            }
        }
        ui.horizontal(|ui| {
            ui.label("Hex");
            #[cfg(not(target_os = "android"))]
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.drafts.hex)
                        .desired_width(100.)
                        .char_limit(7),
                )
                .changed()
            {
                if let Ok(next) = parse(&self.drafts.hex) {
                    self.drafts.mixed = self::hsv(next);
                    c = next
                }
            }
            #[cfg(target_os = "android")]
            if ui.button(&self.drafts.hex).clicked() {
                self.drafts.field = Some((Field::Hex, false))
            }
            if ui.button("Save swatch").clicked() {
                self.workspace.save_color(c)
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Apply color").clicked() {
                match parse(&self.drafts.hex) {
                    Ok(value) => {
                        self.apply_color(value);
                        self.panel = Panel::None
                    }
                    Err(e) => self.status = e,
                }
            }
            if ui.button("Eyedropper").clicked() {
                self.tool("picker")
            }
        });
        for (title, colors) in [
            ("Recent", self.workspace.recent.clone()),
            ("Palette", self.workspace.palette.clone()),
        ] {
            if colors.is_empty() {
                continue;
            }
            ui.label(title);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                for color in colors {
                    if swatch(ui, color, 32.) {
                        self.mix(color)
                    }
                }
            });
        }
    }
    pub(super) fn view_panel(&mut self, ui: &mut Ui) {
        ui.heading("Canvas");
        ui.horizontal_wrapped(|ui| {
            for (label, z, a) in [
                ("Zoom out", self.zoom * 0.8, self.angle),
                ("Zoom in", self.zoom * 1.25, self.angle),
                ("Actual size", 1., self.angle),
                ("Straighten", self.zoom, 0.),
            ] {
                if ui.button(label).clicked() {
                    self.view(z, a)
                }
            }
            if ui.button("Fit drawing").clicked() {
                self.fit()
            }
            if ui.button("Pen zoom and rotate").clicked() {
                self.navigate_once()
            }
        });
        ui.heading("Layout");
        if ui
            .checkbox(&mut self.workspace.hide_tools, "Hide tools")
            .changed()
        {
            self.panels = true
        }
        if ui
            .checkbox(&mut self.workspace.hide_inspector, "Hide brush and layers")
            .changed()
        {
            self.panels = true
        }
        ui.checkbox(&mut self.workspace.left_handed, "Left-handed layout");
        ui.heading("Appearance");
        ui.horizontal_wrapped(|ui| {
            for (name, mode) in [
                ("Light", Some(false)),
                ("Dark", Some(true)),
                ("Use device theme", None),
            ] {
                if ui
                    .selectable_label(
                        mode == (!self.workspace.device_theme).then_some(self.dark),
                        name,
                    )
                    .clicked()
                {
                    self.workspace.device_theme = mode.is_none();
                    self.dark = mode.unwrap_or(self.device_dark)
                }
            }
        });
    }
    pub(super) fn help(&mut self, ui: &mut Ui) {
        if self.panel == Panel::Guide {
            ui.heading("Pen");
            ui.label("Hold a still tip to open quick tools. Slide toward a tool and lift. Drag the center sideways for size or vertically for opacity. Pause at the end of a stroke to straighten it.");
            ui.heading("Touch");
            for line in ["One finger pans. Hold and drag to sample a color when finger drawing is off.","Pinch, twist or slide two fingers to navigate. Pinch in quickly to fit.","Tap two fingers to undo or three to redo. Hold to repeat.","Swipe three fingers down for the clipboard. Scrub back and forth to clear paint and keep the mask.","Tap four fingers to hide or restore panels."]{ui.label(line);}
            ui.heading("Editing");
            ui.label("Select a mark to move or restyle it. With Bézier, tap corners or drag to extend handles. Finish the curve, then drag squares to move anchors and circles to edit handles.");
            ui.label("Tap the drawing name to open files, rename or resize the artboard. Save a copy before starting a new project.");
            if ui.button("Licenses").clicked() {
                self.panel = Panel::Licenses
            }
        } else {
            let text = &self.drafts.licenses;
            if text.is_empty() {
                ui.label("SketchCraft · MPL-2.0\nRust engine · MIT or Apache-2.0\nDependency notices are in assets/licenses.txt in the APK.");
                return;
            }
            let pages: Vec<_> = text.lines().collect();
            let count = pages.len().div_ceil(50).max(1);
            ui.add(Slider::new(&mut self.drafts.license_page, 0..=count - 1).text("Page"));
            ui.label(
                pages
                    .iter()
                    .skip(self.drafts.license_page * 50)
                    .take(50)
                    .copied()
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wheel_preserves_exact_hex_on_open() {
        let mut e = Editor::new("build/rgb-test".into());
        let ctx = egui::Context::default();
        e.panel = Panel::Color;
        for color in [
            [24, 58, 67],
            [254, 3, 42],
            [4, 8, 7],
            [0, 0, 0],
            [255, 255, 255],
        ] {
            e.color = color;
            e.reset_mixer();
            for _ in 0..2 {
                let mut out = ctx.run_ui(Default::default(), |ui| e.ui(ui));
                out.textures_delta.clear();
            }
            assert_eq!(e.drafts.hex, hex(color));
            assert_eq!(channels(e.drafts.mixed), color);
        }
    }
}
