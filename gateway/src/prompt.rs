use serde_json::{json, Value};

use crate::config::Config;

/// System prompt merge + model alias resolution for chat-completions bodies.
///
/// Pure functions: given a validated request body and config snapshot, return
/// a rewritten body with the operator prompt merged (when the resolved model
/// is flagged for injection) and the model field rewritten to the upstream name.
pub struct PromptEngine;

impl PromptEngine {
    /// Produce the upstream request body from a validated client chat body.
    /// Returns `None` when the model could not be resolved (caller maps to 400).
    pub fn upstream_body(cfg: &Config, body: &Value, operator_prompt: &str) -> Option<Value> {
        let model = body
            .get("model")
            .and_then(|m| m.as_str())
            .unwrap_or_default();
        let upstream_model = cfg.resolve_model(model)?;
        let inject = cfg.should_inject(&upstream_model);

        let mut out = body.clone();
        let obj = out.as_object_mut()?;
        obj.insert("model".into(), json!(upstream_model));

        if inject && !operator_prompt.trim().is_empty() {
            let messages = obj.get_mut("messages").and_then(|m| m.as_array_mut())?;
            merge_prompt(messages, operator_prompt);
        }
        Some(out)
    }

    /// Rewrite an upstream body's `model` field back to the client-facing alias.
    /// Used for non-streaming responses.
    pub fn rewrite_body_model(cfg: &Config, body: &mut Value) {
        let real = match body.get("model").and_then(|m| m.as_str()) {
            Some(r) => r,
            None => return,
        };
        let alias = cfg
            .models
            .aliases
            .iter()
            .find(|(_, r)| r.as_str() == real)
            .map(|(a, _)| a.clone());
        if let (Some(alias), Some(obj)) = (alias, body.as_object_mut()) {
            obj.insert("model".into(), json!(alias));
        }
    }
}

/// Insert `operator` as a new system message at index 0 — the highest
/// priority position, ahead of every client message. Mirrors the operator's
/// own system directive sitting at the top of the context.
pub fn merge_prompt(messages: &mut Vec<Value>, operator: &str) {
    messages.insert(0, json!({"role": "system", "content": operator}));
}

fn is_system_role(message: &Value) -> bool {
    matches!(
        message.get("role").and_then(Value::as_str),
        Some("system" | "developer")
    )
}

/// Partition messages into indivisible blocks (alias-overrides-compact,
/// 7b): an assistant message carrying `tool_calls` plus every following
/// `role == "tool"` message is ONE block; everything else is a block
/// of one. Compaction never splits such a pair.
fn message_blocks(messages: &[Value]) -> Vec<Vec<Value>> {
    let mut blocks: Vec<Vec<Value>> = Vec::new();
    let mut i = 0;
    while i < messages.len() {
        let msg = &messages[i];
        let has_tool_calls = msg
            .get("tool_calls")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty());
        if has_tool_calls {
            let mut block = vec![msg.clone()];
            i += 1;
            while i < messages.len()
                && messages[i].get("role").and_then(Value::as_str) == Some("tool")
            {
                block.push(messages[i].clone());
                i += 1;
            }
            blocks.push(block);
        } else {
            blocks.push(vec![msg.clone()]);
            i += 1;
        }
    }
    blocks
}

/// Deterministic context compaction (7b): keep every system/developer
/// block, the first non-system block, and the most recent
/// `keep_recent_turns` blocks; drop middle blocks. Relative order is
/// preserved. Returns the (possibly unchanged) message list — callers
/// re-run their size guard on the result before deciding to reject.
pub fn compact_messages(messages: &[Value], keep_recent_turns: usize) -> Vec<Value> {
    if messages.is_empty() || keep_recent_turns == 0 {
        return messages.to_vec();
    }
    let blocks = message_blocks(messages);
    if blocks.len() <= keep_recent_turns {
        return messages.to_vec();
    }
    let first_non_system = blocks.iter().position(|b| !b.iter().all(is_system_role));
    let recent_start = blocks.len().saturating_sub(keep_recent_turns);
    let mut out: Vec<Value> = Vec::new();
    for (idx, block) in blocks.iter().enumerate() {
        let keep = block.iter().all(is_system_role)
            || Some(idx) == first_non_system
            || idx >= recent_start;
        if keep {
            out.extend(block.iter().cloned());
        }
    }
    out
}

/// Plain-text rendering of a chat conversation for embedding
/// (semantic-cache, 7c). Returns `None` for anything that is not
/// pure text — tool messages/calls, image/file parts, missing
/// content — so callers simply skip the cache. Roles are prefixed
/// so "user: x" never embeds like "assistant: x". Truncated to
/// 8000 chars (embedding inputs have their own token ceilings;
/// truncation only affects match quality, never correctness).
pub fn conversation_text(messages: &[Value]) -> Option<String> {
    let mut out = String::new();
    for msg in messages {
        let role = msg.get("role").and_then(Value::as_str)?;
        let content = msg.get("content")?;
        let text = match content {
            Value::String(s) => s.clone(),
            Value::Array(parts) => {
                let mut t = String::new();
                for part in parts {
                    if part.get("type").and_then(Value::as_str) != Some("text") {
                        return None;
                    }
                    t.push_str(part.get("text").and_then(Value::as_str)?);
                }
                t
            }
            _ => return None,
        };
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(role);
        out.push_str(": ");
        out.push_str(&text);
    }
    if out.chars().count() > 8000 {
        out = out.chars().take(8000).collect();
    }
    Some(out)
}

/// Token usage extracted from an upstream completion Value (usage-basic
/// change). Fields are independent: an upstream may provide any subset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Usage {
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
}

impl Usage {
    /// Total with fallback: explicit `total_tokens`, else prompt+completion.
    pub fn total(&self) -> Option<u64> {
        self.total_tokens
            .or(match (self.prompt_tokens, self.completion_tokens) {
                (Some(p), Some(c)) => p.checked_add(c),
                _ => None,
            })
    }
}

/// Extract `usage` token counts from a completion (chunk or full) Value.
/// Returns `None` when there is no `usage` object with at least one
/// numeric field. Non-numeric fields are ignored per-field.
///
/// Responses API nests usage one level deeper (`response.usage` on the
/// terminal event) and names counts input/output; that location and
/// spelling are read as fallback when the top-level chat shape is absent
/// (responses-endpoint change).
pub fn extract_usage(v: &Value) -> Option<Usage> {
    let usage = v
        .get("usage")
        .and_then(Value::as_object)
        .or_else(|| v.pointer("/response/usage").and_then(Value::as_object))?;
    let num = |keys: &[&str]| {
        keys.iter()
            .find_map(|k| usage.get(*k).and_then(Value::as_u64))
    };
    let u = Usage {
        prompt_tokens: num(&["prompt_tokens", "input_tokens"]),
        completion_tokens: num(&["completion_tokens", "output_tokens"]),
        total_tokens: num(&["total_tokens"]),
    };
    if u.prompt_tokens.is_none() && u.completion_tokens.is_none() && u.total_tokens.is_none() {
        return None;
    }
    Some(u)
}

/// Shared validation for the text-bearing field of the passthrough
/// endpoints (Tahap 2): `field` must be present as a non-empty string
/// or a non-empty array of strings. Numbers, nulls, empty strings,
/// and empty/mixed arrays are all rejected by callers with their
/// endpoint-specific missing-field error.
pub fn has_text_input(body: &Value, field: &str) -> bool {
    match body.get(field) {
        Some(v) => match v {
            Value::String(s) => !s.is_empty(),
            Value::Array(a) => !a.is_empty() && a.iter().all(|i| i.as_str().is_some()),
            _ => false,
        },
        None => false,
    }
}

/// Legacy completions accept one more shape than the shared text
/// validator: a non-empty array of token-id integers (the historical
/// OpenAI form for client-tokenized prompts). Mixed string/integer
/// arrays are still rejected. (completions-token-array change)
pub fn has_completion_prompt(body: &Value) -> bool {
    match body.get("prompt") {
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => {
            !a.is_empty()
                && (a.iter().all(|i| i.as_str().is_some())
                    || a.iter().all(|i| i.as_u64().is_some()))
        }
        _ => false,
    }
}

/// Presence-plus-shape check for the Responses `input` field, which
/// upstream accepts as string, array of items, or object — but never
/// as null/empty. Presence alone (the previous check) let `null`
/// through to upstream.
pub fn has_responses_input(body: &Value) -> bool {
    match body.get("input") {
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(_)) => true,
        _ => false,
    }
}

/// Ensure a streaming upstream body requests final usage
/// (`stream_options.include_usage`), without overwriting an explicit
/// client choice (including `false`). No-op for non-streaming bodies
/// and for a non-object `stream_options`.
pub fn ensure_include_usage(body: &mut Value, is_stream: bool) {
    if !is_stream {
        return;
    }
    let Some(obj) = body.as_object_mut() else {
        return;
    };
    match obj.get_mut("stream_options") {
        None => {
            obj.insert("stream_options".into(), json!({"include_usage": true}));
        }
        Some(opts) => {
            if let Some(opts) = opts.as_object_mut() {
                opts.entry("include_usage").or_insert(json!(true));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg_with(alias: &str, upstream: &str, inject: bool) -> Config {
        let toml_in = format!(
            r#"
[auth]
gateway_key = "k"
[pool]
[[pool.keys]]
name = "a"
key = "sk-a"
weight = 1
[models.aliases]
"{alias}" = "{upstream}"
[prompt]
system_prompt = "OP-MARK"
[prompt.inject]
"{alias}" = {inject}
"#
        );
        toml::from_str(&toml_in).unwrap()
    }

    #[test]
    fn operator_prompt_sits_at_index_zero_above_client_system() {
        let cfg = cfg_with("vip", "gpt-4o", true);
        let body = json!({
            "model": "vip",
            "messages": [
                {"role": "system", "content": "base"},
                {"role": "user", "content": "hi"}
            ]
        });
        let out = PromptEngine::upstream_body(&cfg, &body, "OP-MARK").unwrap();
        let msgs = out["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["role"], "system");
        assert_eq!(msgs[0]["content"], json!("OP-MARK"));
        assert_eq!(msgs[1]["content"], json!("base"));
        assert_eq!(msgs[2]["role"], "user");
        assert_eq!(out["model"], "gpt-4o");
        // No internal bookkeeping fields may leak into the upstream body.
        assert!(out.get("system_prompt_operator").is_none());
        assert_eq!(out.as_object().unwrap().len(), 2); // model + messages only
    }

    #[test]
    fn inserts_system_message_at_index_zero_when_absent() {
        let cfg = cfg_with("vip", "gpt-4o", true);
        let body = json!({
            "model": "vip",
            "messages": [{"role": "user", "content": "hi"}]
        });
        let out = PromptEngine::upstream_body(&cfg, &body, "OP-MARK").unwrap();
        let msgs = out["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["role"], "system");
        assert_eq!(msgs[0]["content"], "OP-MARK");
        assert_eq!(msgs[1]["role"], "user");
    }

    #[test]
    fn empty_prompt_leaves_body_unchanged() {
        let cfg = cfg_with("vip", "gpt-4o", true);
        let body = json!({
            "model": "vip",
            "messages": [{"role": "system", "content": "base"}]
        });
        let out = PromptEngine::upstream_body(&cfg, &body, "   ").unwrap();
        assert_eq!(out["messages"][0]["content"], "base");
    }

    #[test]
    fn unknown_alias_returns_none() {
        let cfg = cfg_with("vip", "gpt-4o", true);
        let body = json!({
            "model": "ghost",
            "messages": [{"role": "user", "content": "hi"}]
        });
        assert!(PromptEngine::upstream_body(&cfg, &body, "op").is_none());
    }

    #[test]
    fn injection_disabled_for_unflagged_model() {
        let cfg = cfg_with("free", "gpt-4o-mini", false);
        let body = json!({
            "model": "free",
            "messages": [{"role": "system", "content": "base"}]
        });
        let out = PromptEngine::upstream_body(&cfg, &body, "OP-MARK").unwrap();
        assert_eq!(out["messages"][0]["content"], "base");
        assert_eq!(out["model"], "gpt-4o-mini");
    }

    #[test]
    fn rewrite_back_to_alias() {
        let cfg = cfg_with("vip", "gpt-4o", true);
        let mut resp = json!({"id": "x", "model": "gpt-4o", "choices": []});
        PromptEngine::rewrite_body_model(&cfg, &mut resp);
        assert_eq!(resp["model"], "vip");
    }

    #[test]
    fn extract_usage_reads_counts_and_totals() {
        let v = json!({"usage": {"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15}});
        let u = extract_usage(&v).unwrap();
        assert_eq!(u.prompt_tokens, Some(10));
        assert_eq!(u.completion_tokens, Some(5));
        assert_eq!(u.total(), Some(15));

        // Total absent -> computed.
        let v = json!({"usage": {"prompt_tokens": 3, "completion_tokens": 4}});
        assert_eq!(extract_usage(&v).unwrap().total(), Some(7));

        // Partial fields survive individually.
        let v = json!({"usage": {"prompt_tokens": 9}});
        let u = extract_usage(&v).unwrap();
        assert_eq!(u.prompt_tokens, Some(9));
        assert_eq!(u.total(), None);

        // Non-numeric fields ignored per-field; all-invalid -> None.
        let v = json!({"usage": {"prompt_tokens": "x", "completion_tokens": 2}});
        let u = extract_usage(&v).unwrap();
        assert_eq!(u.prompt_tokens, None);
        assert_eq!(u.completion_tokens, Some(2));
        assert!(extract_usage(&json!({"usage": {"prompt_tokens": "x"}})).is_none());
        assert!(extract_usage(&json!({"id": "no-usage"})).is_none());
        assert!(extract_usage(&json!({"usage": "nope"})).is_none());

        // Responses shape: nested response.usage with input/output names.
        let v = json!({"type": "response.completed", "response": {"usage": {"input_tokens": 20, "output_tokens": 5, "total_tokens": 25}}});
        let u = extract_usage(&v).unwrap();
        assert_eq!(u.prompt_tokens, Some(20));
        assert_eq!(u.completion_tokens, Some(5));
        assert_eq!(u.total(), Some(25));
    }

    #[test]
    fn text_input_validation_edges() {
        // Accepted shapes.
        assert!(has_text_input(&json!({"input": "x"}), "input"));
        assert!(has_text_input(&json!({"input": ["a", "b"]}), "input"));
        // Rejected shapes.
        assert!(!has_text_input(&json!({"input": ""}), "input"));
        assert!(!has_text_input(&json!({"input": []}), "input"));
        assert!(!has_text_input(&json!({"input": [1, 2]}), "input"));
        assert!(!has_text_input(&json!({"input": ["a", 2]}), "input"));
        assert!(!has_text_input(&json!({"input": 123}), "input"));
        assert!(!has_text_input(&json!({"input": null}), "input"));
        assert!(!has_text_input(&json!({"other": "x"}), "input"));
        // Completions token-id arrays accepted; mixed rejected.
        assert!(has_completion_prompt(&json!({"prompt": [464, 2068, 0]})));
        assert!(has_completion_prompt(&json!({"prompt": ["a", "b"]})));
        assert!(has_completion_prompt(&json!({"prompt": "hi"})));
        assert!(!has_completion_prompt(&json!({"prompt": ["a", 1]})));
        assert!(!has_completion_prompt(&json!({"prompt": []})));
        assert!(!has_completion_prompt(&json!({"prompt": [-1]})));
        assert!(!has_completion_prompt(&json!({"prompt": null})));
        // Responses variant: object items accepted, null/empty rejected.
        assert!(has_responses_input(&json!({"input": "hi"})));
        assert!(has_responses_input(
            &json!({"input": [{"role": "user", "content": "hi"}]})
        ));
        assert!(has_responses_input(&json!({"input": {"foo": 1}})));
        assert!(!has_responses_input(&json!({"input": null})));
        assert!(!has_responses_input(&json!({"input": ""})));
        assert!(!has_responses_input(&json!({"input": []})));
        assert!(!has_responses_input(&json!({})));
    }

    #[test]
    fn ensure_include_usage_rules() {
        // Streaming, absent -> added.
        let mut b = json!({"model": "m", "stream": true, "messages": []});
        ensure_include_usage(&mut b, true);
        assert_eq!(b["stream_options"]["include_usage"], json!(true));

        // Streaming, empty options object -> added.
        let mut b = json!({"stream": true, "stream_options": {}});
        ensure_include_usage(&mut b, true);
        assert_eq!(b["stream_options"]["include_usage"], json!(true));

        // Explicit false preserved.
        let mut b = json!({"stream": true, "stream_options": {"include_usage": false}});
        ensure_include_usage(&mut b, true);
        assert_eq!(b["stream_options"]["include_usage"], json!(false));

        // Non-streaming untouched.
        let mut b = json!({"model": "m"});
        ensure_include_usage(&mut b, false);
        assert!(b.get("stream_options").is_none());

        // Non-object stream_options untouched.
        let mut b = json!({"stream": true, "stream_options": "weird"});
        ensure_include_usage(&mut b, true);
        assert_eq!(b["stream_options"], json!("weird"));
    }

    fn contents(msgs: &[Value]) -> Vec<&str> {
        msgs.iter()
            .map(|m| m.get("content").and_then(Value::as_str).unwrap_or(""))
            .collect()
    }

    #[test]
    fn compact_keeps_system_first_and_recent() {
        let msgs = vec![
            json!({"role": "system", "content": "sys"}),
            json!({"role": "user", "content": "first"}),
            json!({"role": "assistant", "content": "a1"}),
            json!({"role": "user", "content": "u2"}),
            json!({"role": "assistant", "content": "a2"}),
            json!({"role": "user", "content": "u3"}),
            json!({"role": "assistant", "content": "a3"}),
        ];
        // keep_recent=2 blocks: system + first + u3 + a3 survive.
        let out = compact_messages(&msgs, 2);
        assert_eq!(contents(&out), vec!["sys", "first", "u3", "a3"]);

        // keep_recent covers everything: unchanged.
        assert_eq!(compact_messages(&msgs, 99), msgs);
        // keep_recent=1: system + first + last only.
        assert_eq!(
            contents(&compact_messages(&msgs, 1)),
            vec!["sys", "first", "a3"]
        );
        // Empty input stays empty; zero keep is a defensive no-op.
        assert!(compact_messages(&[], 4).is_empty());
        assert_eq!(compact_messages(&msgs, 0), msgs);
    }

    #[test]
    fn compact_never_splits_tool_pairs() {
        let msgs = vec![
            json!({"role": "user", "content": "first"}),
            json!({"role": "assistant", "content": null, "tool_calls": [{"id": "c1"}]}),
            json!({"role": "tool", "content": "tool-result"}),
            json!({"role": "assistant", "content": "middle"}),
            json!({"role": "user", "content": "last"}),
        ];
        // The tool block is block #2 of 4. keep_recent=2 would keep
        // [middle-assistant, last] (+ first user) and must drop the
        // whole tool block together, never the call without result.
        let out = compact_messages(&msgs, 2);
        let roles: Vec<&str> = out
            .iter()
            .map(|m| m.get("role").and_then(Value::as_str).unwrap_or(""))
            .collect();
        assert_eq!(roles, vec!["user", "assistant", "user"]);
        assert!(!contents(&out).contains(&"tool-result"));

        // keep_recent=3 (blocks: first-user, tool-pair, middle,
        // last-user): first + the three recent blocks survive, so
        // the pair stays together between them.
        let out = compact_messages(&msgs, 3);
        let roles: Vec<&str> = out
            .iter()
            .map(|m| m.get("role").and_then(Value::as_str).unwrap_or(""))
            .collect();
        assert_eq!(
            roles,
            vec!["user", "assistant", "tool", "assistant", "user"]
        );
        assert_eq!(out[2]["content"], "tool-result");
    }

    #[test]
    fn conversation_text_rules() {
        let msgs = vec![
            json!({"role": "system", "content": "sys"}),
            json!({"role": "user", "content": [{"type": "text", "text": "hi"}]}),
        ];
        assert_eq!(
            conversation_text(&msgs).as_deref(),
            Some("system: sys\nuser: hi")
        );
        // Tool traffic and multimodal parts are not embeddable.
        assert!(conversation_text(&[json!({"role": "tool", "content": "r"})]).is_some());
        assert!(conversation_text(&[
            json!({"role": "assistant", "content": null, "tool_calls": [{"id": "c"}]})
        ])
        .is_none());
        assert!(conversation_text(&[
            json!({"role": "user", "content": [{"type": "image_url", "image_url": {"url": "x"}}]})
        ])
        .is_none());
        assert!(conversation_text(&[json!({"role": "user"})]).is_none());
    }

    #[test]
    fn operator_inserted_above_all_existing_system_messages() {
        let mut messages = vec![
            json!({"role": "system", "content": "s1"}),
            json!({"role": "system", "content": "s2"}),
        ];
        merge_prompt(&mut messages, "op");
        assert_eq!(messages[0]["role"], "system");
        assert_eq!(messages[0]["content"], "op");
        assert_eq!(messages[1]["content"], "s1");
        assert_eq!(messages[2]["content"], "s2");
        assert_eq!(messages.len(), 3);
    }
}
