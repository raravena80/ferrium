use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::client::FerriumClient;
use crate::config::{FerriumConfig, LeaseEntry, NodeId};
use crate::tls::ClientTlsConfig;
use crate::FerriumError;

/// Actionable error categories for AI agents and automated pipelines
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCategory {
    ValidationError,
    PolicyBlocked,
    Conflict,
    NotLeader,
    Timeout,
    ConnectionRefused,
    RaftError,
    InternalError,
}

/// Output format for CLI commands
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OutputFormat {
    #[default]
    Text,
    Json,
    Jsonl,
}

impl std::str::FromStr for OutputFormat {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "text" | "human" | "pretty" => Ok(Self::Text),
            "json" => Ok(Self::Json),
            "jsonl" | "ndjson" => Ok(Self::Jsonl),
            other => Err(format!(
                "invalid output format '{other}': expected text, json, or jsonl"
            )),
        }
    }
}

/// Summary statistics for a CLI / MCP operation
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RunSummary {
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub duration_ms: u64,
    pub read_only: bool,
    pub dry_run: bool,
}

/// Per-operation or per-node result entry
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OperationResult {
    pub operation: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_version: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lease: Option<LeaseEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub found: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entries: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metrics: Option<Value>,
    pub ok: bool,
    pub dry_run: bool,
    pub duration_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_category: Option<ErrorCategory>,
}

/// Deterministic top-level JSON report returned by Ferrium CLI and MCP tools
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunReport {
    pub ok: bool,
    pub operation: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_category: Option<ErrorCategory>,
    pub summary: RunSummary,
    pub results: Vec<OperationResult>,
}

impl RunReport {
    pub fn blocked(operation: &str, reason: String, read_only: bool, dry_run: bool) -> Self {
        let res = OperationResult {
            operation: operation.to_string(),
            ok: false,
            dry_run,
            error: Some(reason.clone()),
            error_category: Some(ErrorCategory::PolicyBlocked),
            ..Default::default()
        };
        Self {
            ok: false,
            operation: operation.to_string(),
            error: Some(reason),
            error_category: Some(ErrorCategory::PolicyBlocked),
            summary: RunSummary {
                total: 1,
                succeeded: 0,
                failed: 1,
                duration_ms: 0,
                read_only,
                dry_run,
            },
            results: vec![res],
        }
    }

    pub fn validation_err(operation: &str, reason: String, read_only: bool, dry_run: bool) -> Self {
        let res = OperationResult {
            operation: operation.to_string(),
            ok: false,
            dry_run,
            error: Some(reason.clone()),
            error_category: Some(ErrorCategory::ValidationError),
            ..Default::default()
        };
        Self {
            ok: false,
            operation: operation.to_string(),
            error: Some(reason),
            error_category: Some(ErrorCategory::ValidationError),
            summary: RunSummary {
                total: 1,
                succeeded: 0,
                failed: 1,
                duration_ms: 0,
                read_only,
                dry_run,
            },
            results: vec![res],
        }
    }
}

/// Structured input payload accepted via `--input-json`
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InputPayload {
    #[serde(default)]
    pub operation: Option<String>,
    #[serde(default)]
    pub endpoints: Option<Vec<String>>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub expected_version: Option<u64>,
    #[serde(default)]
    pub expected_value: Option<String>,
    #[serde(default)]
    pub if_not_exists: Option<bool>,
    #[serde(default)]
    pub resource: Option<String>,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub ttl_ms: Option<u64>,
    #[serde(default)]
    pub intent: Option<String>,
    #[serde(default)]
    pub fencing_token: Option<u64>,
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
    #[serde(default)]
    pub node_id: Option<NodeId>,
    #[serde(default)]
    pub addr: Option<String>,
    #[serde(default)]
    pub members: Option<Vec<NodeId>>,
    #[serde(default)]
    pub read_only: Option<bool>,
    #[serde(default)]
    pub dry_run: Option<bool>,
}

/// Categorize a `FerriumError` into a deterministic `ErrorCategory`
pub fn categorize_error(err: &FerriumError) -> ErrorCategory {
    let msg = err.to_string().to_ascii_lowercase();
    if msg.contains("no leader") || msg.contains("not leader") || msg.contains("forward") {
        ErrorCategory::NotLeader
    } else if msg.contains("timed out") || msg.contains("timeout") {
        ErrorCategory::Timeout
    } else if msg.contains("failed to connect")
        || msg.contains("connection refused")
        || msg.contains("no nodes available")
        || msg.contains("error trying to connect")
    {
        ErrorCategory::ConnectionRefused
    } else {
        match err {
            FerriumError::Config(_) | FerriumError::Serde(_) => ErrorCategory::ValidationError,
            FerriumError::Network(_) => ErrorCategory::ConnectionRefused,
            FerriumError::Raft(_) => ErrorCategory::RaftError,
            FerriumError::Storage(_) | FerriumError::Io(_) => ErrorCategory::InternalError,
        }
    }
}

/// Check if an operation is mutating and blocked under `--read-only`
pub fn is_mutating_operation(op: &str) -> bool {
    matches!(
        op,
        "put"
            | "set"
            | "cas"
            | "delete"
            | "lock_acquire"
            | "lock-acquire"
            | "lock"
            | "lock_release"
            | "lock-release"
            | "unlock"
            | "init"
            | "add_learner"
            | "add-learner"
            | "change_membership"
            | "change-membership"
    )
}

/// Resolve cluster endpoints from CLI flags, config file, or defaults
pub fn resolve_endpoints(
    explicit_endpoints: &[String],
    config_path: Option<&PathBuf>,
) -> (Vec<String>, FerriumConfig) {
    let cfg = match config_path {
        Some(path) => FerriumConfig::from_file(path).unwrap_or_default(),
        None => FerriumConfig::load_default().unwrap_or_default(),
    };

    if !explicit_endpoints.is_empty() {
        return (explicit_endpoints.to_vec(), cfg);
    }

    let mut nodes = vec![cfg.node.http_addr.to_string()];
    for peer in cfg.cluster.get_all_peers().values() {
        let addr = peer.http_addr.to_string();
        if !nodes.contains(&addr) {
            nodes.push(addr);
        }
    }
    (nodes, cfg)
}

/// Create a `FerriumClient` from resolved endpoints and configuration
pub fn build_client(endpoints: Vec<String>, config: &FerriumConfig) -> FerriumClient {
    let tls_cfg = ClientTlsConfig::from_security_config(&config.security)
        .ok()
        .flatten()
        .map(Arc::new);
    FerriumClient::with_tls_config(endpoints, tls_cfg)
}

/// Execute an agent-aware KV or cluster operation and return a structured `RunReport`
pub async fn execute_operation(
    operation: &str,
    endpoints: Vec<String>,
    config: &FerriumConfig,
    payload: &InputPayload,
    read_only: bool,
    dry_run: bool,
) -> RunReport {
    let start = Instant::now();
    let op = operation.trim().to_ascii_lowercase();

    // 1. Enforce --read-only policy guardrail
    if read_only && is_mutating_operation(&op) {
        return RunReport::blocked(
            &op,
            format!("blocked by read-only policy: operation '{op}' mutates cluster or KV state"),
            read_only,
            dry_run,
        );
    }

    // 2. Validate required parameters before network calls
    match op.as_str() {
        "get" | "delete" => {
            if payload.key.as_deref().unwrap_or("").is_empty() {
                return RunReport::validation_err(
                    &op,
                    format!("operation '{op}' requires a non-empty 'key'"),
                    read_only,
                    dry_run,
                );
            }
        }
        "put" | "set" | "cas" => {
            if payload.key.as_deref().unwrap_or("").is_empty() {
                return RunReport::validation_err(
                    &op,
                    format!("operation '{op}' requires a non-empty 'key'"),
                    read_only,
                    dry_run,
                );
            }
            if payload.value.is_none() {
                return RunReport::validation_err(
                    &op,
                    format!("operation '{op}' requires a 'value'"),
                    read_only,
                    dry_run,
                );
            }
        }
        "lock_acquire" | "lock-acquire" | "lock" | "lock_release" | "lock-release" | "unlock"
        | "lock_status" | "lock-status" => {
            let res_name = payload
                .resource
                .as_deref()
                .or(payload.key.as_deref())
                .unwrap_or("");
            if res_name.is_empty() {
                return RunReport::validation_err(
                    &op,
                    format!("operation '{op}' requires a non-empty 'resource'"),
                    read_only,
                    dry_run,
                );
            }
        }
        "add_learner" | "add-learner" => {
            if payload.node_id.unwrap_or(0) == 0 || payload.addr.as_deref().unwrap_or("").is_empty()
            {
                return RunReport::validation_err(
                    &op,
                    "operation 'add-learner' requires 'node_id' (> 0) and 'addr'".to_string(),
                    read_only,
                    dry_run,
                );
            }
        }
        "change_membership" | "change-membership" => {
            if payload.members.as_ref().is_none_or(|m| m.is_empty()) {
                return RunReport::validation_err(
                    &op,
                    "operation 'change-membership' requires non-empty 'members'".to_string(),
                    read_only,
                    dry_run,
                );
            }
        }
        "scan" | "list" | "status" | "cluster" | "inventory" | "init" => {}
        other => {
            return RunReport::validation_err(
                other,
                format!("unsupported operation '{other}'"),
                read_only,
                dry_run,
            );
        }
    }

    // 3. Handle --dry-run without mutating or opening network connections
    if dry_run {
        let elapsed = start.elapsed().as_millis() as u64;
        let res = OperationResult {
            operation: op.clone(),
            node: endpoints.first().cloned(),
            key: payload.key.clone(),
            value: payload.value.clone(),
            ok: true,
            dry_run: true,
            duration_ms: elapsed,
            ..Default::default()
        };
        return RunReport {
            ok: true,
            operation: op,
            error: None,
            error_category: None,
            summary: RunSummary {
                total: 1,
                succeeded: 1,
                failed: 0,
                duration_ms: elapsed,
                read_only,
                dry_run: true,
            },
            results: vec![res],
        };
    }

    let mut client = build_client(endpoints.clone(), config);

    match op.as_str() {
        "get" => {
            let key = payload.key.clone().unwrap_or_default();
            match client.get(key.clone()).await {
                Ok(val) => {
                    let elapsed = start.elapsed().as_millis() as u64;
                    let found = val.is_some();
                    RunReport {
                        ok: true,
                        operation: "get".to_string(),
                        error: None,
                        error_category: None,
                        summary: RunSummary {
                            total: 1,
                            succeeded: 1,
                            failed: 0,
                            duration_ms: elapsed,
                            read_only,
                            dry_run,
                        },
                        results: vec![OperationResult {
                            operation: "get".to_string(),
                            key: Some(key),
                            value: val,
                            found: Some(found),
                            ok: true,
                            dry_run,
                            duration_ms: elapsed,
                            ..Default::default()
                        }],
                    }
                }
                Err(e) => error_report("get", Some(key), e, start, read_only, dry_run),
            }
        }
        "put" | "set" => {
            let key = payload.key.clone().unwrap_or_default();
            let value = payload.value.clone().unwrap_or_default();
            match client.set(key.clone(), value.clone()).await {
                Ok(()) => {
                    let elapsed = start.elapsed().as_millis() as u64;
                    RunReport {
                        ok: true,
                        operation: "put".to_string(),
                        error: None,
                        error_category: None,
                        summary: RunSummary {
                            total: 1,
                            succeeded: 1,
                            failed: 0,
                            duration_ms: elapsed,
                            read_only,
                            dry_run,
                        },
                        results: vec![OperationResult {
                            operation: "put".to_string(),
                            key: Some(key),
                            value: Some(value),
                            ok: true,
                            dry_run,
                            duration_ms: elapsed,
                            ..Default::default()
                        }],
                    }
                }
                Err(e) => error_report("put", Some(key), e, start, read_only, dry_run),
            }
        }
        "delete" => {
            let key = payload.key.clone().unwrap_or_default();
            match client.delete(key.clone()).await {
                Ok(()) => {
                    let elapsed = start.elapsed().as_millis() as u64;
                    RunReport {
                        ok: true,
                        operation: "delete".to_string(),
                        error: None,
                        error_category: None,
                        summary: RunSummary {
                            total: 1,
                            succeeded: 1,
                            failed: 0,
                            duration_ms: elapsed,
                            read_only,
                            dry_run,
                        },
                        results: vec![OperationResult {
                            operation: "delete".to_string(),
                            key: Some(key),
                            ok: true,
                            dry_run,
                            duration_ms: elapsed,
                            ..Default::default()
                        }],
                    }
                }
                Err(e) => error_report("delete", Some(key), e, start, read_only, dry_run),
            }
        }
        "cas" => {
            let key = payload.key.clone().unwrap_or_default();
            let value = payload.value.clone().unwrap_or_default();
            let exp_ver = payload.expected_version;
            let exp_val = payload.expected_value.clone();
            let if_nx = payload.if_not_exists.unwrap_or(false);
            match client
                .cas(key.clone(), value.clone(), exp_ver, exp_val, if_nx)
                .await
            {
                Ok((swapped, version, cur_val, cur_ver)) => {
                    let elapsed = start.elapsed().as_millis() as u64;
                    let err_msg = if swapped {
                        None
                    } else {
                        Some(format!(
                            "CAS precondition failed for key '{key}': current_version={cur_ver:?}, current_value={cur_val:?}"
                        ))
                    };
                    let err_cat = if swapped {
                        None
                    } else {
                        Some(ErrorCategory::Conflict)
                    };
                    RunReport {
                        ok: swapped,
                        operation: "cas".to_string(),
                        error: err_msg.clone(),
                        error_category: err_cat,
                        summary: RunSummary {
                            total: 1,
                            succeeded: usize::from(swapped),
                            failed: usize::from(!swapped),
                            duration_ms: elapsed,
                            read_only,
                            dry_run,
                        },
                        results: vec![OperationResult {
                            operation: "cas".to_string(),
                            key: Some(key),
                            value: if swapped { Some(value) } else { None },
                            version: Some(version),
                            current_value: cur_val,
                            current_version: cur_ver,
                            ok: swapped,
                            dry_run,
                            duration_ms: elapsed,
                            error: err_msg,
                            error_category: err_cat,
                            ..Default::default()
                        }],
                    }
                }
                Err(e) => error_report("cas", Some(key), e, start, read_only, dry_run),
            }
        }
        "lock_acquire" | "lock-acquire" | "lock" | "lock_release" | "lock-release" | "unlock"
        | "lock_status" | "lock-status" => {
            let action = match op.as_str() {
                "lock_acquire" | "lock-acquire" | "lock" => "acquire",
                "lock_release" | "lock-release" | "unlock" => "release",
                _ => "status",
            };
            let resource = payload
                .resource
                .clone()
                .or_else(|| payload.key.clone())
                .unwrap_or_default();
            let owner = payload
                .owner
                .clone()
                .unwrap_or_else(|| "ferrium-agent".to_string());
            let ttl_ms = payload.ttl_ms.unwrap_or(60_000);
            let intent = payload.intent.clone();
            let token = payload.fencing_token;

            match client
                .lock(
                    action,
                    resource.clone(),
                    owner.clone(),
                    ttl_ms,
                    intent,
                    token,
                )
                .await
            {
                Ok((acquired, lease)) => {
                    let elapsed = start.elapsed().as_millis() as u64;
                    let is_ok = if action == "status" { true } else { acquired };
                    let err_msg = if is_ok {
                        None
                    } else if let Some(ref holder) = lease {
                        Some(format!(
                            "lock on '{resource}' is held by '{}' (fencing_token={}, expires_at_ms={})",
                            holder.owner, holder.fencing_token, holder.expires_at_ms
                        ))
                    } else {
                        Some(format!("lock {action} failed for resource '{resource}'"))
                    };
                    let err_cat = if is_ok {
                        None
                    } else {
                        Some(ErrorCategory::Conflict)
                    };
                    RunReport {
                        ok: is_ok,
                        operation: format!("lock_{action}"),
                        error: err_msg.clone(),
                        error_category: err_cat,
                        summary: RunSummary {
                            total: 1,
                            succeeded: usize::from(is_ok),
                            failed: usize::from(!is_ok),
                            duration_ms: elapsed,
                            read_only,
                            dry_run,
                        },
                        results: vec![OperationResult {
                            operation: format!("lock_{action}"),
                            key: Some(resource),
                            version: lease.as_ref().map(|l| l.fencing_token),
                            lease,
                            found: Some(acquired),
                            ok: is_ok,
                            dry_run,
                            duration_ms: elapsed,
                            error: err_msg,
                            error_category: err_cat,
                            ..Default::default()
                        }],
                    }
                }
                Err(e) => error_report(
                    &format!("lock_{action}"),
                    Some(resource),
                    e,
                    start,
                    read_only,
                    dry_run,
                ),
            }
        }
        "scan" | "list" => {
            let prefix = payload.prefix.clone();
            let limit = payload.limit;
            match client.scan(prefix.clone(), limit).await {
                Ok((entries, has_more)) => {
                    let elapsed = start.elapsed().as_millis() as u64;
                    RunReport {
                        ok: true,
                        operation: "scan".to_string(),
                        error: None,
                        error_category: None,
                        summary: RunSummary {
                            total: 1,
                            succeeded: 1,
                            failed: 0,
                            duration_ms: elapsed,
                            read_only,
                            dry_run,
                        },
                        results: vec![OperationResult {
                            operation: "scan".to_string(),
                            key: prefix,
                            entries: Some(entries),
                            has_more: Some(has_more),
                            ok: true,
                            dry_run,
                            duration_ms: elapsed,
                            ..Default::default()
                        }],
                    }
                }
                Err(e) => {
                    error_report("scan", payload.prefix.clone(), e, start, read_only, dry_run)
                }
            }
        }
        "init" => match client.init().await {
            Ok(()) => {
                let elapsed = start.elapsed().as_millis() as u64;
                RunReport {
                    ok: true,
                    operation: "init".to_string(),
                    error: None,
                    error_category: None,
                    summary: RunSummary {
                        total: 1,
                        succeeded: 1,
                        failed: 0,
                        duration_ms: elapsed,
                        read_only,
                        dry_run,
                    },
                    results: vec![OperationResult {
                        operation: "init".to_string(),
                        ok: true,
                        dry_run,
                        duration_ms: elapsed,
                        ..Default::default()
                    }],
                }
            }
            Err(e) => error_report("init", None, e, start, read_only, dry_run),
        },
        "add_learner" | "add-learner" => {
            let node_id = payload.node_id.unwrap_or(0);
            let addr = payload.addr.clone().unwrap_or_default();
            match client.add_learner(node_id, addr.clone()).await {
                Ok(()) => {
                    let elapsed = start.elapsed().as_millis() as u64;
                    RunReport {
                        ok: true,
                        operation: "add_learner".to_string(),
                        error: None,
                        error_category: None,
                        summary: RunSummary {
                            total: 1,
                            succeeded: 1,
                            failed: 0,
                            duration_ms: elapsed,
                            read_only,
                            dry_run,
                        },
                        results: vec![OperationResult {
                            operation: "add_learner".to_string(),
                            node: Some(format!("{node_id}@{addr}")),
                            ok: true,
                            dry_run,
                            duration_ms: elapsed,
                            ..Default::default()
                        }],
                    }
                }
                Err(e) => error_report("add_learner", None, e, start, read_only, dry_run),
            }
        }
        "change_membership" | "change-membership" => {
            let members = payload.members.clone().unwrap_or_default();
            match client.change_membership(members).await {
                Ok(()) => {
                    let elapsed = start.elapsed().as_millis() as u64;
                    RunReport {
                        ok: true,
                        operation: "change_membership".to_string(),
                        error: None,
                        error_category: None,
                        summary: RunSummary {
                            total: 1,
                            succeeded: 1,
                            failed: 0,
                            duration_ms: elapsed,
                            read_only,
                            dry_run,
                        },
                        results: vec![OperationResult {
                            operation: "change_membership".to_string(),
                            ok: true,
                            dry_run,
                            duration_ms: elapsed,
                            ..Default::default()
                        }],
                    }
                }
                Err(e) => error_report("change_membership", None, e, start, read_only, dry_run),
            }
        }
        "status" | "cluster" | "inventory" => {
            collect_cluster_status(&client, &endpoints, config, start, read_only, dry_run).await
        }
        _ => unreachable!(),
    }
}

async fn collect_cluster_status(
    client: &FerriumClient,
    endpoints: &[String],
    config: &FerriumConfig,
    start: Instant,
    read_only: bool,
    dry_run: bool,
) -> RunReport {
    let mut results = Vec::with_capacity(endpoints.len());
    let mut succeeded = 0usize;
    let mut failed = 0usize;

    for ep in endpoints {
        let node_start = Instant::now();
        match client.node_metrics(ep).await {
            Ok(metrics) => {
                succeeded += 1;
                results.push(OperationResult {
                    operation: "status".to_string(),
                    node: Some(ep.clone()),
                    metrics: Some(metrics),
                    ok: true,
                    dry_run,
                    duration_ms: node_start.elapsed().as_millis() as u64,
                    ..Default::default()
                });
            }
            Err(e) => {
                failed += 1;
                let cat = categorize_error(&e);
                results.push(OperationResult {
                    operation: "status".to_string(),
                    node: Some(ep.clone()),
                    metrics: Some(json!({
                        "cluster_name": config.cluster.name,
                        "configured_node_id": config.node.id,
                        "http_addr": config.node.http_addr,
                        "grpc_addr": config.node.grpc_addr,
                        "tls_enabled": config.security.enable_tls,
                    })),
                    ok: false,
                    dry_run,
                    duration_ms: node_start.elapsed().as_millis() as u64,
                    error: Some(e.to_string()),
                    error_category: Some(cat),
                    ..Default::default()
                });
            }
        }
    }

    let elapsed = start.elapsed().as_millis() as u64;
    let ok = succeeded > 0;
    let first_err = results.iter().find_map(|r| r.error.clone());
    let first_cat = results.iter().find_map(|r| r.error_category);

    RunReport {
        ok,
        operation: "status".to_string(),
        error: if ok { None } else { first_err },
        error_category: if ok { None } else { first_cat },
        summary: RunSummary {
            total: results.len(),
            succeeded,
            failed,
            duration_ms: elapsed,
            read_only,
            dry_run,
        },
        results,
    }
}

fn error_report(
    operation: &str,
    key: Option<String>,
    err: FerriumError,
    start: Instant,
    read_only: bool,
    dry_run: bool,
) -> RunReport {
    let elapsed = start.elapsed().as_millis() as u64;
    let cat = categorize_error(&err);
    let msg = err.to_string();
    RunReport {
        ok: false,
        operation: operation.to_string(),
        error: Some(msg.clone()),
        error_category: Some(cat),
        summary: RunSummary {
            total: 1,
            succeeded: 0,
            failed: 1,
            duration_ms: elapsed,
            read_only,
            dry_run,
        },
        results: vec![OperationResult {
            operation: operation.to_string(),
            key,
            ok: false,
            dry_run,
            duration_ms: elapsed,
            error: Some(msg),
            error_category: Some(cat),
            ..Default::default()
        }],
    }
}

/// Build the machine-readable JSON schema for `ferrium schema`
pub fn build_schema_doc() -> Value {
    json!({
        "name": "ferrium",
        "version": env!("CARGO_PKG_VERSION"),
        "description": "Agent-native distributed key-value storage system built with Raft consensus (openraft), RocksDB persistence, HTTP/gRPC dual APIs, safety guardrails, and built-in MCP server.",
        "subcommands": [
            {"name": "serve", "description": "Start a Ferrium Raft consensus + KV storage node (HTTP + gRPC)"},
            {"name": "get", "description": "Read a linearizable value by key from the Ferrium cluster"},
            {"name": "put", "description": "Write a key-value pair through Raft consensus"},
            {"name": "cas", "description": "Atomic Compare-And-Swap on a key (--expected-version, --expected-value, --if-not-exists)"},
            {"name": "delete", "description": "Delete a key through Raft consensus"},
            {"name": "scan", "description": "List/scan keys and values with optional prefix and limit"},
            {"name": "lock", "description": "Acquire, release, or inspect distributed TTL leases with Raft fencing tokens"},
            {"name": "status", "description": "Output Raft cluster nodes, leader, term, commit index, and health"},
            {"name": "cluster", "description": "Manage Raft cluster lifecycle (init, add-learner, change-membership, status)"},
            {"name": "mcp", "description": "Start the built-in Model Context Protocol (MCP) server over stdio (or register via --install)"},
            {"name": "schema", "description": "Print machine-readable JSON schema for CLI flags, --input-json, output envelope, and MCP tools"}
        ],
        "global_flags": {
            "--endpoints": "Comma-separated Ferrium HTTP endpoints (default: 127.0.0.1:8001 or loaded from ferrium.toml)",
            "--config": "Path to ferrium.toml configuration file",
            "--output": "Output format: text, json, or jsonl (default: text)",
            "--input-json": "Structured JSON payload overriding CLI operation parameters",
            "--read-only": "Block mutating KV and cluster operations (put, delete, init, add-learner, change-membership)",
            "--dry-run": "Validate requests, safety policy, and endpoints without mutating state"
        },
        "input_json_schema": {
            "type": "object",
            "properties": {
                "operation": {"type": "string", "enum": ["get", "put", "delete", "scan", "status", "init", "add_learner", "change_membership"]},
                "endpoints": {"type": "array", "items": {"type": "string"}, "description": "Target Ferrium node HTTP addresses"},
                "key": {"type": "string", "description": "Key for get, put, or delete"},
                "value": {"type": "string", "description": "Value for put"},
                "prefix": {"type": "string", "description": "Optional key prefix filter for scan"},
                "limit": {"type": "integer", "description": "Maximum number of entries to return for scan"},
                "node_id": {"type": "integer", "description": "Target Raft node ID for add_learner"},
                "addr": {"type": "string", "description": "Target Raft node HTTP address for add_learner"},
                "members": {"type": "array", "items": {"type": "integer"}, "description": "Voting member IDs for change_membership"},
                "read_only": {"type": "boolean", "default": false, "description": "Enforce read-only guardrail"},
                "dry_run": {"type": "boolean", "default": false, "description": "Validate without mutating state"}
            }
        },
        "output_json_schema": {
            "type": "object",
            "properties": {
                "ok": {"type": "boolean"},
                "operation": {"type": "string"},
                "error": {"type": "string"},
                "error_category": {
                    "type": "string",
                    "enum": [
                        "validation_error",
                        "policy_blocked",
                        "conflict",
                        "not_leader",
                        "timeout",
                        "connection_refused",
                        "raft_error",
                        "internal_error"
                    ]
                },
                "summary": {
                    "type": "object",
                    "properties": {
                        "total": {"type": "integer"},
                        "succeeded": {"type": "integer"},
                        "failed": {"type": "integer"},
                        "duration_ms": {"type": "integer"},
                        "read_only": {"type": "boolean"},
                        "dry_run": {"type": "boolean"}
                    }
                },
                "results": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "operation": {"type": "string"},
                            "node": {"type": "string"},
                            "key": {"type": "string"},
                            "value": {"type": "string"},
                            "found": {"type": "boolean"},
                            "entries": {"type": "object"},
                            "has_more": {"type": "boolean"},
                            "metrics": {"type": "object"},
                            "ok": {"type": "boolean"},
                            "dry_run": {"type": "boolean"},
                            "duration_ms": {"type": "integer"},
                            "error": {"type": "string"},
                            "error_category": {"type": "string"}
                        }
                    }
                }
            }
        },
        "mcp_tools": crate::mcp::tool_definitions()
    })
}

/// Render a `RunReport` in the requested `OutputFormat`
pub fn print_report(report: &RunReport, format: OutputFormat) {
    match format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(report).unwrap_or_else(|_| "{}".to_string())
            );
        }
        OutputFormat::Jsonl => {
            for res in &report.results {
                if let Ok(line) = serde_json::to_string(res) {
                    println!("{line}");
                }
            }
        }
        OutputFormat::Text => {
            if !report.ok {
                eprintln!(
                    "✗ {} failed ({:?}): {}",
                    report.operation,
                    report
                        .error_category
                        .unwrap_or(ErrorCategory::InternalError),
                    report.error.as_deref().unwrap_or("unknown error")
                );
                return;
            }
            for res in &report.results {
                if res.dry_run {
                    println!(
                        "✓ [dry-run] {} validated (key={:?}, node={:?})",
                        res.operation, res.key, res.node
                    );
                    continue;
                }
                match res.operation.as_str() {
                    "get" => {
                        if let Some(ref val) = res.value {
                            println!("{val}");
                        } else {
                            eprintln!("(nil)");
                        }
                    }
                    "put" => {
                        println!("OK ({})", res.key.as_deref().unwrap_or(""));
                    }
                    "delete" => {
                        println!("DELETED ({})", res.key.as_deref().unwrap_or(""));
                    }
                    "cas" => {
                        println!(
                            "SWAPPED ({}, version={})",
                            res.key.as_deref().unwrap_or(""),
                            res.version.unwrap_or(0)
                        );
                    }
                    "lock_acquire" | "lock_release" | "lock_status" => {
                        if let Some(ref lease) = res.lease {
                            println!(
                                "✓ {} resource={} owner={} fencing_token={} expires_at_ms={}",
                                res.operation,
                                lease.resource,
                                lease.owner,
                                lease.fencing_token,
                                lease.expires_at_ms
                            );
                        } else {
                            println!(
                                "✓ {} resource={} (unlocked)",
                                res.operation,
                                res.key.as_deref().unwrap_or("")
                            );
                        }
                    }
                    "scan" => {
                        if let Some(ref entries) = res.entries {
                            for (k, v) in entries {
                                println!("{k}\t{v}");
                            }
                        }
                    }
                    "status" => {
                        let node = res.node.as_deref().unwrap_or("unknown");
                        if res.ok {
                            println!(
                                "✓ Node {node}: {}",
                                serde_json::to_string(&res.metrics).unwrap_or_default()
                            );
                        } else {
                            println!(
                                "✗ Node {node}: {}",
                                res.error.as_deref().unwrap_or("unreachable")
                            );
                        }
                    }
                    other => {
                        println!("✓ {other} completed in {}ms", res.duration_ms);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_output_format_parsing() {
        assert_eq!("json".parse::<OutputFormat>().unwrap(), OutputFormat::Json);
        assert_eq!(
            "jsonl".parse::<OutputFormat>().unwrap(),
            OutputFormat::Jsonl
        );
        assert_eq!("text".parse::<OutputFormat>().unwrap(), OutputFormat::Text);
        assert!("xml".parse::<OutputFormat>().is_err());
    }

    #[tokio::test]
    async fn test_read_only_blocks_mutations() {
        let cfg = FerriumConfig::default();
        let payload = InputPayload {
            key: Some("k1".to_string()),
            value: Some("v1".to_string()),
            ..Default::default()
        };
        let report = execute_operation(
            "put",
            vec!["127.0.0.1:8001".to_string()],
            &cfg,
            &payload,
            true,
            false,
        )
        .await;
        assert!(!report.ok);
        assert_eq!(report.error_category, Some(ErrorCategory::PolicyBlocked));
        assert!(report.summary.read_only);
    }

    #[tokio::test]
    async fn test_dry_run_validates_without_network() {
        let cfg = FerriumConfig::default();
        let payload = InputPayload {
            key: Some("k1".to_string()),
            value: Some("v1".to_string()),
            ..Default::default()
        };
        let report = execute_operation(
            "put",
            vec!["127.0.0.1:8001".to_string()],
            &cfg,
            &payload,
            false,
            true,
        )
        .await;
        assert!(report.ok);
        assert!(report.summary.dry_run);
        assert_eq!(report.results.len(), 1);
        assert!(report.results[0].dry_run);
    }

    #[tokio::test]
    async fn test_validation_error_on_missing_key() {
        let cfg = FerriumConfig::default();
        let payload = InputPayload::default();
        let report = execute_operation(
            "get",
            vec!["127.0.0.1:8001".to_string()],
            &cfg,
            &payload,
            false,
            false,
        )
        .await;
        assert!(!report.ok);
        assert_eq!(report.error_category, Some(ErrorCategory::ValidationError));
    }
}
