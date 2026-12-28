//! OpenCode already speaks all three protocols. Keep provider credentials,
//! model IDs and the approved tool list at the local routing boundary.
use super::{Result, Wire, invalid, sse, tr};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

pub(super) struct Native {
    pub read_only: bool,
    pub previous: Option<[u8; 32]>,
}

fn name(tool: &Value) -> Option<&str> {
    tool["function"]["name"]
        .as_str()
        .or_else(|| tool["name"].as_str())
}

impl Native {
    pub fn prepare(&mut self, body: &mut Value, model: &str, wire: Wire) -> Result<()> {
        if body["model"] != "model"
            || body["stream"] != true
            || !body["previous_response_id"].is_null()
        {
            return Err(invalid().into());
        }
        let tools = body["tools"].as_array_mut().ok_or_else(invalid)?;
        tools.retain(|t| {
            matches!(name(t), Some("read" | "grep" | "glob"))
                || (!self.read_only && matches!(name(t), Some("edit" | "write")))
        });
        if tools.is_empty() {
            return Err(invalid().into());
        }
        body["model"] = model.into();
        if wire == Wire::Responses {
            body["store"] = false.into();
        }
        // A broken stream must not trigger a second billable attempt.
        let digest = Sha256::digest(serde_json::to_vec(&body)?).into();
        if self.previous.replace(digest) == Some(digest) {
            return Err(tr("Duplicate agent request stopped.", "已拦截重复的模型请求。").into());
        }
        Ok(())
    }
}

// Inspect complete frames before the CLI can act on a tool call. Chat tool
// names can arrive in fragments. Only allow names offered for this role.
pub(super) fn validate(raw: &[u8], body: &Value, wire: Wire) -> Result<()> {
    let tools = body["tools"].as_array().ok_or_else(invalid)?;
    let offered = |n: &str| tools.iter().any(|t| name(t) == Some(n));
    let frames = sse::parse(raw).map_err(|_| invalid())?;
    let blocked = tr(
        "The model requested a tool unavailable for this role. Nothing imported.",
        "模型请求了当前角色未获准使用的工具，未导入本轮改动。",
    );
    let mut finished = false;
    let mut calls = HashMap::<u64, String>::new();
    for frame in &frames {
        match wire {
            Wire::Chat => {
                for choice in frame["choices"].as_array().ok_or_else(invalid)? {
                    if choice["index"].as_u64().unwrap_or(0) != 0
                        || !choice["delta"]["function_call"].is_null()
                    {
                        return Err(invalid().into());
                    }
                    if let Some(items) = choice["delta"]["tool_calls"].as_array() {
                        for call in items {
                            let n = calls
                                .entry(call["index"].as_u64().unwrap_or(0))
                                .or_default();
                            n.push_str(call["function"]["name"].as_str().unwrap_or(""));
                        }
                    }
                    finished |= matches!(
                        choice["finish_reason"].as_str(),
                        Some("stop" | "tool_calls")
                    );
                }
            }
            Wire::Messages | Wire::Responses => {
                let item = if wire == Wire::Messages {
                    &frame["content_block"]
                } else {
                    &frame["item"]
                };
                if matches!(
                    item["type"].as_str(),
                    Some("tool_use" | "function_call" | "custom_tool_call")
                ) && !item["name"].as_str().is_some_and(offered)
                {
                    return Err(blocked.into());
                }
                finished |= frame["type"]
                    == if wire == Wire::Messages {
                        "message_stop"
                    } else {
                        "response.completed"
                    };
            }
        }
    }
    if calls.values().any(|n| !offered(n)) {
        return Err(blocked.into());
    }
    if !finished {
        return Err(invalid().into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_approved_tools_and_models_and_no_retry() {
        let mut route = Native {
            read_only: true,
            previous: None,
        };
        let input = json!({"model":"model","stream":true,"tools":[{"function":{"name":"read"}},{"function":{"name":"write"}},{"function":{"name":"shell"}}]});
        let mut body = input.clone();
        route.prepare(&mut body, "org/model", Wire::Chat).unwrap();
        assert_eq!(body["model"], "org/model");
        assert_eq!(body["tools"].as_array().unwrap().len(), 1);
        assert!(
            route
                .prepare(&mut input.clone(), "org/model", Wire::Chat)
                .is_err()
        );
        let call = |name: &str| {
            format!(
                "data: {}\n\n",
                json!({"choices":[{"delta":{"tool_calls":[{"function":{"name":name}}]},"finish_reason":"tool_calls"}]})
            )
        };
        assert!(validate(call("read").as_bytes(), &body, Wire::Chat).is_ok());
        assert!(validate(call("write").as_bytes(), &body, Wire::Chat).is_err());
        assert!(validate(b"data: {\"choices\":[]}\n\n", &body, Wire::Chat).is_err());
    }
}
