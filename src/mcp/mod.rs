use std::io::{BufRead, Write};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::agent::{execute_operation, resolve_endpoints, InputPayload, RunReport};
use crate::config::NodeId;

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    #[allow(dead_code)]
    jsonrpc: Option<String>,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Debug, Serialize)]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<JsonRpcError>,
}

#[derive(Debug, Serialize)]
struct JsonRpcError {
    code: i32,
    message: String,
}

#[derive(Debug, Deserialize)]
struct CallToolParams {
    name: String,
    #[serde(default)]
    arguments: Value,
}

#[derive(Debug, Serialize)]
struct ContentBlock {
    #[serde(rename = "type")]
    content_type: &'static str,
    text: String,
}

#[derive(Debug, Serialize)]
struct CallToolResult {
    content: Vec<ContentBlock>,
    #[serde(rename = "isError", skip_serializing_if = "std::ops::Not::not")]
    is_error: bool,
}

#[derive(Debug, Deserialize, Default)]
struct ToolArgs {
    #[serde(default)]
    endpoints: Option<Vec<String>>,
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    value: Option<String>,
    #[serde(default)]
    expected_version: Option<u64>,
    #[serde(default)]
    expected_value: Option<String>,
    #[serde(default)]
    if_not_exists: Option<bool>,
    #[serde(default)]
    resource: Option<String>,
    #[serde(default)]
    owner: Option<String>,
    #[serde(default)]
    ttl_ms: Option<u64>,
    #[serde(default)]
    intent: Option<String>,
    #[serde(default)]
    fencing_token: Option<u64>,
    #[serde(default)]
    prefix: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    node_id: Option<NodeId>,
    #[serde(default)]
    addr: Option<String>,
    #[serde(default)]
    members: Option<Vec<NodeId>>,
    #[serde(default)]
    read_only: Option<bool>,
    #[serde(default)]
    dry_run: Option<bool>,
}

/// Return MCP tool definitions for `tools/list` and `ferrium schema`
pub fn tool_definitions() -> Value {
    json!([
        {
            "name": "ferrium_get",
            "description": "Read a linearizable value by key from the Ferrium Raft cluster.",
            "inputSchema": {
                "type": "object",
                "required": ["key"],
                "properties": {
                    "key": {"type": "string", "description": "Key to retrieve"},
                    "endpoints": {"type": "array", "items": {"type": "string"}, "description": "Optional Ferrium node HTTP addresses"},
                    "dry_run": {"type": "boolean", "description": "Validate request without connecting"}
                }
            }
        },
        {
            "name": "ferrium_put",
            "description": "Write a key-value pair to the Ferrium Raft cluster (blocked if --read-only is enabled).",
            "inputSchema": {
                "type": "object",
                "required": ["key", "value"],
                "properties": {
                    "key": {"type": "string", "description": "Key to write"},
                    "value": {"type": "string", "description": "Value to store"},
                    "endpoints": {"type": "array", "items": {"type": "string"}, "description": "Optional Ferrium node HTTP addresses"},
                    "read_only": {"type": "boolean", "description": "Enforce read-only policy check"},
                    "dry_run": {"type": "boolean", "description": "Validate policy without writing"}
                }
            }
        },
        {
            "name": "ferrium_cas",
            "description": "Atomic Compare-And-Swap (CAS) on a key in the Ferrium Raft cluster using expected_version, expected_value, or if_not_exists preconditions.",
            "inputSchema": {
                "type": "object",
                "required": ["key", "value"],
                "properties": {
                    "key": {"type": "string", "description": "Key to conditionally update"},
                    "value": {"type": "string", "description": "New value to store if preconditions pass"},
                    "expected_version": {"type": "integer", "description": "Expected Raft log version of the key"},
                    "expected_value": {"type": "string", "description": "Expected current value of the key"},
                    "if_not_exists": {"type": "boolean", "description": "Only set the key if it does not currently exist"},
                    "endpoints": {"type": "array", "items": {"type": "string"}, "description": "Optional Ferrium node HTTP addresses"},
                    "read_only": {"type": "boolean", "description": "Enforce read-only policy check"},
                    "dry_run": {"type": "boolean", "description": "Validate policy without writing"}
                }
            }
        },
        {
            "name": "ferrium_delete",
            "description": "Delete a key from the Ferrium Raft cluster (blocked if --read-only is enabled).",
            "inputSchema": {
                "type": "object",
                "required": ["key"],
                "properties": {
                    "key": {"type": "string", "description": "Key to delete"},
                    "endpoints": {"type": "array", "items": {"type": "string"}, "description": "Optional Ferrium node HTTP addresses"},
                    "read_only": {"type": "boolean", "description": "Enforce read-only policy check"},
                    "dry_run": {"type": "boolean", "description": "Validate policy without deleting"}
                }
            }
        },
        {
            "name": "ferrium_scan",
            "description": "Scan/list keys and values in the Ferrium Raft state machine with optional prefix and limit.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "prefix": {"type": "string", "description": "Optional key prefix filter"},
                    "limit": {"type": "integer", "description": "Maximum number of keys to return"},
                    "endpoints": {"type": "array", "items": {"type": "string"}, "description": "Optional Ferrium node HTTP addresses"},
                    "dry_run": {"type": "boolean", "description": "Validate request without connecting"}
                }
            }
        },
        {
            "name": "ferrium_lock",
            "description": "Acquire a distributed TTL lease/mutex lock on a resource with a monotonic Raft fencing_token.",
            "inputSchema": {
                "type": "object",
                "required": ["resource"],
                "properties": {
                    "resource": {"type": "string", "description": "Resource identifier to lock (e.g. 'group:prod-web' or 'deploy:api')"},
                    "owner": {"type": "string", "description": "Agent or session identifier acquiring the lock"},
                    "ttl_ms": {"type": "integer", "description": "Lease time-to-live in milliseconds (default 60000)"},
                    "intent": {"type": "string", "description": "Human/agent-readable reason for holding the lock"},
                    "endpoints": {"type": "array", "items": {"type": "string"}, "description": "Optional Ferrium node HTTP addresses"},
                    "read_only": {"type": "boolean", "description": "Enforce read-only policy check"},
                    "dry_run": {"type": "boolean", "description": "Validate policy without locking"}
                }
            }
        },
        {
            "name": "ferrium_unlock",
            "description": "Release a distributed TTL lease/mutex lock held by owner (and optional fencing_token).",
            "inputSchema": {
                "type": "object",
                "required": ["resource"],
                "properties": {
                    "resource": {"type": "string", "description": "Resource identifier to unlock"},
                    "owner": {"type": "string", "description": "Agent or session identifier releasing the lock"},
                    "fencing_token": {"type": "integer", "description": "Optional fencing token to verify before release"},
                    "endpoints": {"type": "array", "items": {"type": "string"}, "description": "Optional Ferrium node HTTP addresses"},
                    "read_only": {"type": "boolean", "description": "Enforce read-only policy check"},
                    "dry_run": {"type": "boolean", "description": "Validate policy without unlocking"}
                }
            }
        },
        {
            "name": "ferrium_cluster_status",
            "description": "Inspect Ferrium Raft cluster nodes, current leader, term, commit index, and node health.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "endpoints": {"type": "array", "items": {"type": "string"}, "description": "Optional Ferrium node HTTP addresses"},
                    "dry_run": {"type": "boolean", "description": "Preview configured cluster endpoints without connecting"}
                }
            }
        }
    ])
}

/// Auto-register `ferrium` MCP server in Claude Code, Cursor, and Antigravity configs
pub fn install_mcp_config(binary_name: &str, read_only: bool) -> Result<Vec<PathBuf>, String> {
    let home =
        dirs::home_dir().ok_or_else(|| "Could not determine user home directory".to_string())?;
    install_mcp_config_in_home(&home, binary_name, read_only)
}

/// Testable helper that installs MCP config relative to a given home directory
pub fn install_mcp_config_in_home(
    home: &std::path::Path,
    binary_name: &str,
    read_only: bool,
) -> Result<Vec<PathBuf>, String> {
    let exe_path = std::env::current_exe()
        .ok()
        .and_then(|p| p.to_str().map(String::from))
        .unwrap_or_else(|| binary_name.to_string());

    let mut mcp_args = vec!["mcp".to_string()];
    if read_only {
        mcp_args.push("--read-only".to_string());
    }

    let targets = [
        home.join(".claude.json"),
        home.join(".cursor").join("mcp.json"),
        home.join(".gemini")
            .join("antigravity")
            .join("mcp_config.json"),
    ];

    let mut updated = Vec::new();
    for cfg_path in targets {
        if let Some(parent) = cfg_path.parent() {
            if std::fs::create_dir_all(parent).is_err() {
                continue;
            }
        }

        let mut root: serde_json::Map<String, Value> = std::fs::read_to_string(&cfg_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let servers_val = root
            .entry("mcpServers".to_string())
            .or_insert_with(|| json!({}));
        if !servers_val.is_object() {
            *servers_val = json!({});
        }
        if let Some(servers) = servers_val.as_object_mut() {
            servers.insert(
                binary_name.to_string(),
                json!({
                    "command": exe_path,
                    "args": mcp_args,
                }),
            );
        }

        if let Ok(mut out) = serde_json::to_string_pretty(&Value::Object(root)) {
            out.push('\n');
            if std::fs::write(&cfg_path, out).is_ok() {
                updated.push(cfg_path);
            }
        }
    }

    Ok(updated)
}

/// MCP JSON-RPC 2.0 server over `stdio`
pub struct McpServer {
    pub default_endpoints: Vec<String>,
    pub config_path: Option<PathBuf>,
    pub read_only: bool,
}

impl McpServer {
    pub fn new(
        default_endpoints: Vec<String>,
        config_path: Option<PathBuf>,
        read_only: bool,
    ) -> Self {
        Self {
            default_endpoints,
            config_path,
            read_only,
        }
    }

    pub async fn serve<R: BufRead, W: Write>(
        &self,
        reader: R,
        mut writer: W,
    ) -> std::io::Result<()> {
        for line in reader.lines() {
            let line = line?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            let req: JsonRpcRequest = match serde_json::from_str(trimmed) {
                Ok(r) => r,
                Err(e) => {
                    let err_resp = JsonRpcResponse {
                        jsonrpc: "2.0",
                        id: Value::Null,
                        result: None,
                        error: Some(JsonRpcError {
                            code: -32700,
                            message: format!("Parse error: {e}"),
                        }),
                    };
                    writeln!(writer, "{}", serde_json::to_string(&err_resp).unwrap())?;
                    writer.flush()?;
                    continue;
                }
            };

            // Notifications have no `id` field
            let Some(req_id) = req.id.clone() else {
                continue;
            };

            let resp = self.handle_request(req, req_id).await;
            writeln!(writer, "{}", serde_json::to_string(&resp).unwrap())?;
            writer.flush()?;
        }
        Ok(())
    }

    async fn handle_request(&self, req: JsonRpcRequest, req_id: Value) -> JsonRpcResponse {
        match req.method.as_str() {
            "initialize" => JsonRpcResponse {
                jsonrpc: "2.0",
                id: req_id,
                result: Some(json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": {
                        "tools": {}
                    },
                    "serverInfo": {
                        "name": "ferrium",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                })),
                error: None,
            },
            "ping" => JsonRpcResponse {
                jsonrpc: "2.0",
                id: req_id,
                result: Some(json!({})),
                error: None,
            },
            "tools/list" => JsonRpcResponse {
                jsonrpc: "2.0",
                id: req_id,
                result: Some(json!({
                    "tools": tool_definitions()
                })),
                error: None,
            },
            "tools/call" => {
                let params: CallToolParams = match serde_json::from_value(req.params) {
                    Ok(p) => p,
                    Err(e) => {
                        return JsonRpcResponse {
                            jsonrpc: "2.0",
                            id: req_id,
                            result: None,
                            error: Some(JsonRpcError {
                                code: -32602,
                                message: format!("Invalid params: {e}"),
                            }),
                        };
                    }
                };
                let tool_res = self.call_tool(params).await;
                JsonRpcResponse {
                    jsonrpc: "2.0",
                    id: req_id,
                    result: serde_json::to_value(tool_res).ok(),
                    error: None,
                }
            }
            other => JsonRpcResponse {
                jsonrpc: "2.0",
                id: req_id,
                result: None,
                error: Some(JsonRpcError {
                    code: -32601,
                    message: format!("Method not found: {other}"),
                }),
            },
        }
    }

    async fn call_tool(&self, params: CallToolParams) -> CallToolResult {
        let op = match params.name.as_str() {
            "ferrium_get" => "get",
            "ferrium_put" => "put",
            "ferrium_cas" => "cas",
            "ferrium_delete" => "delete",
            "ferrium_scan" => "scan",
            "ferrium_lock" => "lock_acquire",
            "ferrium_unlock" => "lock_release",
            "ferrium_cluster_status" => "status",
            unknown => {
                let rep = RunReport::validation_err(
                    unknown,
                    format!("unknown MCP tool '{unknown}'"),
                    self.read_only,
                    false,
                );
                return Self::report_to_tool_result(&rep);
            }
        };

        let args: ToolArgs = if params.arguments.is_null() {
            ToolArgs::default()
        } else {
            match serde_json::from_value(params.arguments) {
                Ok(a) => a,
                Err(e) => {
                    let rep = RunReport::validation_err(
                        op,
                        format!("invalid tool arguments: {e}"),
                        self.read_only,
                        false,
                    );
                    return Self::report_to_tool_result(&rep);
                }
            }
        };

        let explicit_eps = args
            .endpoints
            .unwrap_or_else(|| self.default_endpoints.clone());
        let (endpoints, config) = resolve_endpoints(&explicit_eps, self.config_path.as_ref());
        let effective_ro = self.read_only || args.read_only.unwrap_or(false);
        let effective_dry = args.dry_run.unwrap_or(false);

        let payload = InputPayload {
            operation: Some(op.to_string()),
            endpoints: Some(endpoints.clone()),
            key: args.key,
            value: args.value,
            expected_version: args.expected_version,
            expected_value: args.expected_value,
            if_not_exists: args.if_not_exists,
            resource: args.resource,
            owner: args.owner,
            ttl_ms: args.ttl_ms,
            intent: args.intent,
            fencing_token: args.fencing_token,
            prefix: args.prefix,
            limit: args.limit,
            node_id: args.node_id,
            addr: args.addr,
            members: args.members,
            read_only: Some(effective_ro),
            dry_run: Some(effective_dry),
        };

        let report = execute_operation(
            op,
            endpoints,
            &config,
            &payload,
            effective_ro,
            effective_dry,
        )
        .await;
        Self::report_to_tool_result(&report)
    }

    fn report_to_tool_result(report: &RunReport) -> CallToolResult {
        let text = serde_json::to_string_pretty(report).unwrap_or_else(|_| "{}".to_string());
        CallToolResult {
            content: vec![ContentBlock {
                content_type: "text",
                text,
            }],
            is_error: !report.ok,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[tokio::test]
    async fn test_mcp_initialize_and_tools_list() {
        let server = McpServer::new(vec!["127.0.0.1:8001".to_string()], None, true);
        let input = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"ferrium_put","arguments":{"key":"k","value":"v"}}}"#,
            "\n"
        );
        let mut out = Vec::new();
        server
            .serve(Cursor::new(input.as_bytes()), &mut out)
            .await
            .unwrap();

        let out_str = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = out_str.lines().collect();
        assert_eq!(lines.len(), 4);

        let r1: Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(r1["result"]["serverInfo"]["name"], "ferrium");

        let r3: Value = serde_json::from_str(lines[2]).unwrap();
        assert_eq!(r3["result"]["tools"].as_array().unwrap().len(), 8);

        let r4: Value = serde_json::from_str(lines[3]).unwrap();
        assert_eq!(r4["result"]["isError"], true);
        let text = r4["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("policy_blocked"));
    }

    #[test]
    fn test_install_mcp_config_in_home() {
        let tmp = tempfile::TempDir::new().unwrap();
        let updated = install_mcp_config_in_home(tmp.path(), "ferrium", true).unwrap();
        assert_eq!(updated.len(), 3);
        let claude_cfg: Value =
            serde_json::from_str(&std::fs::read_to_string(&updated[0]).unwrap()).unwrap();
        assert_eq!(
            claude_cfg["mcpServers"]["ferrium"]["args"],
            json!(["mcp", "--read-only"])
        );
    }
}
