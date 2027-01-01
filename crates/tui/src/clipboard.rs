use std::sync::{Mutex, PoisonError};

use anyhow::{Context, Result};

pub(crate) enum Clip {
    Text(String),
    Image(Vec<u8>),
    Empty,
}

pub(crate) trait Clipboard: Send + Sync {
    fn read(&self, images_only: bool) -> Result<Clip>;
    fn write(&self, text: &str) -> Result<()>;
}

#[derive(Default)]
pub(crate) struct SystemClipboard(Mutex<Option<arboard::Clipboard>>);

impl SystemClipboard {
    fn with<T>(&self, action: impl FnOnce(&mut arboard::Clipboard) -> Result<T>) -> Result<T> {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let clipboard = match slot.as_mut() {
            Some(clipboard) => clipboard,
            None => slot.insert(arboard::Clipboard::new().context("cannot open the clipboard")?),
        };
        action(clipboard)
    }
}

impl Clipboard for SystemClipboard {
    fn read(&self, images_only: bool) -> Result<Clip> {
        self.with(|clipboard| {
            if !images_only
                && let Ok(text) = clipboard.get_text()
                && !text.is_empty()
            {
                return Ok(Clip::Text(text));
            }
            match clipboard.get_image() {
                Ok(image) => encode_png(image.width, image.height, &image.bytes).map(Clip::Image),
                Err(arboard::Error::ContentNotAvailable) => Ok(Clip::Empty),
                Err(error) => Err(error).context("cannot read the image in the clipboard"),
            }
        })
    }

    fn write(&self, text: &str) -> Result<()> {
        self.with(|clipboard| {
            clipboard
                .set_text(text)
                .context("cannot write to the clipboard")
        })
    }
}

fn encode_png(width: usize, height: usize, rgba: &[u8]) -> Result<Vec<u8>> {
    let mut png = Vec::new();
    let width = u32::try_from(width).context("the image is too wide")?;
    let height = u32::try_from(height).context("the image is too tall")?;
    let mut encoder = png::Encoder::new(&mut png, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().context("cannot encode the image")?;
    writer
        .write_image_data(rgba)
        .context("cannot encode the image")?;
    writer.finish().context("cannot encode the image")?;
    Ok(png)
}

#[cfg(test)]
#[path = "clipboard_tests.rs"]
mod tests;
