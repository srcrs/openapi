mod server;

use std::{path::PathBuf, sync::Arc};

use clap::Parser;
use longport::{Config, QuoteContext, TradeContext};
use rmcp::transport::{stdio, streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager}};
use server::Longport;
use tokio_util::sync::CancellationToken;
use tower_http::cors::CorsLayer;
use tracing_appender::rolling::{RollingFileAppender, Rotation};

#[derive(Parser)]
struct Cli {
    /// Use Streamable-HTTP transport
    #[clap(long)]
    http: bool,
    /// Bind address for the SSE server.
    #[clap(long, default_value = "127.0.0.1:8000")]
    bind: String,
    /// Log directory
    #[clap(long)]
    log_dir: Option<PathBuf>,
    /// Read-only mode
    ///
    /// This mode is used to prevent submitting orders to the exchange.
    #[clap(long, default_value_t = false)]
    readonly: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();

    let cli = Cli::parse();

    if let Some(log_dir) = cli.log_dir {
        let file_appender = RollingFileAppender::new(Rotation::DAILY, log_dir, "longport-mcp.log");
        tracing_subscriber::fmt()
            .with_writer(file_appender)
            .with_ansi(false)
            .init();
    }

    let config = Arc::new(
        Config::from_env()
            .inspect_err(|err| tracing::error!(error = %err, "failed to load config"))?
            .dont_print_quote_packages(),
    );
    let (quote_context, _) = QuoteContext::try_new(config.clone()).await?;
    let (trade_context, _) = TradeContext::try_new(config.clone()).await?;
    let readonly = cli.readonly;

    if !cli.http {
        tracing::info!("Starting MCP server with stdio transport");
        let server = create_mcp_server(quote_context, trade_context, readonly);
        let service = server.serve(stdio()).await.inspect_err(|e| {
            tracing::error!("serving error: {:?}", e);
        })?;
        service.waiting().await?;
    } else {
        tracing::info!(
            "Starting MCP server with Streamable-HTTP transport, listening on {}",
            cli.bind
        );
        
        let ct = CancellationToken::new();
        let service = StreamableHttpService::new(
            move || Ok(create_mcp_server(quote_context.clone(), trade_context.clone(), readonly)),
            LocalSessionManager::default().into(),
            StreamableHttpServerConfig {
                cancellation_token: ct.child_token(),
                ..Default::default()
            },
        );

        let router = axum::Router::new()
            .nest_service("/", service)
            .layer(CorsLayer::permissive());
        
        let tcp_listener = tokio::net::TcpListener::bind(&cli.bind).await?;
        axum::serve(tcp_listener, router)
            .with_graceful_shutdown(async move {
                tokio::signal::ctrl_c().await.unwrap();
                ct.cancel();
            })
            .await?;
    }

    Ok(())
}

fn create_mcp_server(
    quote_context: QuoteContext,
    trade_context: TradeContext,
    readonly: bool,
) -> Longport {
    Longport::new(quote_context, trade_context, readonly)
}
