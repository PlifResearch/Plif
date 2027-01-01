use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plif_protocol::{Image, Part};

use crate::composer::{Atom, Attachment};

const INLINE_LIMIT: usize = 1_000;
const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;
const STALE_AFTER: Duration = Duration::from_secs(24 * 60 * 60);
const FOLDER_KIND: &str = "pastes";

pub(crate) fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub(crate) fn needs_placeholder(text: &str) -> bool {
    text.trim_end_matches('\n').contains('\n') || text.chars().count() > INLINE_LIMIT
}

pub(crate) struct Pastes {
    dir: PathBuf,
    texts: Vec<String>,
    images: Vec<Image>,
}

impl Pastes {
    pub(crate) fn temporary() -> Self {
        remove_stale(&std::env::temp_dir(), STALE_AFTER);
        Self::open(plif_tools::scratch_dir(FOLDER_KIND))
    }

    pub(crate) fn open(dir: PathBuf) -> Self {
        Self {
            dir,
            texts: Vec::new(),
            images: Vec::new(),
        }
    }

    pub(crate) fn add_text(&mut self, text: String) -> Result<Attachment> {
        let id = self.texts.len() + 1;
        self.save(&format!("content-{id}.txt"), text.as_bytes())?;
        let lines = text.trim_end_matches('\n').lines().count().max(1);
        self.texts.push(text);
        Ok(Attachment::Content { id, lines })
    }

    pub(crate) fn add_image(&mut self, png: &[u8]) -> Result<Attachment> {
        if png.len() > MAX_IMAGE_BYTES {
            bail!(
                "the image is {:.1} MB; the limit is {} MB",
                png.len() as f64 / 1_048_576.0,
                MAX_IMAGE_BYTES / 1_048_576
            );
        }
        let id = self.images.len() + 1;
        self.save(&format!("image-{id}.png"), png)?;
        self.images.push(Image {
            media_type: "image/png".to_owned(),
            data: STANDARD.encode(png),
        });
        Ok(Attachment::Image { id })
    }

    fn save(&self, name: &str, bytes: &[u8]) -> Result<()> {
        plif_tools::create_private_dir(&self.dir)
            .with_context(|| format!("cannot create {}", self.dir.display()))?;
        let path = self.dir.join(name);
        std::fs::write(&path, bytes).with_context(|| format!("cannot save {}", path.display()))
    }

    pub(crate) fn expand(&self, atoms: &[Atom]) -> Vec<Part> {
        let mut text = String::new();
        let mut images = Vec::new();
        for atom in atoms {
            match atom {
                Atom::Text(piece) => text.push_str(piece),
                Atom::Mention(mention) => text.push_str(&mention.label()),
                Atom::Attachment(Attachment::Content { id, .. }) => {
                    let content = id
                        .checked_sub(1)
                        .and_then(|index| self.texts.get(index))
                        .map(String::as_str)
                        .unwrap_or_default();
                    if content.contains('\n') && !text.is_empty() && !text.ends_with('\n') {
                        text.push('\n');
                    }
                    text.push_str(content);
                    if content.contains('\n') && !content.ends_with('\n') {
                        text.push('\n');
                    }
                }
                Atom::Attachment(attachment @ Attachment::Image { id }) => {
                    text.push_str(&attachment.label());
                    if let Some(image) = id.checked_sub(1).and_then(|index| self.images.get(index))
                    {
                        images.push(Part::Image(image.clone()));
                    }
                }
            }
        }
        let mut parts = vec![Part::Text(text.trim_end().to_owned())];
        parts.extend(images);
        parts
    }

    pub(crate) fn remove(&self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn remove_stale(root: &Path, max_age: Duration) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let now = SystemTime::now();
    let prefix = format!("plif-{FOLDER_KIND}-");
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with(&prefix) {
            continue;
        }
        let stale = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age > max_age);
        if stale {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
#[path = "paste_tests.rs"]
mod tests;
