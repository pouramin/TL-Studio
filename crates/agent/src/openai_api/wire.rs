//! The two other shapes a request can take: OpenAI's Responses and Google's
//! generateContent. The history stays as chat completions writes it, so a
//! conversation can move between all three; only what is sent and what comes
//! back is translated here.

use super::Partial;
use serde_json::{Value, json};

/// Reasoning the Responses API wants to see again.
const ITEMS: &str = "responses_items";
/// A Gemini reply as it came, with the signatures it wants to see again.
const PARTS: &str = "gemini_parts";

/// The parts of a message's content: its text, or its text and pictures.
fn content(message: &Value) -> Vec<Value> {
    match &message["content"] {
        Value::String(text) if !text.is_empty() => vec![json!({"type": "text", "text": text})],
        Value::Array(parts) => parts.clone(),
        _ => Vec::new(),
    }
}

fn arguments(call: &Value) -> Value {
    let text = call["function"]["arguments"].as_str().unwrap_or("{}");
    serde_json::from_str(text).unwrap_or_else(|_| json!({}))
}

pub fn responses_request(body: &Value) -> Value {
    let mut input = Vec::new();
    for message in body["messages"].as_array().into_iter().flatten() {
        match message["role"].as_str() {
            Some("tool") => input.push(json!({"type": "function_call_output",
                "call_id": message["tool_call_id"], "output": message["content"]})),
            Some("assistant") => {
                input.extend(message[ITEMS].as_array().into_iter().flatten().cloned());
                if message["content"].as_str().is_some_and(|t| !t.is_empty()) {
                    input.push(json!({"role": "assistant", "content": message["content"]}));
                }
                for call in message["tool_calls"].as_array().into_iter().flatten() {
                    input.push(json!({"type": "function_call", "call_id": call["id"],
                        "name": call["function"]["name"],
                        "arguments": call["function"]["arguments"]}));
                }
            }
            Some("user") => {
                let parts: Vec<Value> = content(message)
                    .iter()
                    .map(|part| match part["type"].as_str() {
                        Some("image_url") => json!({"type": "input_image", "detail": "auto",
                            "image_url": part["image_url"]["url"]}),
                        _ => json!({"type": "input_text", "text": part["text"]}),
                    })
                    .collect();
                input.push(json!({"role": "user", "content": parts}));
            }
            _ => input.push(json!({"role": "system", "content": message["content"]})),
        }
    }
    let tools: Vec<Value> = body["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            let f = &t["function"];
            json!({"type": "function", "name": f["name"], "description": f["description"],
                "parameters": f["parameters"], "strict": false})
        })
        .collect();
    // Nothing is kept on the server; reasoning comes back encrypted and is
    // sent again with the history.
    json!({"model": body["model"], "input": input, "tools": tools, "stream": true,
        "store": false, "include": ["reasoning.encrypted_content"]})
}

pub fn responses_event(
    partial: &mut Partial,
    event: &Value,
    on_text: &mut dyn FnMut(&str),
) -> Result<(), String> {
    match event["type"].as_str().unwrap_or_default() {
        "response.output_text.delta" => {
            let delta = event["delta"].as_str().unwrap_or_default();
            if !delta.is_empty() {
                partial.text.push_str(delta);
                on_text(delta);
            }
        }
        // Whole items, so no piece has to be put together here.
        "response.output_item.done" => {
            let item = &event["item"];
            let text = |name: &str| item[name].as_str().unwrap_or_default().to_string();
            match item["type"].as_str() {
                Some("function_call") if partial.calls.len() < 256 => {
                    partial
                        .calls
                        .push((text("call_id"), text("name"), text("arguments")));
                }
                Some("reasoning") if item["encrypted_content"].is_string() => {
                    let items = partial.extra.entry(ITEMS).or_insert_with(|| json!([]));
                    if let Some(items) = items.as_array_mut() {
                        items.push(item.clone());
                    }
                }
                _ => {}
            }
        }
        "response.completed" => {
            let response = &event["response"];
            partial.model = response["model"].as_str().map(str::to_string);
            let usage = &response["usage"];
            let count = |v: &Value| v.as_u64().unwrap_or(0);
            partial.prompt = count(&usage["input_tokens"]);
            partial.cached = count(&usage["input_tokens_details"]["cached_tokens"]);
            partial.output = count(&usage["output_tokens"]);
            partial.finish = "stop".into();
        }
        "response.incomplete" => {
            let why = event["response"]["incomplete_details"]["reason"].as_str();
            partial.finish = why.unwrap_or("incomplete").to_string();
        }
        "response.failed" | "error" => {
            let error = if event["response"]["error"].is_null() {
                event
            } else {
                &event["response"]["error"]
            };
            return Err(format!("the server reported: {error}"));
        }
        _ => {}
    }
    Ok(())
}

pub fn gemini_request(body: &Value) -> Value {
    let mut system = String::new();
    let mut contents: Vec<Value> = Vec::new();
    // The name and own id of each call, for answering it.
    let mut calls = std::collections::HashMap::new();
    let mut add = |role: &str, parts: Vec<Value>| {
        if parts.is_empty() {
            return;
        }
        // Results of one reply go back together.
        match contents.last_mut() {
            Some(last) if last["role"] == role => {
                if let Some(all) = last["parts"].as_array_mut() {
                    all.extend(parts);
                }
            }
            _ => contents.push(json!({"role": role, "parts": parts})),
        }
    };
    for message in body["messages"].as_array().into_iter().flatten() {
        match message["role"].as_str() {
            Some("system") => {
                system = message["content"].as_str().unwrap_or_default().to_string();
            }
            Some("user") => {
                let parts = content(message)
                    .iter()
                    .map(|part| match part["type"].as_str() {
                        Some("image_url") => {
                            let url = part["image_url"]["url"].as_str().unwrap_or_default();
                            let (kind, data) = url
                                .strip_prefix("data:")
                                .and_then(|u| u.split_once(";base64,"))
                                .unwrap_or_default();
                            json!({"inlineData": {"mimeType": kind, "data": data}})
                        }
                        _ => json!({"text": part["text"]}),
                    })
                    .collect();
                add("user", parts);
            }
            Some("assistant") => {
                let kept = message[PARTS].as_array();
                let own: Vec<&Value> = kept
                    .into_iter()
                    .flatten()
                    .filter_map(|p| p.get("functionCall"))
                    .collect();
                for (i, call) in message["tool_calls"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .enumerate()
                {
                    let name = call["function"]["name"].clone();
                    let id = match kept {
                        Some(_) => own.get(i).and_then(|c| c.get("id")).cloned(),
                        None => Some(call["id"].clone()),
                    };
                    calls.insert(call["id"].to_string(), (name, id));
                }
                let parts = match kept {
                    Some(parts) => parts.clone(),
                    None => {
                        let mut parts: Vec<Value> = content(message)
                            .iter()
                            .map(|p| json!({"text": p["text"]}))
                            .collect();
                        parts.extend(message["tool_calls"].as_array().into_iter().flatten().map(
                            |c| {
                                // A call Gemini did not make has no signature;
                                // this value tells it not to look for one.
                                json!({"functionCall": {"id": c["id"],
                                    "name": c["function"]["name"], "args": arguments(c)},
                                    "thoughtSignature": "skip_thought_signature_validator"})
                            },
                        ));
                        parts
                    }
                };
                add("model", parts);
            }
            Some("tool") => {
                if let Some((name, id)) = calls.get(&message["tool_call_id"].to_string()) {
                    let mut response = json!({"name": name,
                        "response": {"result": message["content"]}});
                    if let Some(id) = id {
                        response["id"] = id.clone();
                    }
                    add("user", vec![json!({"functionResponse": response})]);
                }
            }
            _ => {}
        }
    }
    let functions: Vec<Value> = body["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            let f = &t["function"];
            json!({"name": f["name"], "description": f["description"],
                "parametersJsonSchema": f["parameters"]})
        })
        .collect();
    let mut request = json!({"systemInstruction": {"parts": [{"text": system}]},
        "contents": contents});
    if !functions.is_empty() {
        request["tools"] = json!([{"functionDeclarations": functions}]);
    }
    request
}

pub fn gemini_event(
    partial: &mut Partial,
    event: &Value,
    on_text: &mut dyn FnMut(&str),
) -> Result<(), String> {
    if !event["error"].is_null() {
        return Err(format!("the server reported: {}", event["error"]));
    }
    if let Some(reason) = event["promptFeedback"]["blockReason"].as_str() {
        return Err(format!("the request was blocked: {reason}"));
    }
    if let Some(model) = event["modelVersion"].as_str() {
        partial.model = Some(model.chars().take(200).collect());
    }
    let usage = &event["usageMetadata"];
    if usage.is_object() {
        let count = |name: &str| usage[name].as_u64().unwrap_or(0);
        partial.prompt = count("promptTokenCount");
        partial.cached = count("cachedContentTokenCount");
        partial.output = count("candidatesTokenCount") + count("thoughtsTokenCount");
    }
    let candidate = &event["candidates"][0];
    for part in candidate["content"]["parts"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if let Some(text) = part["text"].as_str()
            && part["thought"] != true
            && !text.is_empty()
        {
            partial.text.push_str(text);
            on_text(text);
        }
        if let Some(call) = part.get("functionCall") {
            if partial.calls.len() >= 256 {
                return Err("too many tool calls in one reply".into());
            }
            let n = partial.calls.len();
            let id = call["id"].as_str().map_or_else(
                // Unique across the conversation, for a move to another model.
                || format!("call_{}_{n}", partial.prompt),
                str::to_string,
            );
            let name = call["name"].as_str().unwrap_or_default().to_string();
            let args = call.get("args").cloned().unwrap_or_else(|| json!({}));
            partial.calls.push((id, name, args.to_string()));
        }
        let parts = partial.extra.entry(PARTS).or_insert_with(|| json!([]));
        if let Some(parts) = parts.as_array_mut() {
            parts.push(part.clone());
        }
    }
    if let Some(finish) = candidate["finishReason"].as_str() {
        partial.finish = match finish {
            "STOP" => "stop".into(),
            other => other.to_string(),
        };
    }
    Ok(())
}
