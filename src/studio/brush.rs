use super::{
    editor::{Editor, Panel},
    files,
    model::{rgb, Mark},
};
use crate::{Command, Kernel, Result, Sample, Tip};
use egui::{Slider, Ui};
use photocraft_paint::brush::PatternStyle;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::Path;
#[derive(Clone, Serialize, Deserialize)]
pub struct Brush {
    pub name: String,
    pub width: u8,
    tip: Tip,
}
#[derive(Serialize, Deserialize)]
struct Pack {
    version: u8,
    format: String,
    brushes: Vec<Brush>,
}
pub struct Library {
    pub current: Brush,
    presets: Vec<Brush>,
    saved: Vec<Brush>,
    preview: Option<(String, egui::TextureHandle, egui::Context)>,
}
impl Library {
    pub fn new(dir: &Path) -> Self {
        let presets: Vec<Brush> =
            serde_json::from_str(include_str!("../../assets/brushes.json")).unwrap();
        let mut l = Self {
            current: presets[0].clone(),
            presets,
            saved: vec![],
            preview: None,
        };
        let _ = l.read(&dir.join(".custom.skbrushes"));
        l
    }
    pub fn read(&mut self, path: &Path) -> Result<usize> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        self.import(&bytes)
    }
    pub fn import(&mut self, bytes: &[u8]) -> Result<usize> {
        if bytes.len() > 256000 {
            return Err("Library too large".into());
        }
        let pack: Pack = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if pack.format != "SketchCraft brushes" || pack.version != 1 || pack.brushes.len() > 24 {
            return Err("Invalid brush file".into());
        }
        let mut next = self.saved.clone();
        for b in pack.brushes {
            if !(1..=128).contains(&b.width)
                || b.name.trim().is_empty()
                || b.name.encode_utf16().count() > 30
            {
                return Err("Invalid brush".into());
            }
            b.tip.apply(&mut Default::default())?;
            if !self
                .presets
                .iter()
                .chain(&next)
                .any(|a| a.name.eq_ignore_ascii_case(&b.name))
            {
                next.push(b)
            }
        }
        if next.len() > 24 {
            return Err("Library limit is 24".into());
        }
        let n = next.len() - self.saved.len();
        self.saved = next;
        Ok(n)
    }
    pub fn suggest_name(&self) -> String {
        (1..=25)
            .map(|i| format!("Custom {i}"))
            .find(|n| !self.saved.iter().any(|b| b.name.eq_ignore_ascii_case(n)))
            .unwrap()
    }
    pub fn save_copy(&mut self, name: &str, width: f64, dir: &Path) -> Result<()> {
        let name = name.trim();
        if self.saved.len() >= 24 {
            return Err("Library limit is 24".into());
        }
        if name.is_empty()
            || name.encode_utf16().count() > 30
            || self
                .saved
                .iter()
                .chain(&self.presets)
                .any(|b| b.name.eq_ignore_ascii_case(name))
        {
            return Err("Use a unique brush name up to 30 characters".into());
        }
        let mut b = self.current.clone();
        b.width = width.round().clamp(1., 128.) as u8;
        b.name = name.into();
        self.saved.push(b.clone());
        if let Err(e) = self.persist(dir) {
            self.saved.pop();
            return Err(e);
        }
        self.current = b;
        Ok(())
    }
    pub fn delete_current(&mut self, dir: &Path) -> Result<()> {
        let index = self
            .saved
            .iter()
            .position(|b| b.name == self.current.name)
            .ok_or("Choose a custom preset")?;
        let removed = self.saved.remove(index);
        if let Err(e) = self.persist(dir) {
            self.saved.insert(index, removed);
            return Err(e);
        }
        self.current = self.presets[0].clone();
        Ok(())
    }
    pub fn load_mark(&mut self, m: &Mark) {
        if !matches!(m.kind.as_str(), "paint" | "soft") || m.points.is_empty() {
            return;
        }
        let mut b = self.presets[0].clone();
        b.name = m
            .extra
            .get("brushName")
            .and_then(|v| v.as_str())
            .unwrap_or("Stroke")
            .into();
        b.width = m.width.unwrap_or(32.).clamp(1., 128.) as u8;
        if let Some(tip) = m
            .extra
            .get("tip")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
        {
            b.tip = tip
        } else if m.kind == "soft" {
            b.tip.hardness = 5
        }
        self.current = b
    }
    fn bytes(&self) -> Result<Vec<u8>> {
        serde_json::to_vec(&Pack {
            version: 1,
            format: "SketchCraft brushes".into(),
            brushes: self.saved.clone(),
        })
        .map_err(|e| e.to_string())
    }
    pub fn persist(&self, dir: &Path) -> Result<()> {
        files::save(&dir.join(".custom.skbrushes"), &self.bytes()?)
    }
    pub fn paint(
        &self,
        samples: Vec<Sample>,
        color: &str,
        width: f64,
        opacity: f64,
        smoothing: f64,
    ) -> Result<Mark> {
        let tip = self.current.tip.clone();
        let width = width.round().clamp(1., 128.);
        let seed = samples.first().map_or(0, |p| p[5] as u32);
        let mut data = Kernel::default().command(Command::Stroke {
            kind: "paint".into(),
            points: samples.clone(),
            width,
            smoothing,
            rgb: rgb(color)?,
            seed,
            tip: Some(tip.clone()),
        })?;
        let fields = json!({"kind":"paint","alpha":opacity,"color":color,"width":width,"seed":seed,"smoothing":smoothing,"brushName":self.current.name,"tip":tip,"points":samples});
        data.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        serde_json::from_value(data).map_err(|e| e.to_string())
    }
}
impl Editor {
    pub(super) fn brush_ui(&mut self, ui: &mut Ui) {
        let key = format!(
            "{}:{}:{}",
            serde_json::to_string(&self.library.current).unwrap_or_default(),
            self.width,
            self.hex()
        );
        if self
            .library
            .preview
            .as_ref()
            .is_none_or(|(old, _, ctx)| *old != key || ctx != ui.ctx())
        {
            let points = (0..=36)
                .map(|i| {
                    let t = i as f64 / 36.;
                    [
                        40. + t * 272.,
                        55. + 18. * (std::f64::consts::TAU * t).sin(),
                        0.1 + 0.9 * (std::f64::consts::PI * t).sin(),
                        0.,
                        0.,
                        i as f64 * 7.,
                    ]
                })
                .collect();
            if let Ok(mark) = self
                .library
                .paint(points, &self.hex(), self.width.min(80.), 1., 0.)
            {
                let mut doc = super::model::Document::blank("Preview", 352, 110);
                if self.color.iter().map(|v| *v as usize).sum::<usize>() > 420 {
                    doc.paper = "#242e34".into()
                }
                doc.layer(0).items.push(std::sync::Arc::new(mark));
                if let Ok(img) = super::raster::render(&doc, true) {
                    let tex = ui.ctx().load_texture(
                        "brush preview",
                        egui::ColorImage::from_rgba_unmultiplied([352, 110], &img),
                        Default::default(),
                    );
                    self.library.preview = Some((key, tex, ui.ctx().clone()));
                }
            }
        }
        if let Some((_, preview, _)) = &self.library.preview {
            ui.image((preview.id(), egui::vec2(288., 90.)));
        }

        ui.horizontal_wrapped(|ui| {
            for b in self.library.presets.iter().chain(&self.library.saved) {
                if ui
                    .selectable_label(b.name == self.library.current.name, &b.name)
                    .clicked()
                {
                    self.library.current = b.clone();
                    self.width = b.width as f64;
                }
            }
        });
        let tip = &mut self.library.current.tip;
        ui.add(Slider::new(&mut tip.hardness, 0..=100).text("Hardness"));
        ui.add(Slider::new(&mut tip.flow, 1..=100).text("Flow"));
        ui.add(Slider::new(&mut tip.spacing, 5..=150).text("Spacing"));
        ui.add(Slider::new(&mut tip.roundness, 10..=100).text("Roundness"));
        ui.add(Slider::new(&mut tip.angle, -90..=90).text("Angle"));
        use PatternStyle::*;
        ui.horizontal_wrapped(|ui| {
            for (label, t) in [
                ("Solid", None),
                ("Paper", Some(Paper)),
                ("Canvas", Some(Canvas)),
                ("Noise", Some(Noise)),
                ("Dots", Some(Dots)),
                ("Wash", Some(Wash)),
            ] {
                ui.selectable_value(&mut tip.texture, t, label);
            }
        });
        if tip.texture.is_some() {
            ui.add(Slider::new(&mut tip.depth, 0..=100).text("Depth"));
            ui.add(Slider::new(&mut tip.scale, 25..=300).text("Scale"));
        }
        ui.checkbox(&mut tip.pressure, "Pressure controls size");
        ui.checkbox(&mut tip.transfer, "Pressure controls opacity");
        ui.horizontal_wrapped(|ui| {
            if ui.button("Use brush").clicked() {
                self.width = self.width.round().clamp(1., 128.);
                self.tool("paint")
            }
            if ui.button("Save copy").clicked() {
                self.begin_form(Panel::SaveBrush)
            }
            if self
                .library
                .saved
                .iter()
                .any(|b| b.name == self.library.current.name)
                && ui.button("Delete preset").clicked()
            {
                if let Err(e) = self.library.delete_current(&self.dir) {
                    self.status = e
                }
            }
            if !self.library.saved.is_empty() && ui.button("Export brushes").clicked() {
                let pack = self.library.bytes();
                self.export_data("Brushes".into(), "skbrushes".into(), move || pack);
            }
            if let Some(m) = self
                .state
                .selection()
                .filter(|m| matches!(m.kind.as_str(), "paint" | "soft") && !m.points.is_empty())
            {
                if ui.button("Update stroke").clicked() {
                    match self.library.paint(
                        m.points.clone(),
                        &self.hex(),
                        self.width,
                        self.alpha,
                        self.smoothing,
                    ) {
                        Ok(mut next) => {
                            next.x = m.x;
                            next.y = m.y;
                            next.scale = m.scale;
                            self.update(next)
                        }
                        Err(e) => self.status = e,
                    }
                }
            }
        });
    }
}
