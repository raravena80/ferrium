use std::path::PathBuf;

use clap::Parser;
use ferrium::{
    config::NodeId,
    server::{run_server, ServerOptions},
};

#[derive(Parser)]
#[command(name = "ferrium-server")]
#[command(about = "A distributed KV storage server using Raft consensus")]
#[command(version)]
pub struct Args {
    /// Path to configuration file
    #[arg(short, long, value_name = "FILE")]
    pub config: Option<PathBuf>,

    /// Node ID (overrides config file)
    #[arg(long)]
    pub id: Option<NodeId>,

    /// HTTP API bind address (overrides config file)
    #[arg(long)]
    pub http_addr: Option<String>,

    /// gRPC API bind address (overrides config file)
    #[arg(long)]
    pub grpc_addr: Option<String>,

    /// Data directory (overrides config file)
    #[arg(long)]
    pub data_dir: Option<PathBuf>,

    /// Log level (overrides config file)
    #[arg(long)]
    pub log_level: Option<String>,

    /// Generate default configuration file and exit
    #[arg(long)]
    pub generate_config: Option<PathBuf>,

    /// Validate configuration file and exit
    #[arg(long)]
    pub validate_config: bool,

    /// List default configuration file locations
    #[arg(long)]
    pub list_config_paths: bool,
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let args = Args::parse();
    run_server(ServerOptions {
        config: args.config,
        id: args.id,
        http_addr: args.http_addr,
        grpc_addr: args.grpc_addr,
        data_dir: args.data_dir,
        log_level: args.log_level,
        generate_config: args.generate_config,
        validate_config: args.validate_config,
        list_config_paths: args.list_config_paths,
    })
    .await
}

#[allow(dead_code)]
fn parse_peer(peer: &str) -> Result<(NodeId, String), Box<dyn std::error::Error>> {
    let parts: Vec<&str> = peer.split('=').collect();
    if parts.len() != 2 {
        return Err("Peer format should be 'id=address'".into());
    }

    let id: NodeId = parts[0].parse()?;
    let addr = parts[1].to_string();

    Ok((id, addr))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_peer() {
        assert_eq!(
            parse_peer("1=127.0.0.1:8001").unwrap(),
            (1, "127.0.0.1:8001".to_string())
        );
        assert_eq!(
            parse_peer("2=127.0.0.1:8002").unwrap(),
            (2, "127.0.0.1:8002".to_string())
        );
        assert!(parse_peer("invalid").is_err());
        assert!(parse_peer("abc=127.0.0.1:8001").is_err());
    }
}
