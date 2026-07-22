use anyhow::Result;
use clap::Parser;
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

mod fetch;
mod store;

#[derive(Parser, Debug)]
#[command(name = "crabler-crawler")]
struct Args {
    #[arg(long, env = "DATABASE_URL")]
    database_url: String,

    /// Requisições por segundo contra o sparse index.
    #[arg(long, default_value_t = 20)]
    rate_limit: u32,

    /// Requisições em voo simultaneamente.
    #[arg(long, default_value_t = 16)]
    concurrency: usize,

    /// Limita quantos crates processar. Útil para desenvolvimento.
    #[arg(long)]
    limit: Option<usize>,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let args = Args::parse();

    let pool = PgPoolOptions::new()
        .max_connections(args.concurrency as u32 + 4)
        .connect(&args.database_url)
        .await?;

    let client = fetch::build_client()?;

    tracing::info!("fetching crate name list");
    let names = fetch::fetch_crate_names(&client, args.limit).await?;

    tracing::info!(count = names.len(), "crates names retrieved");

    let stats = fetch::crawl_all(&client, &pool, names, args.rate_limit, args.concurrency).await?;

    tracing::info!(
        crates = stats.crates_ok,
        versions = stats.versions_ingested,
        failures = stats.failures,
        "crawl complete"
    );

    Ok(())
}
