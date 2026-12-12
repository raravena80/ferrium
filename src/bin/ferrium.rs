use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use ferrium::{
    agent::{
        build_schema_doc, execute_operation, print_report, resolve_endpoints, InputPayload,
        OutputFormat, RunReport,
    },
    config::NodeId,
    mcp::{install_mcp_config, McpServer},
    server::{run_server, ServerOptions},
};

#[derive(Parser, Debug)]
#[command(name = "ferrium")]
#[command(
    about = "Agent-native distributed KV storage system built with Raft consensus (openraft) and MCP server"
)]
#[command(version)]
pub struct Cli {
    /// Path to configuration file (ferrium.toml)
    #[arg(short, long, global = true, value_name = "FILE")]
    pub config: Option<PathBuf>,

    /// Comma-separated Ferrium HTTP endpoints (e.g. 127.0.0.1:8001,127.0.0.1:8002)
    #[arg(short, long, global = true, value_delimiter = ',')]
    pub endpoints: Vec<String>,

    /// Output format: text, json, or jsonl
    #[arg(short, long, global = true, default_value = "text")]
    pub output: OutputFormat,

    /// Structured JSON payload overriding operation parameters
    #[arg(long, global = true)]
    pub input_json: Option<String>,

    /// Enforce read-only safety policy (blocks mutating KV and cluster operations)
    #[arg(long, global = true)]
    pub read_only: bool,

    /// Validate requests, safety policy, and endpoints without mutating state
    #[arg(short = 'n', long, global = true)]
    pub dry_run: bool,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Start a Ferrium Raft consensus + KV storage node (HTTP + gRPC)
    #[command(visible_alias = "server")]
    Serve {
        /// Node ID (overrides config file)
        #[arg(long)]
        id: Option<NodeId>,

        /// HTTP API bind address (overrides config file)
        #[arg(long)]
        http_addr: Option<String>,

        /// gRPC API bind address (overrides config file)
        #[arg(long)]
        grpc_addr: Option<String>,

        /// Data directory (overrides config file)
        #[arg(long)]
        data_dir: Option<PathBuf>,

        /// Log level (overrides config file)
        #[arg(long)]
        log_level: Option<String>,

        /// Generate default configuration file and exit
        #[arg(long)]
        generate_config: Option<PathBuf>,

        /// Validate configuration file and exit
        #[arg(long)]
        validate_config: bool,

        /// List default configuration file locations
        #[arg(long)]
        list_config_paths: bool,
    },

    /// Read a linearizable value by key from the Ferrium cluster
    Get {
        /// Key to read
        key: Option<String>,
    },

    /// Write a key-value pair through Raft consensus
    #[command(visible_alias = "set")]
    Put {
        /// Key to write
        key: Option<String>,
        /// Value to store
        value: Option<String>,
    },

    /// Atomic Compare-And-Swap (CAS) on a key through Raft consensus
    Cas {
        /// Key to conditionally write
        key: Option<String>,
        /// New value to store if preconditions pass
        value: Option<String>,
        /// Expected Raft log version of the key
        #[arg(long)]
        expected_version: Option<u64>,
        /// Expected current value of the key
        #[arg(long)]
        expected_value: Option<String>,
        /// Only set if the key does not exist yet
        #[arg(long)]
        if_not_exists: bool,
    },

    /// Delete a key through Raft consensus
    #[command(visible_alias = "del")]
    Delete {
        /// Key to delete
        key: Option<String>,
    },

    /// Scan/list keys and values with optional prefix and limit
    #[command(visible_alias = "list")]
    Scan {
        /// Optional key prefix filter
        #[arg(short, long)]
        prefix: Option<String>,
        /// Maximum number of entries to return
        #[arg(short, long)]
        limit: Option<usize>,
    },

    /// Acquire, release, or inspect distributed TTL leases with Raft fencing tokens
    #[command(visible_alias = "lease")]
    Lock {
        #[command(subcommand)]
        action: LockAction,
    },

    /// Output cluster nodes, Raft leader/term/commit index, and health
    #[command(visible_alias = "inventory")]
    Status,

    /// Manage Raft cluster membership and initialization
    Cluster {
        #[command(subcommand)]
        action: Option<ClusterAction>,
    },

    /// Start the built-in Model Context Protocol (MCP) server over stdio (or register via --install)
    Mcp {
        /// Auto-register ferrium MCP server in Claude Code, Cursor, and Antigravity
        #[arg(long)]
        install: bool,
    },

    /// Print machine-readable JSON schema of CLI flags, input/output contracts, and MCP tools
    Schema,
}

#[derive(Subcommand, Debug)]
pub enum LockAction {
    /// Acquire a distributed TTL lease on a resource
    Acquire {
        /// Resource identifier (e.g. group:prod-web or deploy:api)
        resource: Option<String>,
        /// Agent or session identifier acquiring the lock
        #[arg(long, default_value = "ferrium-agent")]
        owner: String,
        /// Lease TTL in milliseconds
        #[arg(long, default_value_t = 60_000)]
        ttl_ms: u64,
        /// Reason / intent for holding the lock
        #[arg(long)]
        intent: Option<String>,
    },
    /// Release a distributed TTL lease held by owner
    #[command(visible_alias = "unlock")]
    Release {
        /// Resource identifier
        resource: Option<String>,
        /// Agent or session identifier releasing the lock
        #[arg(long, default_value = "ferrium-agent")]
        owner: String,
        /// Optional fencing token to verify before release
        #[arg(long)]
        fencing_token: Option<u64>,
    },
    /// Inspect current lease holder and fencing token for a resource
    Status {
        /// Resource identifier
        resource: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum ClusterAction {
    /// Output cluster nodes, Raft leader/term/commit index, and health
    Status,
    /// Initialize a single-node Raft cluster
    Init,
    /// Add a learner node to the Raft cluster
    AddLearner {
        /// Learner node ID
        #[arg(long)]
        node_id: Option<NodeId>,
        /// Learner HTTP address (e.g. 127.0.0.1:8002)
        #[arg(long)]
        addr: Option<String>,
    },
    /// Change voting cluster membership
    ChangeMembership {
        /// Comma-separated voting member node IDs (e.g. 1,2,3)
        #[arg(long, value_delimiter = ',')]
        members: Vec<NodeId>,
    },
}

#[actix_web::main]
async fn main() -> ExitCode {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let cli = Cli::parse();

    // Parse optional --input-json payload first
    let mut payload: InputPayload = if let Some(ref raw) = cli.input_json {
        match serde_json::from_str(raw) {
            Ok(p) => p,
            Err(e) => {
                let rep = RunReport::validation_err(
                    "input_json",
                    format!("invalid --input-json payload: {e}"),
                    cli.read_only,
                    cli.dry_run,
                );
                print_report(&rep, cli.output);
                return ExitCode::from(1);
            }
        }
    } else {
        InputPayload::default()
    };

    let effective_ro = cli.read_only || payload.read_only.unwrap_or(false);
    let effective_dry = cli.dry_run || payload.dry_run.unwrap_or(false);

    match cli.command {
        Some(Commands::Schema) => {
            let doc = build_schema_doc();
            println!(
                "{}",
                serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".to_string())
            );
            ExitCode::SUCCESS
        }

        Some(Commands::Mcp { install }) => {
            if install {
                match install_mcp_config("ferrium", effective_ro) {
                    Ok(updated) => {
                        let paths: Vec<String> =
                            updated.iter().map(|p| p.display().to_string()).collect();
                        println!("✓ Registered ferrium MCP server in: {}", paths.join(", "));
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("✗ Failed to install MCP config: {e}");
                        ExitCode::from(1)
                    }
                }
            } else {
                let server = McpServer::new(cli.endpoints, cli.config, effective_ro);
                let stdin = std::io::stdin();
                let stdout = std::io::stdout();
                match server.serve(stdin.lock(), stdout.lock()).await {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(e) => {
                        eprintln!("✗ MCP server error: {e}");
                        ExitCode::from(1)
                    }
                }
            }
        }

        Some(Commands::Serve {
            id,
            http_addr,
            grpc_addr,
            data_dir,
            log_level,
            generate_config,
            validate_config,
            list_config_paths,
        }) => {
            match run_server(ServerOptions {
                config: cli.config,
                id,
                http_addr,
                grpc_addr,
                data_dir,
                log_level,
                generate_config,
                validate_config,
                list_config_paths,
            })
            .await
            {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("✗ Server error: {e}");
                    ExitCode::from(1)
                }
            }
        }

        cmd => {
            let op_name = match &cmd {
                Some(Commands::Get { key }) => {
                    if key.is_some() {
                        payload.key = key.clone();
                    }
                    "get".to_string()
                }
                Some(Commands::Put { key, value }) => {
                    if key.is_some() {
                        payload.key = key.clone();
                    }
                    if value.is_some() {
                        payload.value = value.clone();
                    }
                    "put".to_string()
                }
                Some(Commands::Cas {
                    key,
                    value,
                    expected_version,
                    expected_value,
                    if_not_exists,
                }) => {
                    if key.is_some() {
                        payload.key = key.clone();
                    }
                    if value.is_some() {
                        payload.value = value.clone();
                    }
                    if expected_version.is_some() {
                        payload.expected_version = *expected_version;
                    }
                    if expected_value.is_some() {
                        payload.expected_value = expected_value.clone();
                    }
                    if *if_not_exists {
                        payload.if_not_exists = Some(true);
                    }
                    "cas".to_string()
                }
                Some(Commands::Delete { key }) => {
                    if key.is_some() {
                        payload.key = key.clone();
                    }
                    "delete".to_string()
                }
                Some(Commands::Scan { prefix, limit }) => {
                    if prefix.is_some() {
                        payload.prefix = prefix.clone();
                    }
                    if limit.is_some() {
                        payload.limit = *limit;
                    }
                    "scan".to_string()
                }
                Some(Commands::Lock { action }) => match action {
                    LockAction::Acquire {
                        resource,
                        owner,
                        ttl_ms,
                        intent,
                    } => {
                        if resource.is_some() {
                            payload.resource = resource.clone();
                        }
                        payload.owner = Some(owner.clone());
                        payload.ttl_ms = Some(*ttl_ms);
                        if intent.is_some() {
                            payload.intent = intent.clone();
                        }
                        "lock_acquire".to_string()
                    }
                    LockAction::Release {
                        resource,
                        owner,
                        fencing_token,
                    } => {
                        if resource.is_some() {
                            payload.resource = resource.clone();
                        }
                        payload.owner = Some(owner.clone());
                        if fencing_token.is_some() {
                            payload.fencing_token = *fencing_token;
                        }
                        "lock_release".to_string()
                    }
                    LockAction::Status { resource } => {
                        if resource.is_some() {
                            payload.resource = resource.clone();
                        }
                        "lock_status".to_string()
                    }
                },
                Some(Commands::Status) => "status".to_string(),
                Some(Commands::Cluster { action }) => match action {
                    None | Some(ClusterAction::Status) => "status".to_string(),
                    Some(ClusterAction::Init) => "init".to_string(),
                    Some(ClusterAction::AddLearner { node_id, addr }) => {
                        if node_id.is_some() {
                            payload.node_id = *node_id;
                        }
                        if addr.is_some() {
                            payload.addr = addr.clone();
                        }
                        "add_learner".to_string()
                    }
                    Some(ClusterAction::ChangeMembership { members }) => {
                        if !members.is_empty() {
                            payload.members = Some(members.clone());
                        }
                        "change_membership".to_string()
                    }
                },
                None => payload
                    .operation
                    .clone()
                    .unwrap_or_else(|| "status".to_string()),
                _ => unreachable!(),
            };

            let explicit_eps = if !cli.endpoints.is_empty() {
                cli.endpoints.clone()
            } else {
                payload.endpoints.clone().unwrap_or_default()
            };
            let (endpoints, config) = resolve_endpoints(&explicit_eps, cli.config.as_ref());

            let report = execute_operation(
                &op_name,
                endpoints,
                &config,
                &payload,
                effective_ro,
                effective_dry,
            )
            .await;

            print_report(&report, cli.output);
            if report.ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn test_cli_definition_and_parsing() {
        Cli::command().debug_assert();

        let cli = Cli::try_parse_from([
            "ferrium",
            "put",
            "service/web/version",
            "1.26.2",
            "--dry-run",
            "-o",
            "json",
        ])
        .unwrap();
        assert!(cli.dry_run);
        assert_eq!(cli.output, OutputFormat::Json);

        let cli_ro = Cli::try_parse_from([
            "ferrium",
            "delete",
            "service/web/version",
            "--read-only",
            "--output",
            "jsonl",
        ])
        .unwrap();
        assert!(cli_ro.read_only);
        assert_eq!(cli_ro.output, OutputFormat::Jsonl);

        let cli_mcp = Cli::try_parse_from(["ferrium", "mcp", "--install", "--read-only"]).unwrap();
        assert!(cli_mcp.read_only);
        assert!(matches!(
            cli_mcp.command,
            Some(Commands::Mcp { install: true })
        ));

        let cli_schema = Cli::try_parse_from(["ferrium", "schema"]).unwrap();
        assert!(matches!(cli_schema.command, Some(Commands::Schema)));
    }
}
