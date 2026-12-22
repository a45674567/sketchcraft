use super::*;
use std::path::Path;

fn persist(dir: &Path, prefs: Preferences, doc: Option<&Document>, preserve: bool) -> Result<()> {
    if let Ok(data) = serde_json::to_vec(&prefs) {
        let _ = files::save(&dir.join(".settings.json"), &data);
    }
    let Some(doc) = doc else { return Ok(()) };
    let recovery = dir.join(".recovery.sketchcraft");
    let data = files::pack(doc)?;
    if preserve {
        // Keep the unreadable original available for repair before replacing it.
        let original = std::fs::File::open(&recovery).map_err(|err| err.to_string())?;
        files::export_stream(dir, "Recovery backup", "sketchcraft", original)?;
    }
    files::save(&recovery, &data)
}

impl Editor {
    fn preferences(&self) -> Preferences {
        Preferences {
            workspace: self.workspace.clone(),
            dark: self.dark,
            finger_ink: self.finger_ink,
            pressure: self.pressure,
            recognize: self.recognize,
            delay: self.delay,
            smoothing: self.smoothing,
            width: self.width,
            alpha: self.alpha,
            color: self.color,
            grid: 0.,
            snap: Some(self.snap),
            pen: self.pen,
        }
    }
    fn finish_save(&mut self, result: Result<()>) {
        match result {
            Ok(()) => {
                self.preserve_recovery = false;
                if !self.dirty && self.status == "Editing" {
                    self.status = "Saved".into()
                }
            }
            Err(e) => {
                self.dirty = true;
                self.status = format!("Save failed: {e}");
                self.dirty_at = self.time + 5.
            }
        }
    }
    fn join_save(&mut self) {
        if let Some(handle) = self.saving.take() {
            self.finish_save(
                handle
                    .join()
                    .unwrap_or_else(|_| Err("Autosave interrupted".into())),
            );
        }
    }
    // At most one writer can use the recovery path. Edits after the snapshot
    // independently set dirty again, even before the previous save completes.
    pub fn autosave(&mut self) -> bool {
        let done = self.saving.as_ref().is_some_and(|h| h.is_finished());
        if done {
            self.join_save()
        }
        if self.saving.is_some() || !self.dirty || self.time < self.dirty_at {
            return done;
        }
        let dir = self.dir.clone();
        let doc = self.state.doc.clone();
        let prefs = self.preferences();
        let preserve = self.preserve_recovery;
        match std::thread::Builder::new()
            .name("sketchcraft-recovery".into())
            .spawn(move || persist(&dir, prefs, Some(&doc), preserve))
        {
            Ok(handle) => {
                self.dirty = false;
                self.saving = Some(handle);
            }
            Err(err) => self.finish_save(Err(err.to_string())),
        }
        true
    }
    // Lifecycle checkpoints must finish any pending write, then save newer edits.
    pub fn save(&mut self) {
        self.join_save();
        let dirty = std::mem::take(&mut self.dirty);
        let result = persist(
            &self.dir,
            self.preferences(),
            dirty.then_some(&self.state.doc),
            self.preserve_recovery,
        );
        if dirty {
            self.finish_save(result)
        }
    }
}
