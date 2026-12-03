use async_trait::async_trait;
use serde::Deserialize;

/// Abstraction over the translation engine, so callers (the bot) aren't locked into one
/// provider. Default implementation: `LibreTranslateClient` (self-hosted, free forever).
#[async_trait]
pub trait Translator: Send + Sync {
    async fn translate(&self, text: &str, target_lang: &str) -> anyhow::Result<String>;
}

pub struct LibreTranslateClient {
    base_url: String,
    http: reqwest::Client,
}

impl LibreTranslateClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            http: reqwest::Client::new(),
        }
    }
}

#[derive(Deserialize)]
struct LibreTranslateResponse {
    #[serde(rename = "translatedText")]
    translated_text: String,
}

#[async_trait]
impl Translator for LibreTranslateClient {
    async fn translate(&self, text: &str, target_lang: &str) -> anyhow::Result<String> {
        if text.trim().is_empty() {
            return Ok(String::new());
        }

        let url = format!("{}/translate", self.base_url.trim_end_matches('/'));
        let resp = self
            .http
            .post(&url)
            .json(&serde_json::json!({
                "q": text,
                "source": "auto",
                "target": target_lang,
                "format": "text",
            }))
            .send()
            .await?
            .error_for_status()?
            .json::<LibreTranslateResponse>()
            .await?;

        Ok(resp.translated_text)
    }
}
