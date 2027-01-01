use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelChoice {
    pub id: &'static str,
    pub summary: &'static str,
    pub vision: bool,
}

const DEEPSEEK_MODELS: [ModelChoice; 2] = [
    ModelChoice {
        id: "deepseek-flash",
        summary: "fast, reads images, 1M context",
        vision: true,
    },
    ModelChoice {
        id: "deepseek-v4-pro",
        summary: "strongest reasoning, text only",
        vision: false,
    },
];

const LEGACY_VISION_MODELS: [&str; 2] = ["deepseek-v4-flash", "deepseek-v4-flash-vision-exp"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderKind {
    #[default]
    Deepseek,
    OpenaiCompatible,
}

impl ProviderKind {
    pub const ALL: [ProviderKind; 2] = [ProviderKind::Deepseek, ProviderKind::OpenaiCompatible];

    pub fn name(self) -> &'static str {
        match self {
            ProviderKind::Deepseek => "DeepSeek",
            ProviderKind::OpenaiCompatible => "OpenAI-compatible",
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            ProviderKind::Deepseek => "deepseek-flash, deepseek-v4-pro",
            ProviderKind::OpenaiCompatible => "any endpoint that speaks /chat/completions",
        }
    }

    pub fn default_base_url(self) -> Option<&'static str> {
        match self {
            ProviderKind::Deepseek => Some("https://api.deepseek.com"),
            ProviderKind::OpenaiCompatible => None,
        }
    }

    pub fn key_env(self) -> Option<&'static str> {
        match self {
            ProviderKind::Deepseek => Some("DEEPSEEK_API_KEY"),
            ProviderKind::OpenaiCompatible => None,
        }
    }

    pub fn models(self) -> &'static [ModelChoice] {
        match self {
            ProviderKind::Deepseek => &DEEPSEEK_MODELS,
            ProviderKind::OpenaiCompatible => &[],
        }
    }

    pub fn sees_images(self, model: &str) -> bool {
        self.models()
            .iter()
            .any(|choice| choice.id == model && choice.vision)
            || (self == ProviderKind::Deepseek && LEGACY_VISION_MODELS.contains(&model))
    }
}
