mod error;
mod metrics;
mod models;
mod routes;

use anyhow::Result;
use clap::Parser;
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

#[derive(Parser, Debug)]
#[command(name = "crabler-api")]
struct Args {
    #[arg(long, env = "DATABASE_URL")]
    database_url: String,

    #[arg(long, default_value = "0.0.0.0:3000", env = "CRABLER_BIND")]
    bind: String,

    #[arg(long, default_value_t = 16)]
    max_connections: u32,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let args = Args::parse();

    let pool = PgPoolOptions::new()
        .max_connections(args.max_connections)
        .connect(&args.database_url)
        .await?;

    let metrics_handle = metrics::install()?;
    let app = routes::router(pool, metrics_handle);
    let listener = tokio::net::TcpListener::bind(&args.bind).await?;

    tracing::info!(bind = %args.bind, "api listening");
    axum::serve(listener, app).await?;

    Ok(())
}
