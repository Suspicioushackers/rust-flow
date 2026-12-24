use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

use crate::db::decrypt_secret_json;

pub struct AiCallParams {
    pub provider: String,
    pub model: String,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub system_prompt: String,
    pub user_prompt: String,
    pub temperature: f64,
    pub session_key: Option<String>,
    pub memory_window: i64,
    pub tools: Vec<String>,
}

pub async fn load_credential_map(
    db: &PgPool,
    workspace_id: Uuid,
    credential_id: Option<Uuid>,
) -> Result<Option<(String, Value)>, String> {
    let Some(cred_id) = credential_id else {
        return Ok(None);
    };

    let row: Option<(String, bool, String)> = sqlx::query_as(
        "SELECT cred_type, is_zk, encrypted_data FROM credentials WHERE id = $1 AND workspace_id = $2",
    )
    .bind(cred_id)
    .bind(workspace_id)
    .fetch_optional(db)
    .await
    .map_err(|e| format!("Failed loading credential: {e}"))?;

    let Some((cred_type, is_zk, enc)) = row else {
        return Err(format!("Credential {cred_id} not found in workspace"));
    };
    if is_zk {
        return Err("This credential is Zero-Knowledge E2E encrypted and cannot be decrypted by the server without client unlock".to_string());
    }
    let decrypted = decrypt_secret_json(&enc)?;
    Ok(Some((cred_type, decrypted)))
}

pub async fn run_ai_node(
    db: &PgPool,
    http: &reqwest::Client,
    workspace_id: Uuid,
    credential_id: Option<Uuid>,
    params: AiCallParams,
    enable_tools: bool,
) -> Result<(Value, Vec<String>), String> {
    let mut trace_logs = Vec::new();
    let mut api_key = params.api_key.clone().unwrap_or_default();
    let mut base_url = params.base_url.clone().unwrap_or_default();
    let mut provider = params.provider.trim().to_lowercase();

    if let Some((cred_type, creds)) = load_credential_map(db, workspace_id, credential_id).await? {
        if provider.is_empty() || provider == "auto" {
            provider = cred_type.clone();
        }
        if api_key.trim().is_empty() {
            if let Some(k) = creds
                .get("apiKey")
                .or_else(|| creds.get("api_key"))
                .or_else(|| creds.get("token"))
                .and_then(Value::as_str)
            {
                api_key = k.to_string();
            }
        }
        if base_url.trim().is_empty() {
            if let Some(u) = creds
                .get("baseUrl")
                .or_else(|| creds.get("base_url"))
                .and_then(Value::as_str)
            {
                base_url = u.to_string();
            }
        }
    }

    if provider.is_empty() {
        provider = "openai".to_string();
    }

    if provider != "ollama" && api_key.trim().is_empty() {
        return Err(format!(
            "AI provider '{provider}' requires an API key (attach a Credential or set api_key)"
        ));
    }

    // Load recent conversation memory if session_key is provided
    let mut history: Vec<(String, String)> = Vec::new();
    if let Some(ref sk) = params.session_key {
        if !sk.trim().is_empty() && params.memory_window > 0 {
            let rows: Vec<(String, String)> = sqlx::query_as(
                r#"
                SELECT role, content
                FROM ai_memory
                WHERE workspace_id = $1 AND session_key = $2
                ORDER BY created_at DESC
                LIMIT $3
                "#,
            )
            .bind(workspace_id)
            .bind(sk.trim())
            .bind(params.memory_window.min(40))
            .fetch_all(db)
            .await
            .map_err(|e| format!("Failed loading AI memory: {e}"))?;

            history = rows.into_iter().rev().collect();
        }
    }

    let (reply_text, tool_calls_used, model_used) = match provider.as_str() {
        "anthropic" => {
            call_anthropic(http, &api_key, &base_url, &params, &history).await?
        }
        "gemini" => {
            call_gemini(http, &api_key, &base_url, &params, &history).await?
        }
        "ollama" => {
            let url = if base_url.trim().is_empty() {
                "http://localhost:11434/v1".to_string()
            } else {
                base_url.clone()
            };
            call_openai_compatible(
                db,
                http,
                workspace_id,
                &url,
                &api_key,
                &params,
                &history,
                enable_tools,
                &mut trace_logs,
            )
            .await?
        }
        _ => {
            let url = if base_url.trim().is_empty() {
                "https://api.openai.com/v1".to_string()
            } else {
                base_url.clone()
            };
            call_openai_compatible(
                db,
                http,
                workspace_id,
                &url,
                &api_key,
                &params,
                &history,
                enable_tools,
                &mut trace_logs,
            )
            .await?
        }
    };

    // Persist user + assistant turn to ai_memory
    if let Some(ref sk) = params.session_key {
        let key = sk.trim();
        if !key.is_empty() {
            for (role, content) in [("user", &params.user_prompt), ("assistant", &reply_text)] {
                let _ = sqlx::query(
                    "INSERT INTO ai_memory (id, workspace_id, session_key, role, content) VALUES ($1, $2, $3, $4, $5)",
                )
                .bind(Uuid::new_v4())
                .bind(workspace_id)
                .bind(key)
                .bind(role)
                .bind(content)
                .execute(db)
                .await;
            }
        }
    }

    let parsed_json: Option<Value> = serde_json::from_str(reply_text.trim()).ok();

    Ok((
        json!({
            "provider": provider,
            "model": model_used,
            "output": reply_text,
            "json": parsed_json,
            "tool_calls": tool_calls_used,
            "memory_session": params.session_key,
        }),
        trace_logs,
    ))
}

#[allow(clippy::too_many_arguments)]
async fn call_openai_compatible(
    db: &PgPool,
    http: &reqwest::Client,
    workspace_id: Uuid,
    base_url: &str,
    api_key: &str,
    params: &AiCallParams,
    history: &[(String, String)],
    enable_tools: bool,
    trace_logs: &mut Vec<String>,
) -> Result<(String, Vec<Value>, String), String> {
    let model = if params.model.trim().is_empty() {
        "gpt-4o-mini".to_string()
    } else {
        params.model.clone()
    };

    let endpoint = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let mut messages: Vec<Value> = Vec::new();
    if !params.system_prompt.trim().is_empty() {
        messages.push(json!({ "role": "system", "content": params.system_prompt }));
    }
    for (role, content) in history {
        messages.push(json!({ "role": role, "content": content }));
    }
    messages.push(json!({ "role": "user", "content": params.user_prompt }));

    let tool_defs = if enable_tools {
        build_openai_tool_defs(&params.tools)
    } else {
        Vec::new()
    };

    let mut recorded_tools = Vec::new();

    for _round in 0..5 {
        let mut body = json!({
            "model": model,
            "messages": messages,
            "temperature": params.temperature,
        });
        if !tool_defs.is_empty() {
            body["tools"] = Value::Array(tool_defs.clone());
        }

        let mut req = http.post(&endpoint).json(&body);
        if !api_key.trim().is_empty() {
            req = req.bearer_auth(api_key.trim());
        }

        let resp = req
            .send()
            .await
            .map_err(|e| format!("LLM request failed: {e}"))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(format!("LLM HTTP {}: {}", status.as_u16(), text));
        }

        let parsed: Value = serde_json::from_str(&text)
            .map_err(|e| format!("Invalid LLM JSON response: {e}"))?;
        let msg = parsed
            .pointer("/choices/0/message")
            .cloned()
            .ok_or_else(|| "LLM response missing choices[0].message".to_string())?;

        if let Some(tool_calls) = msg.get("tool_calls").and_then(Value::as_array) {
            if !tool_calls.is_empty() {
                messages.push(msg.clone());
                for tc in tool_calls {
                    let tc_id = tc.get("id").and_then(Value::as_str).unwrap_or("call_0");
                    let fn_name = tc
                        .pointer("/function/name")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let args_raw = tc
                        .pointer("/function/arguments")
                        .and_then(Value::as_str)
                        .unwrap_or("{}");
                    let args: Value = serde_json::from_str(args_raw).unwrap_or_else(|_| json!({}));

                    let result = execute_agent_tool(db, http, workspace_id, fn_name, &args).await;
                    trace_logs.push(format!("[ai-tool:{fn_name}] {result}"));
                    recorded_tools.push(json!({
                        "tool": fn_name,
                        "args": args,
                        "result": result,
                    }));

                    messages.push(json!({
                        "role": "tool",
                        "tool_call_id": tc_id,
                        "content": result,
                    }));
                }
                continue;
            }
        }

        let content = msg
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        return Ok((content, recorded_tools, model));
    }

    Err("AI agent exceeded max tool-calling rounds (5)".to_string())
}

async fn call_anthropic(
    http: &reqwest::Client,
    api_key: &str,
    base_url: &str,
    params: &AiCallParams,
    history: &[(String, String)],
) -> Result<(String, Vec<Value>, String), String> {
    let model = if params.model.trim().is_empty() {
        "claude-3-5-haiku-latest".to_string()
    } else {
        params.model.clone()
    };
    let url = if base_url.trim().is_empty() {
        "https://api.anthropic.com/v1/messages".to_string()
    } else {
        format!("{}/messages", base_url.trim_end_matches('/'))
    };

    let mut messages: Vec<Value> = history
        .iter()
        .map(|(r, c)| json!({ "role": if r == "assistant" { "assistant" } else { "user" }, "content": c }))
        .collect();
    messages.push(json!({ "role": "user", "content": params.user_prompt }));

    let mut body = json!({
        "model": model,
        "max_tokens": 1024,
        "temperature": params.temperature,
        "messages": messages,
    });
    if !params.system_prompt.trim().is_empty() {
        body["system"] = Value::String(params.system_prompt.clone());
    }

    let resp = http
        .post(&url)
        .header("x-api-key", api_key.trim())
        .header("anthropic-version", "2023-06-01")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Anthropic request failed: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!("Anthropic HTTP {}: {}", status.as_u16(), text));
    }
    let parsed: Value = serde_json::from_str(&text)
        .map_err(|e| format!("Invalid Anthropic JSON response: {e}"))?;
    let reply = parsed
        .pointer("/content/0/text")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Ok((reply, Vec::new(), model))
}

async fn call_gemini(
    http: &reqwest::Client,
    api_key: &str,
    base_url: &str,
    params: &AiCallParams,
    history: &[(String, String)],
) -> Result<(String, Vec<Value>, String), String> {
    let model = if params.model.trim().is_empty() {
        "gemini-2.5-flash".to_string()
    } else {
        params.model.clone()
    };
    let root = if base_url.trim().is_empty() {
        "https://generativelanguage.googleapis.com/v1beta"
    } else {
        base_url.trim_end_matches('/')
    };
    let url = format!("{root}/models/{model}:generateContent?key={}", api_key.trim());

    let mut contents: Vec<Value> = history
        .iter()
        .map(|(r, c)| {
            json!({
                "role": if r == "assistant" { "model" } else { "user" },
                "parts": [{ "text": c }]
            })
        })
        .collect();
    contents.push(json!({ "role": "user", "parts": [{ "text": params.user_prompt }] }));

    let mut body = json!({
        "contents": contents,
        "generationConfig": { "temperature": params.temperature }
    });
    if !params.system_prompt.trim().is_empty() {
        body["systemInstruction"] = json!({ "parts": [{ "text": params.system_prompt }] });
    }

    let resp = http
        .post(&url)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Gemini request failed: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!("Gemini HTTP {}: {}", status.as_u16(), text));
    }
    let parsed: Value = serde_json::from_str(&text)
        .map_err(|e| format!("Invalid Gemini JSON response: {e}"))?;
    let reply = parsed
        .pointer("/candidates/0/content/parts/0/text")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Ok((reply, Vec::new(), model))
}

fn build_openai_tool_defs(enabled: &[String]) -> Vec<Value> {
    let all = [
        (
            "calculator",
            json!({
                "type": "function",
                "function": {
                    "name": "calculator",
                    "description": "Evaluate an arithmetic math expression (+, -, *, /, parentheses).",
                    "parameters": {
                        "type": "object",
                        "properties": { "expression": { "type": "string" } },
                        "required": ["expression"]
                    }
                }
            }),
        ),
        (
            "current_time",
            json!({
                "type": "function",
                "function": {
                    "name": "current_time",
                    "description": "Get the current UTC timestamp.",
                    "parameters": { "type": "object", "properties": {} }
                }
            }),
        ),
        (
            "http_fetch",
            json!({
                "type": "function",
                "function": {
                    "name": "http_fetch",
                    "description": "Fetch JSON or text from an http:// or https:// URL via GET.",
                    "parameters": {
                        "type": "object",
                        "properties": { "url": { "type": "string" } },
                        "required": ["url"]
                    }
                }
            }),
        ),
        (
            "data_table_lookup",
            json!({
                "type": "function",
                "function": {
                    "name": "data_table_lookup",
                    "description": "Query rows from a workspace Data Table by table name.",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "table_name": { "type": "string" },
                            "limit": { "type": "integer" }
                        },
                        "required": ["table_name"]
                    }
                }
            }),
        ),
        (
            "data_table_insert",
            json!({
                "type": "function",
                "function": {
                    "name": "data_table_insert",
                    "description": "Insert a JSON row into a workspace Data Table.",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "table_name": { "type": "string" },
                            "row": { "type": "object" }
                        },
                        "required": ["table_name", "row"]
                    }
                }
            }),
        ),
    ];

    all.into_iter()
        .filter(|(name, _)| enabled.is_empty() || enabled.iter().any(|t| t == name))
        .map(|(_, schema)| schema)
        .collect()
}

async fn execute_agent_tool(
    db: &PgPool,
    http: &reqwest::Client,
    workspace_id: Uuid,
    name: &str,
    args: &Value,
) -> String {
    match name {
        "calculator" => {
            let expr = args.get("expression").and_then(Value::as_str).unwrap_or("");
            match eval_math(expr) {
                Ok(v) => v.to_string(),
                Err(e) => format!("Error: {e}"),
            }
        }
        "current_time" => {
            let row: Result<(String,), _> = sqlx::query_as(
                "SELECT to_char(NOW() AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')",
            )
            .fetch_one(db)
            .await;
            row.map(|r| r.0).unwrap_or_else(|_| "unknown".to_string())
        }
        "http_fetch" => {
            let url = args.get("url").and_then(Value::as_str).unwrap_or("");
            if !url.starts_with("http://") && !url.starts_with("https://") {
                return "Error: URL must start with http:// or https://".to_string();
            }
            match http.get(url).send().await {
                Ok(r) => {
                    let body = r.text().await.unwrap_or_default();
                    body.chars().take(1500).collect()
                }
                Err(e) => format!("HTTP error: {e}"),
            }
        }
        "data_table_lookup" => {
            let table_name = args.get("table_name").and_then(Value::as_str).unwrap_or("");
            let limit = args.get("limit").and_then(Value::as_i64).unwrap_or(20).clamp(1, 50);
            let rows: Result<Vec<(Value,)>, _> = sqlx::query_as(
                r#"
                SELECT r.data
                FROM data_rows r
                JOIN data_tables t ON t.id = r.table_id
                WHERE t.workspace_id = $1 AND LOWER(t.name) = LOWER($2)
                ORDER BY r.created_at DESC
                LIMIT $3
                "#,
            )
            .bind(workspace_id)
            .bind(table_name)
            .bind(limit)
            .fetch_all(db)
            .await;
            match rows {
                Ok(list) => {
                    let vals: Vec<Value> = list.into_iter().map(|x| x.0).collect();
                    serde_json::to_string(&vals).unwrap_or_else(|_| "[]".to_string())
                }
                Err(e) => format!("DB lookup error: {e}"),
            }
        }
        "data_table_insert" => {
            let table_name = args.get("table_name").and_then(Value::as_str).unwrap_or("");
            let row_data = args.get("row").cloned().unwrap_or_else(|| json!({}));
            let tbl: Result<Option<(Uuid,)>, _> = sqlx::query_as(
                "SELECT id FROM data_tables WHERE workspace_id = $1 AND LOWER(name) = LOWER($2)",
            )
            .bind(workspace_id)
            .bind(table_name)
            .fetch_optional(db)
            .await;
            match tbl {
                Ok(Some((tid,))) => {
                    let id = Uuid::new_v4();
                    let res = sqlx::query(
                        "INSERT INTO data_rows (id, table_id, data) VALUES ($1, $2, $3)",
                    )
                    .bind(id)
                    .bind(tid)
                    .bind(row_data)
                    .execute(db)
                    .await;
                    match res {
                        Ok(_) => format!("Inserted row {id}"),
                        Err(e) => format!("Insert error: {e}"),
                    }
                }
                Ok(None) => format!("Table '{table_name}' not found"),
                Err(e) => format!("DB error: {e}"),
            }
        }
        other => format!("Unknown tool '{other}'"),
    }
}

pub fn eval_math(expr: &str) -> Result<f64, String> {
    let tokens = tokenize_math(expr)?;
    let mut pos = 0;
    let val = parse_add_sub(&tokens, &mut pos)?;
    if pos != tokens.len() {
        return Err("Unexpected trailing characters".to_string());
    }
    Ok(val)
}

#[derive(Debug, Clone)]
enum MathTok {
    Num(f64),
    Op(char),
    LParen,
    RParen,
}

fn tokenize_math(s: &str) -> Result<Vec<MathTok>, String> {
    let mut out = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let num_str: String = chars[start..i].iter().collect();
            let n: f64 = num_str.parse().map_err(|_| format!("Invalid number '{num_str}'"))?;
            out.push(MathTok::Num(n));
            continue;
        }
        match c {
            '+' | '-' | '*' | '/' => out.push(MathTok::Op(c)),
            '(' => out.push(MathTok::LParen),
            ')' => out.push(MathTok::RParen),
            _ => return Err(format!("Unsupported character '{c}'")),
        }
        i += 1;
    }
    Ok(out)
}

fn parse_add_sub(toks: &[MathTok], pos: &mut usize) -> Result<f64, String> {
    let mut left = parse_mul_div(toks, pos)?;
    while let Some(MathTok::Op(op @ ('+' | '-'))) = toks.get(*pos) {
        let op = *op;
        *pos += 1;
        let right = parse_mul_div(toks, pos)?;
        left = if op == '+' { left + right } else { left - right };
    }
    Ok(left)
}

fn parse_mul_div(toks: &[MathTok], pos: &mut usize) -> Result<f64, String> {
    let mut left = parse_atom(toks, pos)?;
    while let Some(MathTok::Op(op @ ('*' | '/'))) = toks.get(*pos) {
        let op = *op;
        *pos += 1;
        let right = parse_atom(toks, pos)?;
        if op == '/' {
            if right == 0.0 {
                return Err("Division by zero".to_string());
            }
            left /= right;
        } else {
            left *= right;
        }
    }
    Ok(left)
}

fn parse_atom(toks: &[MathTok], pos: &mut usize) -> Result<f64, String> {
    match toks.get(*pos) {
        Some(MathTok::Num(n)) => {
            *pos += 1;
            Ok(*n)
        }
        Some(MathTok::Op('-')) => {
            *pos += 1;
            Ok(-parse_atom(toks, pos)?)
        }
        Some(MathTok::LParen) => {
            *pos += 1;
            let v = parse_add_sub(toks, pos)?;
            if !matches!(toks.get(*pos), Some(MathTok::RParen)) {
                return Err("Missing closing parenthesis".to_string());
            }
            *pos += 1;
            Ok(v)
        }
        _ => Err("Invalid math expression".to_string()),
    }
}
