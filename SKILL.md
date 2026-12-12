---
name: ferrium
description: Interact with or manage a Ferrium distributed key-value store and Raft consensus cluster using structured JSON/JSONL output, safety guardrails (--read-only, --dry-run), self-discovery (ferrium schema, ferrium status), and a built-in MCP server over stdio.
---

# ferrium — Agent Usage Guide

`ferrium` is an agent-native distributed key-value storage system built in Rust using `openraft` and `RocksDB`, providing strong linearizable consistency, dual HTTP/gRPC APIs, safety guardrails (`--read-only`, `--dry-run`), and a built-in Model Context Protocol (MCP) server.

## 1. Quick Discovery

Before reading or mutating keys on a Ferrium cluster, inspect the CLI schema and cluster health:

```bash
# Inspect full JSON schema for CLI flags, --input-json payload, output envelope, and MCP tools
ferrium schema

# Inspect Raft cluster nodes, leader, term, commit index, and health as JSON
ferrium status --endpoints 127.0.0.1:8001 --output json
```

## 2. Recommended CLI Invocation for Agents

Always pass `--output json` (or `-o json`) so you receive a deterministic `RunReport` JSON envelope on `stdout` (`ok`, `operation`, `summary`, `results`, and `error_category`):

```bash
# Read a key with linearizable consistency
ferrium get service/web/version --endpoints 127.0.0.1:8001 --output json

# Scan keys by prefix
ferrium scan --prefix service/ --limit 50 --endpoints 127.0.0.1:8001 --output json

# Write a key-value pair through Raft consensus
ferrium put service/web/version "1.26.2" --endpoints 127.0.0.1:8001 --output json

# Delete a key
ferrium delete service/web/deprecated --endpoints 127.0.0.1:8001 --output json
```

### Passing Structured Input (`--input-json`)

To avoid shell quoting issues with complex keys or JSON values, pass `--input-json`:

```bash
ferrium --output json --input-json '{
  "operation": "put",
  "endpoints": ["127.0.0.1:8001"],
  "key": "config/prod/database",
  "value": "{\"host\":\"db-01.internal\",\"port\":5432}",
  "read_only": false,
  "dry_run": false
}'
```

## 3. Safety Guardrails

- `--read-only`: Blocks all mutating KV and Raft cluster operations (`put`, `delete`, `init`, `add-learner`, `change-membership`) and returns `error_category: "policy_blocked"`.
- `--dry-run` (`-n`): Validates arguments, `--read-only` policy, and target endpoints without opening network connections or mutating state.

## 4. Interpreting `error_category`

When `ok` is `false`, `error_category` provides a deterministic reason:
- `policy_blocked`: Operation was blocked by `--read-only` policy.
- `validation_error`: Missing or invalid parameters (e.g., empty key or malformed `--input-json`).
- `not_leader`: No Raft leader is currently elected or reachable.
- `connection_refused`: Target Ferrium node HTTP endpoint is unreachable.
- `timeout`: Request or leader election wait timed out.
- `raft_error`: Raft consensus error returned by the cluster.

## 5. Built-in MCP Server (`ferrium mcp`)

Auto-register `ferrium` in Claude Code (`~/.claude.json`), Cursor (`~/.cursor/mcp.json`), and Antigravity:

```bash
ferrium mcp --install --read-only
```

Or configure manually:

```json
{
  "mcpServers": {
    "ferrium": {
      "command": "ferrium",
      "args": ["mcp", "--read-only"]
    }
  }
}
```

Exposed MCP tools:
- `ferrium_get`: Read a linearizable value by key.
- `ferrium_put`: Write a key-value pair via Raft consensus (blocked in `--read-only` mode).
- `ferrium_cas`: Atomic Compare-And-Swap (`expected_version`, `expected_value`, `if_not_exists`).
- `ferrium_delete`: Delete a key via Raft consensus (blocked in `--read-only` mode).
- `ferrium_scan`: List/scan keys and values with optional `prefix` and `limit`.
- `ferrium_lock`: Acquire a distributed TTL lease/mutex lock on a resource with a monotonic Raft `fencing_token`.
- `ferrium_unlock`: Release a distributed TTL lease held by `owner`.
- `ferrium_cluster_status`: Inspect Raft cluster nodes, leader, term, commit index, and health.
