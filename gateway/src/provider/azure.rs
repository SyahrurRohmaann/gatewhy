//! Azure OpenAI adapter (Tahap 5c).
//!
//! Azure speaks the OpenAI dialect for chat/completions/embeddings,
//! so bodies and responses pass through verbatim. Only addressing
//! and auth differ:
//! - URL: `{base_url}/openai/deployments/{deployment}/{path}?api-version={version}`
//! - auth: `api-key` header (no Bearer)
//!
//! `deployment` defaults to the deployment's `upstream_model`;
//! `version` defaults to `DEFAULT_API_VERSION`. Both are overridable
//! per deployment in config (`deployment_name` / `api_version`) and
//! validated URL-safe at load time.

use serde_json::Value;

use super::{BuiltRequest, Provider};
use crate::config::ResolvedDeployment;
use crate::secret::SecretString;

/// Default `api-version` when a deployment does not set one. Stated,
/// overridable per deployment — never silently "latest".
pub const DEFAULT_API_VERSION: &str = "2024-10-21";

pub struct AzureProvider;

/// Deployment name for the URL path: explicit config wins, else the
/// upstream model name.
pub fn deployment_name(dep: &ResolvedDeployment) -> &str {
    dep.deployment_name
        .as_deref()
        .unwrap_or(dep.upstream_model.as_str())
}

/// API version for the query string: explicit config wins, else the
/// stated default.
pub fn api_version(dep: &ResolvedDeployment) -> &str {
    dep.api_version.as_deref().unwrap_or(DEFAULT_API_VERSION)
}

/// The deployment-scoped upstream URL for an endpoint `path`
/// (e.g. `chat/completions`).
pub fn upstream_url(dep: &ResolvedDeployment, path: &str) -> String {
    format!(
        "{}/openai/deployments/{}/{path}?api-version={}",
        dep.base_url,
        deployment_name(dep),
        api_version(dep)
    )
}

impl Provider for AzureProvider {
    fn build_request(
        &self,
        dep: &ResolvedDeployment,
        path: &str,
        body: &Value,
        key: &SecretString,
        request_id: &str,
    ) -> BuiltRequest {
        BuiltRequest {
            url: upstream_url(dep, path),
            headers: vec![
                ("api-key".to_string(), key.expose().to_string()),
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
        "azure"
    }
}
