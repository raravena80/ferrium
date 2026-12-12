<div align="center">
<img src="assets/mascot.png" alt="Ferri — The Ferrium Mascot" width="240"/>

<br/>

<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
<source media="(prefers-color-scheme: light)" srcset="docs/assets/logo.svg">
<img src="docs/assets/logo.svg" alt="Ferrium Logo" width="320"/>
</picture>

<br/>

<strong>Agent-Native Distributed KV Store, Atomic CAS &amp; TTL Lock Manager in Rust</strong>

<br/><br/>

[![CI](https://github.com/raravena80/ferrium/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/raravena80/ferrium/actions/workflows/ci.yml) [![Crates.io](https://img.shields.io/crates/v/ferrium.svg)](https://crates.io/crates/ferrium) [![Rust](https://img.shields.io/badge/rust-2021-orange.svg?logo=rust)](https://github.com/raravena80/ferrium/blob/main/Cargo.toml) [![Release](https://img.shields.io/github/v/tag/raravena80/ferrium?label=release)](https://github.com/raravena80/ferrium/tags) [![Clippy](https://img.shields.io/badge/clippy-passing-brightgreen)](https://github.com/raravena80/ferrium/actions/workflows/ci.yml) [![MCP](https://img.shields.io/badge/MCP-stdio-blueviolet)](https://modelcontextprotocol.io) [![Apache Licensed](https://img.shields.io/badge/license-Apache2.0-blue.svg)](https://raw.githubusercontent.com/raravena80/ferrium/main/LICENSE)

<p>
  <a href="ARCHITECTURE.md">Architecture &amp; API</a> •
  <a href="CONFIG.md">Configuration</a> •
  <a href="SKILL.md">Agent Skill</a> •
  <a href="MASCOT.md">Meet Ferri</a>
</p>

</div>

`ferrium` is an **agent-native distributed key-value store and atomic coordination engine** built in Rust with [openraft](https://github.com/databendlabs/openraft) and **RocksDB**.

<p align="center">
  <img src="assets/demo.svg" alt="ferrium animated terminal demo" width="860">
</p>

## Highlights

- **Linearizable KV + Prefix Scan**: `get`, `put`, `delete`, and `scan` backed by Raft consensus and RocksDB snapshots.
- **Atomic CAS (`ferrium cas`)**: Conflict-free state updates with `--expected-version`, `--expected-value`, and `--if-not-exists`.
- **Distributed TTL Locks (`ferrium lock`)**: Ephemeral resource leases with monotonic Raft `fencing_token`s and automatic TTL expiry.
- **Agent Safety Guardrails**: Deterministic JSON/JSONL envelopes (`-o json`), `--read-only` (`policy_blocked`), `--dry-run`, and `ferrium schema`.
- **Built-in MCP Server (`ferrium mcp`)**: Zero-dependency `stdio` MCP server with one-command setup (`ferrium mcp --install`).

> Deep dive into the Raft engine, Mermaid architecture diagram, and HTTP/gRPC endpoints in **[ARCHITECTURE.md](ARCHITECTURE.md)**, or read the mascot lore in **[MASCOT.md](MASCOT.md)**.

## Installation

```bash
# Homebrew (macOS & Linux — precompiled binaries)
brew install raravena80/tap/ferrium

# Cargo (Crates.io)
cargo install ferrium
```

## Quick Start

```bash
# 1. Start a single-node Ferrium server and initialize Raft consensus
ferrium serve --config examples/configs/single-node.toml
ferrium cluster init --endpoints 127.0.0.1:8001 -o json

# 2. Write, read, and prefix-scan keys
ferrium put service/web/version "1.26.2" -o json
ferrium get service/web/version -o json
ferrium scan --prefix service/ --limit 20 -o json

# 3. Atomic Compare-And-Swap (CAS) & Distributed TTL Leases
ferrium cas service/web/version "1.27.0" --expected-version 2 -o json
ferrium lock acquire group:prod-web --owner agent-1 --ttl-ms 60000 --intent "rolling restart" -o json
ferrium lock release group:prod-web --owner agent-1 -o json

# 4. Enforce read-only safety guardrail
ferrium delete service/web/version --read-only -o json
```

## AI Agent Integration (MCP)

Register `ferrium` in Claude Code (`~/.claude.json`), Cursor (`~/.cursor/mcp.json`), and Antigravity:

```bash
ferrium mcp --install --read-only
```

Exposed MCP tools: `ferrium_get`, `ferrium_put`, `ferrium_cas`, `ferrium_delete`, `ferrium_scan`, `ferrium_lock`, `ferrium_unlock`, and `ferrium_cluster_status`. See **[SKILL.md](SKILL.md)** for agent usage patterns.

## License

Licensed under the [Apache-2.0](LICENSE) license.
