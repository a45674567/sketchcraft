//! One file operation per editor. Workers see an immutable document snapshot.
//! A late picker or cloud result may not replace intervening edits.
use super::{
    editor::{Editor, Panel},
    files,
    model::{Document, Mark},
};
use crate::Result;
use std::{
    path::{Path, PathBuf},
    thread::{self, JoinHandle},
};

#[derive(Clone, Copy)]
pub(super) struct Import {
    pub place: bool,
    pub page: usize,
    revision: u64,
}
impl Import {
    fn new(editor: &Editor) -> Self {
        Self {
            place: editor.place,
            page: editor.pdf_page,
            revision: editor.revision,
        }
    }
    pub fn decode(self, path: &Path, data: Vec<u8>) -> Result<Finished> {
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("skbrushes"))
        {
            return Ok(Finished::Brushes(data));
        }
        let doc = files::open_bytes(path, data, self.page)?;
        let content = if self.place {
            Content::Place(Box::new(Editor::prepare_image(doc)?))
        } else {
            Content::Open(doc)
        };
        Ok(Finished::Opened(self, content))
    }
}

#[cfg(target_os = "android")]
pub(super) enum Selection {
    Open(Import),
    Save {
        filename: String,
        ext: String,
        data: Vec<u8>,
    },
}
pub(super) enum Content {
    Open(Document),
    Place(Box<Mark>),
}
pub(super) enum Finished {
    Opened(Import, Content),
    Brushes(Vec<u8>),
    Saved(String),
    #[cfg(target_os = "android")]
    Choose(Selection),
}
#[derive(Default)]
pub(super) enum Transfer {
    #[default]
    Idle,
    Running(JoinHandle<Result<Finished>>),
    #[cfg(target_os = "android")]
    Launch(Selection),
    #[cfg(target_os = "android")]
    Waiting(Selection),
}
impl Transfer {
    pub fn busy(&self) -> bool {
        !matches!(self, Self::Idle)
    }
}

impl Editor {
    pub(super) fn run_transfer(
        &mut self,
        status: &str,
        job: impl FnOnce() -> Result<Finished> + Send + 'static,
    ) {
        if self.transfer.busy() {
            return;
        }
        match thread::Builder::new()
            .name("sketchcraft-files".into())
            .spawn(job)
        {
            Ok(handle) => {
                self.status = status.into();
                self.transfer = Transfer::Running(handle)
            }
            Err(e) => self.status = e.to_string(),
        }
    }
    pub fn open_local(&mut self, path: PathBuf) {
        let request = Import::new(self);
        self.run_transfer("Opening file…", move || {
            let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
            request.decode(&path, files::read_limited(file)?)
        })
    }
    #[cfg(target_os = "android")]
    pub(super) fn open_picker(&mut self) {
        if !self.transfer.busy() {
            self.transfer = Transfer::Launch(Selection::Open(Import::new(self)));
            self.status = "Choose a file".into();
        }
    }
    pub(super) fn export(&mut self, key: &str) {
        let doc = self.state.doc.clone();
        let key = key.to_string();
        self.export_data(
            files::safe_name(&doc.name),
            if key == "transparent" {
                "png".into()
            } else {
                key.clone()
            },
            move || files::output(&doc, &key),
        )
    }
    pub(super) fn export_data(
        &mut self,
        name: String,
        ext: String,
        convert: impl FnOnce() -> Result<Vec<u8>> + Send + 'static,
    ) {
        let folder = self.dir.clone();
        #[cfg(target_os = "android")]
        let picker = self.use_picker;
        self.run_transfer("Preparing export…", move || {
            let data = convert()?;
            #[cfg(target_os = "android")]
            if picker {
                return Ok(Finished::Choose(Selection::Save {
                    filename: format!("{name}.{ext}"),
                    ext,
                    data,
                }));
            }
            let path = files::export(&folder, &name, &ext, &data)?;
            Ok(Finished::Saved(
                path.file_name().unwrap().to_string_lossy().into_owned(),
            ))
        })
    }
    pub fn transferring(&self) -> bool {
        self.transfer.busy()
    }
    pub fn poll_transfer(&mut self) -> bool {
        if !matches!(&self.transfer,Transfer::Running(h) if h.is_finished()) {
            return false;
        }
        let Transfer::Running(h) = std::mem::take(&mut self.transfer) else {
            unreachable!()
        };
        let result = h
            .join()
            .unwrap_or_else(|_| Err("File operation interrupted".into()));
        if let Err(reason) = result.and_then(|value| self.finish_transfer(value)) {
            self.status = reason;
            if self.panel == Panel::None {
                self.panel = Panel::Files
            }
        }
        true
    }
    fn finish_transfer(&mut self, result: Finished) -> Result<()> {
        match result {
            Finished::Opened(request, doc) => {
                if self.revision != request.revision || self.drawing() {
                    return Err("Drawing changed during import. Open the file again.".into());
                }
                match doc {
                    Content::Place(m) => self.place_mark(*m)?,
                    Content::Open(doc) => self.replace(doc),
                }
                self.place = false;
            }
            Finished::Brushes(data) => {
                let n = self.library.import(&data)?;
                self.library.persist(&self.dir)?;
                self.status = format!("Added {n} brushes");
            }
            Finished::Saved(name) => self.status = format!("Saved {name}"),
            #[cfg(target_os = "android")]
            Finished::Choose(request) => self.transfer = Transfer::Launch(request),
        }
        Ok(())
    }
}
