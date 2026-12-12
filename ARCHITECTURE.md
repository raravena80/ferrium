# Ferrium Architecture &amp; API Reference

`ferrium` combines an **OpenRaft** consensus engine and **RocksDB** persistent storage with an agent-first CLI, atomic coordination primitives (Compare-And-Swap and TTL Leases), dual HTTP/gRPC APIs, and a built-in Model Context Protocol (`stdio` MCP) server.

---

## System Architecture

```mermaid
flowchart LR
    Actor["Human SRE / AI Agent"] --> CLI["ferrium CLI or MCP Server (stdio)"]
    CLI --> Guard["Safety Guardrails (--read-only / --dry-run)"]
    Guard --> API["Dual API Layer (HTTP REST :8001 / gRPC :9001)"]
    API --> Mgmt["Management & Linearizable Read Layer"]
    Mgmt --> Raft["OpenRaft Consensus Engine (Leader Election & Log Replication)"]
    Raft --> Storage["RocksDB Persistent Storage (CF_LOG + CF_STATE + Snapshots)"]
```

---

## Core Capabilities

### 1. Atomic Coordination &amp; Optimistic Concurrency
- **Compare-And-Swap (`ferrium cas` / `ferrium_cas`)**:
  - Every key in the Raft state machine tracks a monotonically increasing `version` equal to the Raft `log_id.index` that last wrote it.
  - Supports `--expected-version <u64>`, `--expected-value <string>`, and `--if-not-exists`.
  - Returns `error_category: "conflict"` along with `current_version` and `current_value` when preconditions fail.
- **Distributed TTL Leases &amp; Fencing Tokens (`ferrium lock` / `ferrium_lock` / `ferrium_unlock`)**:
  - Acquire exclusive locks on arbitrary resources (`group:prod-web`, `deploy:api`) with `--owner`, `--ttl-ms`, and `--intent`.
  - Issues a monotonically increasing Raft `fencing_token` on every acquisition.
  - Automatically evicts expired leases (`now_ms >= expires_at_ms`) inside the deterministic Raft state machine so crashed agents never cause permanent deadlocks.

### 2. Agent Guardrails &amp; Deterministic Contracts
- **Structured Output (`--output json | jsonl`)**: Every CLI command and MCP tool returns a deterministic `RunReport` JSON envelope (`ok`, `operation`, `summary`, `results`, `error_category`).
- **Safety Policies**:
  - `--read-only`: Blocks mutating operations (`put`, `cas`, `delete`, `lock`, `init`, `add-learner`, `change-membership`) with `error_category: "policy_blocked"`.
  - `--dry-run` (`-n`): Validates arguments, safety policies, and cluster endpoints without mutating state.
- **Self-Discovery**:
  - `ferrium schema`: Emits full JSON Schema for CLI flags, `--input-json`, `RunReport`, and MCP tools.
  - `ferrium status` (`ferrium inventory`): Reports cluster nodes, Raft leader, term, commit index, and node health.

### 3. Consensus &amp; Storage Engine
- **Raft Consensus (`openraft`)**: Leader election, log replication, linearizable reads (`ensure_linearizable`), and dynamic learner/voter membership changes.
- **RocksDB Persistence**: Dedicated column families for Raft logs (`CF_LOG`) and state machine metadata/snapshots (`CF_STATE`).
- **End-to-End Security**: Optional TLS and mutual TLS (`mTLS`) across HTTP REST, gRPC, and Raft peer-to-peer RPCs.

---

## HTTP REST &amp; gRPC API Reference

### HTTP REST Endpoints (Default `:8001`)

```bash
# Write (Set or Delete)
curl -X POST -H "Content-Type: application/json" \
  -d '{"Set":{"key":"mykey","value":"myvalue"}}' \
  http://127.0.0.1:8001/write

# Atomic Compare-And-Swap (CAS)
curl -X POST -H "Content-Type: application/json" \
  -d '{"key":"mykey","value":"newval","expected_version":2}' \
  http://127.0.0.1:8001/cas

# Distributed TTL Lease (acquire | release | status)
curl -X POST -H "Content-Type: application/json" \
  -d '{"action":"acquire","resource":"group:prod-web","owner":"agent-1","ttl_ms":60000,"intent":"rolling restart"}' \
  http://127.0.0.1:8001/lock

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

### gRPC Services (`proto/`, Default `:9001`)
- **`ferrium.kv.KvService`**: `Set`, `Get`, `Delete`, `BatchSet`, `ListKeys`, `Exists`
- **`ferrium.management.ManagementService`**: `Initialize`, `AddLearner`, `ChangeMembership`, `GetMetrics`, `HealthCheck`, `GetLeader`
- **`ferrium.raft.RaftService`**: `AppendEntries`, `Vote`, `InstallSnapshot`
