//! OpenAI-compatible passthrough (the pre-adapter behavior, exactly).

use serde_json::Value;

use super::{BuiltRequest, Provider};
use crate::config::ResolvedDeployment;
use crate::secret::SecretString;

pub struct OpenAiProvider;

impl Provider for OpenAiProvider {
    fn build_request(
        &self,
        dep: &ResolvedDeployment,
        path: &str,
        body: &Value,
        key: &SecretString,
        request_id: &str,
    ) -> BuiltRequest {
        BuiltRequest {
            url: format!("{}/v1/{}", dep.base_url, path),
            headers: vec![
                (
                    "authorization".to_string(),
                    format!("Bearer {}", key.expose()),
                ),
                ("x-request-id".to_string(), request_id.to_string()),
                ("content-type".to_string(), "application/json".to_string()),
            ],
            body: body.clone(),
        }
    }

    fn translate_response(&self, body: &Value) -> Value {
        body.clone()
    }

    fn supports_streaming(&self) -> bool {
        true
    }

    fn name(&self) -> &'static str {
        "openai"
    }
}
