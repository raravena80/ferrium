use std::path::PathBuf;
use std::sync::Arc;

use actix_cors::Cors;
use actix_web::{middleware::Logger, web, App, HttpServer};
use openraft::Raft;
use tonic::transport::Server;
use tracing_subscriber::{fmt::format::FmtSpan, EnvFilter};

use crate::config::{create_raft_config, ConfigError, FerriumConfig, NodeId};
use crate::grpc::{
    kv::kv_service_server::KvServiceServer,
    management::management_service_server::ManagementServiceServer,
    raft::raft_service_server::RaftServiceServer,
    services::{KvServiceImpl, ManagementServiceImpl, RaftServiceImpl},
};
use crate::network::{api, management::ManagementApi, HttpNetworkFactory};
use crate::storage::new_storage;
use crate::tls::{validate_tls_config, ClientTlsConfig, TlsConfig};

/// Options for starting or validating a Ferrium server node
#[derive(Debug, Clone, Default)]
pub struct ServerOptions {
    pub config: Option<PathBuf>,
    pub id: Option<NodeId>,
    pub http_addr: Option<String>,
    pub grpc_addr: Option<String>,
    pub data_dir: Option<PathBuf>,
    pub log_level: Option<String>,
    pub generate_config: Option<PathBuf>,
    pub validate_config: bool,
    pub list_config_paths: bool,
}

/// Run the Ferrium server (or config utility flags)
pub async fn run_server(opts: ServerOptions) -> std::io::Result<()> {
    let _ = rustls::crypto::ring::default_provider().install_default();

    if let Some(config_path) = opts.generate_config {
        return generate_default_config(config_path);
    }

    if opts.list_config_paths {
        return list_config_paths();
    }

    let config = load_configuration(&opts).map_err(|e| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("Configuration error: {e}"),
        )
    })?;

    if opts.validate_config {
        println!("✅ Configuration is valid");
        println!("📍 Node ID: {}", config.node.id);
        println!("🌐 HTTP Address: {}", config.node.http_addr);
        println!("🔌 gRPC Address: {}", config.node.grpc_addr);
        println!("💾 Data Directory: {}", config.node.data_dir.display());
        println!("📊 Log Level: {}", config.logging.level);
        return Ok(());
    }

    if let Err(e) = validate_tls_config(&config.security) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("TLS configuration error: {e}"),
        ));
    }

    setup_logging(&config)?;

    tracing::info!("🚀 Starting Ferrium node {}", config.node.id);

    if config.security.enable_tls {
        tracing::info!("🔒 TLS enabled");
        if config.security.enable_mtls {
            tracing::info!("🔐 Mutual TLS (mTLS) enabled");
        }
    } else {
        tracing::warn!("⚠️  TLS disabled - communications are unencrypted");
    }
    tracing::info!(
        "📁 Configuration loaded from: {}",
        opts.config
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "defaults".to_string())
    );
    let http_protocol = if config.security.enable_tls {
        "https"
    } else {
        "http"
    };
    let grpc_protocol = if config.security.enable_tls {
        "https"
    } else {
        "http"
    };
    tracing::info!("🌐 HTTP API: {}://{}", http_protocol, config.node.http_addr);
    tracing::info!("🔌 gRPC API: {}://{}", grpc_protocol, config.node.grpc_addr);
    tracing::info!("💾 Data directory: {}", config.node.data_dir.display());
    tracing::info!("🏷️  Cluster: {}", config.cluster.name);

    let all_peers = config.cluster.get_all_peers();
    if !all_peers.is_empty() {
        tracing::info!("👥 Known peers:");
        for (id, peer) in &all_peers {
            tracing::info!(
                "   Node {}: HTTP={}, gRPC={}, Voting={}",
                id,
                peer.http_addr,
                peer.grpc_addr,
                peer.voting
            );
        }
    }

    let (log_store, state_machine_store) = new_storage(&config.node.data_dir)
        .await
        .map_err(|e| std::io::Error::other(format!("Storage error: {e}")))?;

    let server_tls_config = TlsConfig::from_security_config(&config.security)
        .map_err(|e| std::io::Error::other(format!("TLS configuration error: {e}")))?;

    let client_tls_config = ClientTlsConfig::from_security_config(&config.security)
        .map_err(|e| std::io::Error::other(format!("Client TLS configuration error: {e}")))?
        .map(std::sync::Arc::new);

    let network_factory = HttpNetworkFactory::with_tls_config(client_tls_config.clone());

    let raft_config = Arc::new(create_raft_config(&config.raft));
    let raft = Arc::new(
        Raft::new(
            config.node.id,
            raft_config,
            network_factory,
            log_store,
            state_machine_store,
        )
        .await
        .map_err(|e| std::io::Error::other(format!("Raft error: {e}")))?,
    );

    let management = Arc::new(ManagementApi::new(
        (*raft).clone(),
        config.node.id,
        config.clone(),
    ));

    let kv_service = KvServiceImpl::new(management.clone());
    let management_service = ManagementServiceImpl::new(management.clone());
    let raft_service = RaftServiceImpl::new(raft.clone());

    let grpc_addr = config.node.grpc_addr;
    let grpc_tls_config = server_tls_config.clone();
    let grpc_server = tokio::spawn(async move {
        let protocol = if grpc_tls_config.is_some() {
            "https"
        } else {
            "http"
        };
        tracing::info!("🔌 Starting gRPC server on {}://{}", protocol, grpc_addr);

        let mut server_builder = Server::builder();

        if let Some(tls_config) = grpc_tls_config {
            match tls_config.create_tonic_server_config() {
                Ok(tonic_tls_config) => {
                    server_builder = server_builder.tls_config(tonic_tls_config).map_err(|e| {
                        std::io::Error::other(format!("Failed to configure gRPC TLS: {e}"))
                    })?;
                    tracing::info!("🔒 gRPC server TLS configured");
                }
                Err(e) => {
                    tracing::error!("❌ Failed to configure gRPC TLS: {}", e);
                    return Err(std::io::Error::other(format!("gRPC TLS error: {e}")));
                }
            }
        }

        server_builder
            .add_service(KvServiceServer::new(kv_service))
            .add_service(ManagementServiceServer::new(management_service))
            .add_service(RaftServiceServer::new(raft_service))
            .serve(grpc_addr)
            .await
            .map_err(std::io::Error::other)
    });

    if config.cluster.enable_auto_join && !config.cluster.get_all_peers().is_empty() {
        let auto_join_mgmt = management.clone();
        let auto_join_config = config.clone();
        let auto_join_tls_config = client_tls_config.clone();

        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;

            tracing::info!(
                "🔄 Starting auto-join process for Node {}",
                auto_join_config.node.id
            );
            tracing::info!(
                "🔒 TLS enabled for auto-join: {}",
                auto_join_tls_config.is_some()
            );

            match auto_join_mgmt
                .auto_join_cluster(&auto_join_config, auto_join_tls_config.as_deref())
                .await
            {
                Ok(joined) => {
                    if joined {
                        tracing::info!("🤝 Successfully auto-joined cluster");
                    } else {
                        tracing::info!(
                            "🏷️  Auto-join not needed (likely we are leader or no leader found)"
                        );
                    }
                }
                Err(e) => {
                    tracing::warn!(
                        "❌ Auto-join failed for Node {}: {}",
                        auto_join_config.node.id,
                        e
                    );
                }
            }
        });
    }

    let http_addr = config.node.http_addr;
    let app_config = config.clone();
    let http_tls_config = server_tls_config.clone();
    let http_server = async move {
        let protocol = if http_tls_config.is_some() {
            "https"
        } else {
            "http"
        };
        tracing::info!("🌐 Starting HTTP server on {}://{}", protocol, http_addr);

        let server = HttpServer::new(move || {
            let cors = Cors::default()
                .allow_any_origin()
                .allow_any_method()
                .allow_any_header()
                .max_age(3600);

            App::new()
                .app_data(web::Data::new((*raft).clone()))
                .app_data(web::Data::new((*management).clone()))
                .app_data(web::Data::new(app_config.clone()))
                .wrap(cors)
                .wrap(Logger::default())
                .route("/health", web::get().to(api::health))
                .route("/metrics", web::get().to(api::metrics))
                .route("/is-leader", web::get().to(api::is_leader))
                .route("/leader", web::get().to(api::leader))
                .route("/init", web::post().to(api::init))
                .route("/add-learner", web::post().to(api::add_learner))
                .route("/change-membership", web::post().to(api::change_membership))
                .route("/write", web::post().to(api::write))
                .route("/read", web::post().to(api::read))
                .route("/scan", web::post().to(api::scan))
                .route("/cas", web::post().to(api::cas))
                .route("/lock", web::post().to(api::lock))
                .route("/raft/append-entries", web::post().to(api::append_entries))
                .route("/raft/vote", web::post().to(api::vote))
                .route(
                    "/raft/install-snapshot",
                    web::post().to(api::install_snapshot),
                )
        });

        if let Some(tls_config) = http_tls_config {
            match tls_config.create_rustls_server_config() {
                Ok(rustls_config) => {
                    tracing::info!("🔒 HTTP server TLS configured");
                    server
                        .bind_rustls_0_23(http_addr, (*rustls_config).clone())
                        .map_err(|e| {
                            std::io::Error::other(format!("Failed to bind HTTPS server: {e}"))
                        })?
                        .run()
                        .await
                }
                Err(e) => {
                    tracing::error!("❌ Failed to configure HTTP TLS: {}", e);
                    Err(std::io::Error::other(format!("HTTP TLS error: {e}")))
                }
            }
        } else {
            server.bind(http_addr)?.run().await
        }
    };

    tokio::select! {
        result = http_server => {
            tracing::error!("❌ HTTP server stopped: {:?}", result);
            result
        }
        result = grpc_server => {
            match result {
                Ok(Ok(())) => {
                    tracing::info!("✅ gRPC server completed successfully");
                    Ok(())
                }
                Ok(Err(e)) => {
                    tracing::error!("❌ gRPC server error: {:?}", e);
                    Err(e)
                }
                Err(e) => {
                    tracing::error!("❌ gRPC server task error: {:?}", e);
                    Err(std::io::Error::other(e))
                }
            }
        }
    }
}

pub fn load_configuration(opts: &ServerOptions) -> Result<FerriumConfig, ConfigError> {
    let mut config = match &opts.config {
        Some(path) => {
            tracing::info!("📄 Loading config from: {}", path.display());
            FerriumConfig::from_file(path)?
        }
        None => FerriumConfig::load_default()?,
    };

    if let Some(id) = opts.id {
        config.node.id = id;
    }

    if let Some(ref http_addr) = opts.http_addr {
        config.node.http_addr = http_addr
            .parse()
            .map_err(|e| ConfigError::Validation(format!("Invalid HTTP address: {e}")))?;
    }

    if let Some(ref grpc_addr) = opts.grpc_addr {
        config.node.grpc_addr = grpc_addr
            .parse()
            .map_err(|e| ConfigError::Validation(format!("Invalid gRPC address: {e}")))?;
    }

    if let Some(ref data_dir) = opts.data_dir {
        config.node.data_dir = data_dir.clone();
    }

    if let Some(ref log_level) = opts.log_level {
        config.logging.level = log_level.clone();
    }

    config.validate()?;
    Ok(config)
}

fn setup_logging(config: &FerriumConfig) -> std::io::Result<()> {
    use std::fs::OpenOptions;
    use tracing_subscriber::fmt::time::ChronoUtc;

    let level = config
        .logging
        .level
        .parse::<tracing::Level>()
        .map_err(|e| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("Invalid log level: {e}"),
            )
        })?;

    let env_filter = EnvFilter::from_default_env()
        .add_directive(format!("ferrium={level}").parse().unwrap())
        .add_directive(
            format!(
                "openraft={}",
                if level <= tracing::Level::DEBUG {
                    "debug"
                } else {
                    "info"
                }
            )
            .parse()
            .unwrap(),
        );

    if let Some(file_path) = &config.logging.file_path {
        if let Some(parent) = file_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(file_path)?;

        let subscriber = tracing_subscriber::fmt()
            .with_env_filter(env_filter)
            .with_timer(ChronoUtc::rfc_3339())
            .with_span_events(FmtSpan::CLOSE)
            .with_target(config.logging.structured)
            .with_writer(file);

        match (&config.logging.format, config.logging.enable_colors) {
            (crate::config::LogFormat::Json, _) => {
                let _ = subscriber.json().try_init();
            }
            (crate::config::LogFormat::Compact, _) => {
                let _ = subscriber.compact().with_ansi(false).try_init();
            }
            (crate::config::LogFormat::Pretty, _) => {
                let _ = subscriber.pretty().with_ansi(false).try_init();
            }
        }
    } else {
        let subscriber = tracing_subscriber::fmt()
            .with_env_filter(env_filter)
            .with_timer(ChronoUtc::rfc_3339())
            .with_span_events(FmtSpan::CLOSE)
            .with_target(config.logging.structured)
            .with_writer(std::io::stderr);

        match (&config.logging.format, config.logging.enable_colors) {
            (crate::config::LogFormat::Json, _) => {
                let _ = subscriber.json().try_init();
            }
            (crate::config::LogFormat::Compact, true) => {
                let _ = subscriber.compact().with_ansi(true).try_init();
            }
            (crate::config::LogFormat::Compact, false) => {
                let _ = subscriber.compact().with_ansi(false).try_init();
            }
            (crate::config::LogFormat::Pretty, true) => {
                let _ = subscriber.pretty().with_ansi(true).try_init();
            }
            (crate::config::LogFormat::Pretty, false) => {
                let _ = subscriber.pretty().with_ansi(false).try_init();
            }
        }
    }

    Ok(())
}

pub fn generate_default_config(path: PathBuf) -> std::io::Result<()> {
    let config = FerriumConfig::default();

    config
        .to_file(&path)
        .map_err(|e| std::io::Error::other(format!("Failed to write config: {e}")))?;

    println!(
        "✅ Generated default configuration file: {}",
        path.display()
    );
    println!("📝 Edit the file to customize your Ferrium node settings");
    println!("🚀 Start with: ferrium serve --config {}", path.display());

    Ok(())
}

pub fn list_config_paths() -> std::io::Result<()> {
    println!("📍 Default configuration file locations (in order of precedence):");
    println!();

    for (i, path) in FerriumConfig::default_config_paths().iter().enumerate() {
        let exists = if path.exists() { "✅" } else { "❌" };
        println!("  {}. {} {}", i + 1, exists, path.display());
    }

    println!();
    println!("💡 Tips:");
    println!("   • Create a config file in any of these locations");
    println!("   • Use --config <path> to specify a custom location");
    println!("   • Use --generate-config <path> to create a default config");

    Ok(())
}
