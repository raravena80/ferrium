<div align="center">
<img src="assets/mascot.png" alt="Ferri — The Ferrium Mascot" width="240"/>

<br/>

<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
<source media="(prefers-color-scheme: light)" srcset="docs/assets/logo.svg">
<img src="docs/assets/logo.svg" alt="Ferrium Logo" width="320"/>
</picture>

<br/>

<strong>Agent-Native Distributed KV Storage, Atomic CAS &amp; TTL Lock Manager with Raft Consensus</strong>

<br/><br/>

[![CI](https://github.com/raravena80/ferrium/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/raravena80/ferrium/actions/workflows/ci.yml) [![Crates.io](https://img.shields.io/crates/v/ferrium.svg)](https://crates.io/crates/ferrium) [![Rust](https://img.shields.io/badge/rust-2021-orange.svg?logo=rust)](https://github.com/raravena80/ferrium/blob/main/Cargo.toml) [![Release](https://img.shields.io/github/v/tag/raravena80/ferrium?label=release)](https://github.com/raravena80/ferrium/tags) [![Clippy](https://img.shields.io/badge/clippy-passing-brightgreen)](https://github.com/raravena80/ferrium/actions/workflows/ci.yml) [![MCP](https://img.shields.io/badge/MCP-stdio-blueviolet)](https://modelcontextprotocol.io) [![Apache Licensed](https://img.shields.io/badge/license-Apache2.0-blue.svg)](https://raw.githubusercontent.com/raravena80/ferrium/main/LICENSE)

</div>

`ferrium` is an **agent-native distributed key-value storage and atomic coordination system** built in Rust using the [openraft](https://github.com/databendlabs/openraft) consensus library and **RocksDB**. It provides strong linearizable consistency similar to `etcd` or `Consul`, atomic Compare-And-Swap (`ferrium cas`), distributed TTL leases with fencing tokens (`ferrium lock`), dual-protocol APIs (HTTP REST + gRPC), safety guardrails (`--read-only`, `--dry-run`), and a built-in **Model Context Protocol (MCP)** server over `stdio`.

> **Meet Ferri, the Iron-Clad Raft Lock-Keeper!** Why is a mechanic ferret wearing an `Fe` medallion and holding a golden key and cyan padlock on a wooden raft? Read the full story in **[MASCOT.md](MASCOT.md)**.

<p align="center">
  <img src="assets/demo.svg" alt="ferrium animated terminal demo" width="860">
</p>

## Features

### Agent-First CLI, Atomic Coordination &amp; Safety Guardrails
- **Atomic Compare-And-Swap (`ferrium cas` &amp; `ferrium_cas`)**: Optimistic concurrency control backed by monotonic Raft log versions (`--expected-version`, `--expected-value`, `--if-not-exists`). Returns `error_category: "conflict"` with `current_version` and `current_value` when preconditions fail.
- **Distributed TTL Leases &amp; Fencing Tokens (`ferrium lock` &amp; `ferrium_lock` / `ferrium_unlock`)**: Acquire exclusive resource leases (`ferrium lock acquire group:prod-web --owner agent-1 --ttl-ms 60000 --intent "rolling restart"`) that issue monotonically increasing Raft `fencing_token`s and automatically expire if an agent crashes.
- **Structured Agent Output (`--output json | jsonl` / `-o json`)**: Returns a deterministic `RunReport` JSON envelope (`ok`, `operation`, `summary`, `results`) with actionable `error_category` enums (`validation_error`, `policy_blocked`, `conflict`, `not_leader`, `timeout`, `connection_refused`, `raft_error`).
- **Safety Guardrails (`--read-only`, `--dry-run`)**:
  - `--read-only`: Blocks mutating KV, CAS, lock, and Raft cluster operations (`put`, `cas`, `delete`, `lock`, `init`, `add-learner`, `change-membership`) with `error_category: "policy_blocked"`.
  - `--dry-run` (`-n`): Validates arguments, safety policy, and cluster endpoints without opening network connections or mutating state.
- **Self-Discovery Subcommands**:
  - `ferrium schema`: Outputs machine-readable JSON Schema of CLI flags, `--input-json` payload, `RunReport` output envelope, and MCP tools.
  - `ferrium status` / `ferrium inventory`: Outputs cluster nodes, Raft leader, current term, commit index, and node health as structured JSON.
- **Built-in MCP Server (`ferrium mcp`)**: Native JSON-RPC 2.0 MCP server over `stdio` exposing `ferrium_get`, `ferrium_put`, `ferrium_cas`, `ferrium_delete`, `ferrium_scan`, `ferrium_lock`, `ferrium_unlock`, and `ferrium_cluster_status`, with one-command registration via `ferrium mcp --install`.

### Core Distributed System
- **Raft Consensus Protocol**: Built on `openraft` for strong linearizable consistency and fault tolerance.
- **Persistent Storage**: RocksDB-backed log and state machine storage with automatic snapshots and log compaction.
- **Dynamic Membership**: Add learner nodes and promote voting members without cluster downtime.
- **Dual-Protocol APIs**: Human-friendly HTTP REST API (`/read`, `/write`, `/scan`, `/metrics`, `/health`) + high-performance binary gRPC API (`KvService`, `ManagementService`, `RaftService`).
- **Security**: Full TLS and mutual TLS (`mTLS`) support across HTTP, gRPC, and Raft peer-to-peer replication.

## Architecture

```mermaid
flowchart LR
    Actor["Human SRE / AI Agent"] --> CLI["ferrium CLI or MCP Server (stdio)"]
    CLI --> Guard["Safety Guardrails (--read-only / --dry-run)"]
    Guard --> API["Dual API Layer (HTTP REST :8001 / gRPC :9001)"]
    API --> Mgmt["Management & Linearizable Read Layer"]
    Mgmt --> Raft["OpenRaft Consensus Engine (Leader Election & Log Replication)"]
    Raft --> Storage["RocksDB Persistent Storage (CF_LOG + CF_STATE + Snapshots)"]
```

## Installation

```bash
# Homebrew (macOS & Linux)
brew install raravena80/tap/ferrium

# Cargo (Crates.io)
cargo install ferrium

# Build from Source
git clone https://github.com/raravena80/ferrium.git
cd ferrium
cargo build --release
```

## Usage

```text
Agent-native distributed KV storage system built with Raft consensus (openraft) and MCP server

Usage: ferrium [OPTIONS] [COMMAND]

Commands:
  serve    Start a Ferrium Raft consensus + KV storage node (HTTP + gRPC) [aliases: server]
  get      Read a linearizable value by key from the Ferrium cluster
  put      Write a key-value pair through Raft consensus [aliases: set]
  cas      Atomic Compare-And-Swap (CAS) on a key through Raft consensus
  delete   Delete a key through Raft consensus [aliases: del]
  scan     Scan/list keys and values with optional prefix and limit [aliases: list]
  lock     Acquire, release, or inspect distributed TTL leases with Raft fencing tokens [aliases: lease]
  status   Output cluster nodes, Raft leader/term/commit index, and health [aliases: inventory]
  cluster  Manage Raft cluster membership and initialization
  mcp      Start the built-in Model Context Protocol (MCP) server over stdio (or register via --install)
  schema   Print machine-readable JSON schema of CLI flags, input/output contracts, and MCP tools
  help     Print this message or the help of the given subcommand(s)

Options:
  -c, --config <FILE>            Path to configuration file (ferrium.toml)
  -e, --endpoints <ENDPOINTS>    Comma-separated Ferrium HTTP endpoints (e.g. 127.0.0.1:8001,127.0.0.1:8002)
  -o, --output <OUTPUT>          Output format: text, json, or jsonl [default: text]
      --input-json <INPUT_JSON>  Structured JSON payload overriding operation parameters
      --read-only                Enforce read-only safety policy (blocks mutating KV and cluster operations)
  -n, --dry-run                  Validate requests, safety policy, and endpoints without mutating state
  -h, --help                     Print help
  -V, --version                  Print version
```

## Quick Start

### 1. Start a Single-Node Cluster

```bash
# Generate a default configuration file
ferrium serve --generate-config ferrium.toml

# Start the Ferrium node (or use `ferrium-server --config examples/configs/single-node.toml`)
ferrium serve --config examples/configs/single-node.toml

# Initialize single-node Raft consensus
ferrium cluster init --endpoints 127.0.0.1:8001 --output json
```

### 2. Perform Key-Value &amp; Cluster Operations

```bash
# Write a key-value pair with structured JSON output
ferrium put service/web/version "1.26.2" --endpoints 127.0.0.1:8001 -o json

# Atomic Compare-And-Swap (CAS) conditioned on Raft log version
ferrium cas service/web/version "1.27.0" --expected-version 2 --endpoints 127.0.0.1:8001 -o json

# Acquire a distributed TTL lease with a monotonic Raft fencing token
ferrium lock acquire group:prod-web --owner agent-1 --ttl-ms 60000 --intent "rolling restart" -o json

# Read a key with linearizable consistency
ferrium get service/web/version --endpoints 127.0.0.1:8001 -o json

# Scan keys by prefix
ferrium scan --prefix service/ --limit 20 --endpoints 127.0.0.1:8001 -o json

# Inspect Raft cluster status & metrics
ferrium status --endpoints 127.0.0.1:8001 -o json

# Validate read-only guardrail (returns error_category: "policy_blocked")
ferrium delete service/web/version --read-only -o json
```

### 3. Pass Structured JSON Input (`--input-json`)

```bash
ferrium --output json --input-json '{
  "operation": "put",
  "endpoints": ["127.0.0.1:8001"],
  "key": "config/prod/database",
  "value": "{\"host\":\"db-01.internal\",\"port\":5432}",
  "read_only": false,
  "dry_run": true
}'
```

## AI Agent Integration (MCP)

Auto-register `ferrium` in Claude Code (`~/.claude.json`), Cursor (`~/.cursor/mcp.json`), and Antigravity (`~/.gemini/antigravity/mcp_config.json`) with a single command:

```bash
$ ferrium mcp --install --read-only
```

Start the MCP server directly over `stdio`:

```bash
$ ferrium mcp --read-only
```

Exposed MCP tools:
- `ferrium_get`: Read a linearizable value by key from the Ferrium Raft cluster.
- `ferrium_put`: Write a key-value pair via Raft consensus (blocked when `--read-only` is active).
- `ferrium_delete`: Delete a key via Raft consensus (blocked when `--read-only` is active).
- `ferrium_scan`: Scan/list keys and values with optional `prefix` and `limit`.
- `ferrium_cluster_status`: Inspect Raft cluster nodes, leader, term, commit index, and node health.

See [SKILL.md](SKILL.md) for complete agent usage guidelines and [CONFIG.md](CONFIG.md) for full TOML configuration documentation.

## HTTP REST &amp; gRPC API Reference

### HTTP REST Endpoints

```bash
# Write (Set or Delete)
curl -X POST -H "Content-Type: application/json" \
  -d '{"Set":{"key":"mykey","value":"myvalue"}}' \
  http://127.0.0.1:8001/write

# Linearizable Read
curl -X POST -H "Content-Type: application/json" \
  -d '{"key":"mykey"}' \
  http://127.0.0.1:8001/read

# Prefix Scan
curl -X POST -H "Content-Type: application/json" \
  -d '{"prefix":"my","limit":50}' \
  http://127.0.0.1:8001/scan

# Cluster Health, Metrics & Leader
curl http://127.0.0.1:8001/health
curl http://127.0.0.1:8001/metrics
curl http://127.0.0.1:8001/leader
```

### gRPC Services (`proto/`)
- **`ferrium.kv.KvService`**: `Set`, `Get`, `Delete`, `BatchSet`, `ListKeys`, `Exists`
- **`ferrium.management.ManagementService`**: `Initialize`, `AddLearner`, `ChangeMembership`, `GetMetrics`, `HealthCheck`, `GetLeader`
- **`ferrium.raft.RaftService`**: `AppendEntries`, `Vote`, `InstallSnapshot`

## Part of the Agent-Native Infrastructure Toolkit

| Tool | Description | Install |
| :--- | :--- | :--- |
| **[`ferrium`](https://github.com/raravena80/ferrium)** | Distributed key-value storage system built with Raft consensus (`openraft`), RocksDB persistence, safety guardrails, and MCP server | `brew install raravena80/tap/ferrium` |
| **[`sshrunner`](https://github.com/raravena80/sshrunner)** | Parallel SSH command, script, and file runner with fleet drift diffing (`--diff`), ProxyJump bastion support, canary rollouts, and MCP server | `brew install raravena80/tap/sshrunner` |
| **[`ya`](https://github.com/raravena80/ya)** | Parallel SSH command runner and recursive SCP file/directory copier (`ya scp -r`) with glob filtering, drift diffing, and MCP server | `brew install raravena80/tap/ya` |
| **[`awsvm`](https://github.com/raravena80/awsvm)** | AWS configuration &amp; environment manager with `.awsvm` local overrides, safety guardrails, and MCP server | `brew install raravena80/tap/awsvm` |
| **[`gotestsshd`](https://github.com/raravena80/gotestsshd)** | Lightweight embeddable SSH and SCP server in Go with fault injection for integration testing | `go get github.com/raravena80/gotestsshd` |

## License

Licensed under the [Apache-2.0](LICENSE) license.
