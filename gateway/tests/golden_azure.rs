//! Golden URL tests for the Azure adapter (ADR-0009 discipline):
//! the deployment-scoped URL shape is the contract; a diff here in
//! review IS the contract change.

use gateway::config::ResolvedDeployment;
use gateway::provider::azure::{upstream_url, DEFAULT_API_VERSION};

fn resolved(overrides: bool) -> ResolvedDeployment {
    let toml_in = if overrides {
        r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "g"
key = "sk-g"
[models.deployments]
"az" = [
  { name = "main", provider = "azure", base_url = "https://res.openai.azure.com", upstream_model = "gpt-4o", api_version = "2025-01-01-preview", deployment_name = "my-dep", keys = [ { name = "k1", key = "sk-az" } ] },
]
"#
    } else {
        r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "g"
key = "sk-g"
[models.deployments]
"az" = [
  { name = "main", provider = "azure", base_url = "https://res.openai.azure.com", upstream_model = "gpt-4o", keys = [ { name = "k1", key = "sk-az" } ] },
]
"#
    };
    let mut cfg: gateway::config::Config = toml::from_str(toml_in).unwrap();
    cfg.resolve_env_refs().unwrap();
    assert!(cfg.validate().is_ok());
    cfg.deployments_for("az")
        .unwrap()
        .into_iter()
        .next()
        .unwrap()
}

#[test]
fn golden_urls_defaults_and_overrides() {
    let path = format!(
        "{}/tests/golden/azure/urls.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read golden {path}: {e}"));
    let expected: serde_json::Value = serde_json::from_str(&text).unwrap();

    let defaults = resolved(false);
    for (key, want) in expected["defaults"].as_object().unwrap() {
        assert_eq!(&upstream_url(&defaults, key), want, "defaults/{key}");
    }
    // The stated default version is what the golden file pins.
    assert_eq!(DEFAULT_API_VERSION, "2024-10-21");

    let overrides = resolved(true);
    for (key, want) in expected["overrides"].as_object().unwrap() {
        assert_eq!(&upstream_url(&overrides, key), want, "overrides/{key}");
    }
}
