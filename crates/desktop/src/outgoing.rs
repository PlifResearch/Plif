use plif_protocol as core;

use crate::contract::{ImageInput, TaskKind};
use crate::session::Blueprint;
use crate::{messages, project};

const MAX_IMAGES: usize = 10;
const MAX_IMAGE_BYTES: usize = 14 * 1024 * 1024;

pub(crate) struct Message {
    pub text: String,
    pub paths: Vec<String>,
    pub skills: Vec<String>,
    pub images: Vec<ImageInput>,
    pub kind: TaskKind,
}

impl Blueprint {
    pub(crate) fn task(&self, model: &str, message: Message) -> Result<core::Task, String> {
        let Message {
            text,
            paths,
            skills,
            images,
            kind,
        } = message;
        let kind = match kind {
            TaskKind::Chat => core::TaskKind::Chat,
            TaskKind::Goal => core::TaskKind::Goal,
            TaskKind::UltraReview => core::TaskKind::UltraReview,
            TaskKind::Compact => core::TaskKind::Compact,
        };
        let blank = text.trim().is_empty();
        let needs_words = match kind {
            core::TaskKind::Chat => images.is_empty() && paths.is_empty() && skills.is_empty(),
            core::TaskKind::Goal => true,
            core::TaskKind::UltraReview | core::TaskKind::Compact => false,
        };
        if blank && needs_words {
            return Err(messages::EMPTY_MESSAGE.to_owned());
        }
        if let Some(path) = paths
            .iter()
            .find(|path| !project::contains(&self.project, path))
        {
            return Err(format!("{}: {path}", messages::INVALID_PATH));
        }
        if let Some(id) = skills.iter().find(|id| self.home.skill(id).is_err()) {
            return Err(format!("{}: {id}", messages::UNKNOWN_SKILL));
        }
        let mut parts = Vec::new();
        if !blank {
            parts.push(core::Part::text(text.as_str()));
        } else if kind == core::TaskKind::UltraReview {
            parts.push(core::Part::text("/ultrareview"));
        }
        for image in self.images(model, images)? {
            parts.push(core::Part::Image(image));
        }
        Ok(core::Task {
            parts,
            kind,
            skills,
            paths,
            intent: (!blank).then_some(text),
        })
    }

    fn images(&self, model: &str, images: Vec<ImageInput>) -> Result<Vec<core::Image>, String> {
        if images.len() > MAX_IMAGES {
            return Err(messages::TOO_MANY_IMAGES.to_owned());
        }
        if !images.is_empty() && !self.config.vision_for(model) {
            return Err(messages::TEXT_ONLY_MODEL.to_owned());
        }
        images
            .into_iter()
            .map(|image| {
                let supported = matches!(
                    image.media_type.as_str(),
                    "image/png" | "image/jpeg" | "image/webp" | "image/gif"
                );
                let base64 = !image.data.is_empty()
                    && image.data.len() <= MAX_IMAGE_BYTES
                    && image
                        .data
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"+/=".contains(&byte));
                if !supported || !base64 {
                    return Err(messages::INVALID_IMAGE.to_owned());
                }
                Ok(core::Image {
                    media_type: image.media_type,
                    data: image.data,
                })
            })
            .collect()
    }
}
