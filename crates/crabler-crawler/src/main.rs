use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

mod dbdump;
mod download;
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

    #[arg(long, default_value = "./data/blobs", env = "CRABLER_BLOB_ROOT")]
    blob_root: PathBuf,

    #[command(subcommand)]
    command: Command,
}

#[derive(clap::Subcommand, Debug)]
enum Command {
    /// Ingere metadados do sparse index.
    Index {
        /// Usa o db-dump para cobertura completa em vez da API paginada.
        #[arg(long)]
        full: bool,
        #[arg(long)]
        limit: Option<usize>,
    },
    /// Popula a fila de download a partir das versões conhecidas.
    Enqueue,
    /// Consome a fila baixando tarballs.
    Download {
        #[arg(long, default_value_t = 500)]
        batch_size: i64,
        /// Para após N lotes. Sem isso, roda até esvaziar a fila.
        #[arg(long)]
        max_batches: Option<usize>,
    },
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

    match args.command {
        Command::Index { full, limit } => {
            let names = if full {
                dbdump::fetch_all_create_names(&client, limit).await?
            } else {
                fetch::fetch_crate_names(&client, limit).await?
            };

            tracing::info!(count = names.len(), "crete names retrieved");

            let stats =
                fetch::crawl_all(&client, &pool, names, args.rate_limit, args.concurrency).await?;

            tracing::info!(
                crates = stats.crates_ok,
                versions = stats.versions_ingested,
                failures = stats.failures,
                "index crawl complete"
            );
        }

        Command::Enqueue => {
            let n = download::enqueue_all(&pool).await?;
            tracing::info!(enqueued = n, "queue populated");
        }

        Command::Download {
            batch_size,
            max_batches,
        } => {
            run_downloads(
                &client,
                &pool,
                &args.blob_root,
                batch_size,
                max_batches,
                args.concurrency,
            )
            .await?;
        }
    }

    Ok(())
}

async fn run_downloads(
    client: &reqwest::Client,
    pool: &sqlx::PgPool,
    root: &std::path::Path,
    batch_size: i64,
    max_batches: Option<usize>,
    concurrency: usize,
) -> Result<()> {
    use futures::stream::{self, StreamExt};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    tokio::fs::create_dir_all(root).await?;

    let downloaded = Arc::new(AtomicU64::new(0));
    let deduped = Arc::new(AtomicU64::new(0));
    let failed = Arc::new(AtomicU64::new(0));
    let mut batches = 0usize;

    loop {
        let batch = download::claim_batch(pool, batch_size).await?;

        if batch.is_empty() {
            tracing::info!("queue empty");
            break;
        }

        tracing::info!(size = batch.len(), batch = batches, "processing batch");

        stream::iter(batch)
            .for_each_concurrent(concurrency, |item| {
                let client = client.clone();
                let pool = pool.clone();
                let root = root.to_path_buf();
                let downloaded = Arc::clone(&downloaded);
                let deduped = Arc::clone(&deduped);
                let failed = Arc::clone(&failed);

                async move {
                    match download::download_one(&client, &pool, &root, &item).await {
                        Ok(true) => {
                            downloaded.fetch_add(1, Ordering::Relaxed);
                        }

                        Ok(false) => {
                            deduped.fetch_add(1, Ordering::Relaxed);
                        }

                        Err(e) => {
                            failed.fetch_add(1, Ordering::Relaxed);
                            tracing::warn!(
                                crate_name = %item.crate_name,
                                version = %item.version,
                                error = %e,
                                "download failed"
                            );
                        }
                    }
                }
            })
            .await;

        batches += 1;

        if let Some(max) = max_batches {
            if batches >= max {
                tracing::info!("reached max batches");
                break;
            }
        }
    }

    tracing::info!(
        downloaded = downloaded.load(Ordering::Relaxed),
        deduped = deduped.load(Ordering::Relaxed),
        failed = failed.load(Ordering::Relaxed),
        "download run complete"
    );

    Ok(())
}
