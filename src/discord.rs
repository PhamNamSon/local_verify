use anyhow::{Context, Result};
use reqwest::blocking::Client;
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

const IS_COMPONENTS_V2: u32 = 1 << 15;

pub const COLOR_PENDING: u32 = 0xFFFFFF;
pub const COLOR_RUNNING: u32 = 0xFEE75C;
pub const COLOR_SUCCESS: u32 = 0x57F287;
pub const COLOR_FAILED: u32 = 0xED4245;

pub struct Discord {
    client: Client,
    webhook_url: String,
}

#[derive(Deserialize)]
struct WebhookMessage {
    id: String,
}

impl Discord {
    pub fn new(webhook_url: String) -> Result<Self> {
        let client = Client::builder().timeout(Duration::from_secs(15)).build()?;

        Ok(Self {
            client,
            webhook_url: webhook_url.trim_end_matches('/').to_string(),
        })
    }

    pub fn send(&self, payload: &Value) -> Result<String> {
        let response = self
            .client
            .post(&self.webhook_url)
            .query(&[("wait", "true"), ("with_components", "true")])
            .json(payload)
            .send()
            .map_err(|e| e.without_url())
            .context("Failed to send Discord message")?
            .error_for_status()
            .map_err(|e| e.without_url())?;

        let message: WebhookMessage = response
            .json()
            .map_err(|e| e.without_url())
            .context("Failed to parse Discord response")?;

        Ok(message.id)
    }

    pub fn edit(&self, message_id: &str, payload: &Value) -> Result<()> {
        let url = format!("{}/messages/{}", self.webhook_url, message_id);

        self.client
            .patch(url)
            .query(&[("with_components", "true")])
            .json(payload)
            .send()
            .map_err(|e| e.without_url())
            .context("Failed to edit Discord message")?
            .error_for_status()
            .map_err(|e| e.without_url())?;

        Ok(())
    }
}

pub fn text(content: &str) -> Value {
    json!({
        "type": 10,
        "content": content
    })
}

pub fn separator() -> Value {
    json!({
        "type": 14,
        "divider": true,
        "spacing": 1
    })
}

pub fn container(color: u32, components: Vec<Value>) -> Value {
    json!({
        "flags": IS_COMPONENTS_V2,
        "allowed_mentions": {
            "parse": []
        },
        "components": [
            {
                "type": 17,
                "accent_color": color,
                "components": components
            }
        ]
    })
}
