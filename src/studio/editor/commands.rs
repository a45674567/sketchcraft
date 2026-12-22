use super::*;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Workspace {
    pub left_handed: bool,
    pub hide_tools: bool,
    pub hide_inspector: bool,
    pub device_theme: bool,
    pub palette: Vec<[u8; 3]>,
    pub recent: Vec<[u8; 3]>,
    pub software: bool,
}
impl Default for Workspace {
    fn default() -> Self {
        Self {
            left_handed: false,
            hide_tools: false,
            hide_inspector: false,
            device_theme: false,
            software: false,
            palette: [
                "#183c42", "#256376", "#349b94", "#8ec7b1", "#f7d597", "#f58a55", "#c55338",
                "#242628", "#667477", "#bcc6bf", "#fbf6e8", "#b296cc", "#e8a2a1", "#815644",
            ]
            .map(|hex| rgb(hex).unwrap())
            .to_vec(),
            recent: vec![],
        }
    }
}
impl Workspace {
    fn promote(list: &mut Vec<[u8; 3]>, color: [u8; 3], limit: usize) {
        list.retain(|&c| c != color);
        list.insert(0, color);
        list.truncate(limit);
    }
    pub fn remember(&mut self, color: [u8; 3]) {
        Self::promote(&mut self.recent, color, 8)
    }
    pub fn save_color(&mut self, color: [u8; 3]) {
        Self::promote(&mut self.palette, color, 14)
    }
}
impl Editor {
    pub fn apply_color(&mut self, color: [u8; 3]) {
        self.color = color;
        self.workspace.remember(color);
        if self.tool == "select" && self.state.selection().is_some_and(|m| m.tiles.is_empty()) {
            let mut mark = self.state.selection().unwrap().clone();
            if mark.color != self.hex() {
                mark.color = self.hex();
                self.update(mark)
            }
        }
    }
    pub fn set_artboard(
        &mut self,
        name: &str,
        size: [u32; 2],
        paper: &str,
        grain: bool,
    ) -> Result<()> {
        let name = name.trim();
        if name.is_empty() || name.encode_utf16().count() > 100 {
            return Err("Enter a drawing name up to 100 characters".into());
        }
        if !size.iter().all(|x| (1..=8192).contains(x)) {
            return Err("Dimensions must be 1 to 8192 pixels".into());
        }
        rgb(paper)?;
        let resize = size != [self.state.doc.width, self.state.doc.height];
        self.change(|s| {
            s.doc.name = name.to_string();
            [s.doc.width, s.doc.height] = size;
            s.doc.paper = paper.into();
            s.doc.grain = grain;
        });
        self.fit_next |= resize;
        Ok(())
    }
    pub fn rename_layer(&mut self, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() || name.encode_utf16().count() > 100 {
            return Err("Enter a layer name up to 100 characters".into());
        }
        self.change(|s| s.edit().name = name.into());
        Ok(())
    }
    pub fn duplicate_layer(&mut self) {
        self.change(|s| {
            let mut copy = s.current().clone();
            copy.name = format!("{} copy", copy.name.chars().take(47).collect::<String>());
            for mark in &mut copy.items {
                Arc::make_mut(mark).renew()
            }
            s.doc.layers.insert(s.layer, Arc::new(copy));
            s.selected = None
        })
    }
    pub fn clear_layer(&mut self, mask: bool) {
        if !self.writable() || !self.state.current().items.iter().any(|m| m.mask() == mask) {
            return;
        }
        self.change(|s| {
            s.edit().items.retain(|m| m.mask() != mask);
            if mask {
                s.edit().mask_off = false
            }
            s.selected = None
        });
        if mask && self.tool.starts_with("mask") {
            self.tool("ink")
        }
    }
    pub fn mask_tool(&mut self, restore: bool) {
        if !self.writable() {
            return;
        }
        if self.state.current().mask_off {
            self.change(|s| s.edit().mask_off = false)
        }
        self.width = 48.;
        self.alpha = 1.;
        self.tool(if restore { "maskRestore" } else { "maskHide" })
    }
    pub fn select_at(&mut self, p: Point) {
        self.state.selected = None;
        self.node = 0;
        for (i, l) in self.state.doc.layers.iter().enumerate() {
            if l.locked || l.off || l.opacity == 0. {
                continue;
            }
            if let Some(j) = self.viewport.hit(i, l, p, 5. / self.zoom) {
                self.state.layer = i;
                self.state.selected = Some(j);
                let m = &l.items[j];
                if let Ok(c) = rgb(&m.color) {
                    self.color = c
                }
                if let Some(w) = m.width {
                    self.width = w
                }
                self.alpha = m.alpha;
                self.library.load_mark(m);
                break;
            }
        }
    }
    pub fn apply_style(&mut self) -> Result<()> {
        let Some(original) = self.state.selection() else {
            return Ok(());
        };
        let mut m = original.clone();
        m.alpha = self.alpha;
        if m.tiles.is_empty() {
            m.color = self.hex();
            if m.kind == "curve" {
                m.width = Some(self.width);
                m.curve()?;
            } else if !m.points.is_empty() && m.width != Some(self.width) {
                let smooth = m
                    .extra
                    .get("smoothing")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(self.smoothing);
                let rebuilt = Mark::stroke(
                    &m.kind,
                    m.points.clone(),
                    &m.color,
                    self.width,
                    m.alpha,
                    smooth,
                    0.,
                )?;
                m.d = rebuilt.d;
                m.bounds = rebuilt.bounds;
                m.width = rebuilt.width;
                // The scale origin is the bounds center. Preserve world placement.
                let before = original.transform().as_coeffs();
                let after = m.transform().as_coeffs();
                m.x += before[4] - after[4];
                m.y += before[5] - after[5];
            }
        }
        self.update(m);
        Ok(())
    }
    pub fn view(&mut self, zoom: f64, angle: f64) {
        let p = self.stage.center();
        self.anchor(p, self.camera().inverse() * p, zoom, angle)
    }
    pub fn toggle_panels(&mut self) {
        self.panels = !self.panels;
        if self.panels && self.workspace.hide_tools && self.workspace.hide_inspector {
            self.workspace.hide_tools = false;
            self.workspace.hide_inspector = false
        }
    }
    pub fn shortcut(&mut self, key: &str, command: bool, shift: bool) -> bool {
        if key == "escape" {
            self.cancel();
            if self.panel == Panel::None {
                self.first.clear();
                self.state.selected = None
            }
            self.panel = Panel::None;
            return true;
        }
        if self.panel != Panel::None || self.drag.is_some() {
            return false;
        }
        if command {
            match key {
                "z" => self.undo(shift),
                "y" => self.undo(true),
                "s" => self.export("sketchcraft"),
                "o" => {
                    self.place = false;
                    #[cfg(target_os = "android")]
                    self.open_picker();
                    #[cfg(not(target_os = "android"))]
                    {
                        self.panel = Panel::Files
                    }
                }
                _ => return false,
            }
        } else {
            match key {
                "z" => self.undo(false),
                "y" => self.undo(true),
                "0" => self.fit(),
                "tab" => self.toggle_panels(),
                "q" => {
                    self.quick_center = None;
                    self.panel = Panel::Quick
                }
                "c" => self.panel = Panel::Color,
                "space" => self.space_pan = true,
                "enter" if self.tool == "curve" => self.tool("select"),
                "delete" if self.tool == "curve" => {
                    if self.first.len() <= 2 {
                        if self.first.len() == 2 {
                            self.undo(false)
                        }
                        self.first.clear()
                    } else if let Some(mut m) = self.state.selection().cloned() {
                        m.nodes.pop();
                        if m.curve().is_ok() {
                            let nodes = m.nodes.clone();
                            self.update(m);
                            self.first = nodes
                        }
                    }
                }
                "delete"
                    if self.tool == "select"
                        && self.state.selected.is_some()
                        && self.writable() =>
                {
                    self.change(|s| {
                        if let Some(j) = s.selected.take() {
                            s.edit().items.remove(j);
                        }
                    })
                }
                _ => self.tool(match key {
                    "f" => "fill",
                    "s" => "smudge",
                    "a" => "lasso",
                    "v" => "select",
                    "b" => "ink",
                    "p" => "pencil",
                    "e" => "erase",
                    "l" => "line",
                    "n" => "curve",
                    "r" => "rect",
                    "o" => "ellipse",
                    "h" => "hand",
                    "i" => "picker",
                    _ => return false,
                }),
            }
        }
        true
    }
}
