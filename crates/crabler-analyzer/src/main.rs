use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

use anyhow::Result;
use clap::Parser;
use futures::stream::{self, StreamExt};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

#[derive(Parser, Debug)]
#[command(name = "crabler-analyzer")]
struct Args {
    #[arg(long, env = "DATABASE_URL")]
    database_url: String,

    /// Análise é CPU-bound; o default acompanha o número de cores.
    #[arg(long)]
    parallelism: Option<usize>,

    #[arg(long, default_value_t = 200)]
    batch_size: i64,

    #[arg(long)]
    max_batches: Option<usize>,

    #[command(subcommand)]
    command: Command,
}

#[derive(clap::Subcommand, Debug)]
enum Command {
    Enqueue,
    Run {
        #[arg(long, default_value_t = 200)]
        batch_size: i64,
        #[arg(long)]
        max_batches: Option<usize>,
    },
}

mod extract;
mod metrics;
mod store;
mod visitor;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let args = Args::parse();
    let parallelism = args.parallelism.unwrap_or_else(num_cpus::get);

    let pool = PgPoolOptions::new()
        .max_connections(parallelism as u32 + 4)
        .connect(&args.database_url)
        .await?;

    match args.command {
        Command::Enqueue => {
            let n = store::enqueue_all(&pool).await?;
            tracing::info!(enqueued = n, "analysis queue populated");
        }
        Command::Run {
            batch_size,
            max_batches,
        } => {
            run(&pool, batch_size, max_batches, parallelism).await?;
        }
    }

    Ok(())
}

async fn run(
    pool: &sqlx::PgPool,
    batch_size: i64,
    max_batches: Option<usize>,
    parallelism: usize,
) -> Result<()> {
    let ok = Arc::new(AtomicU64::new(0));
    let failed = Arc::new(AtomicU64::new(0));
    let mut batches = 0usize;

    loop {
        let batch = store::claim_batch(pool, batch_size).await?;
        if batch.is_empty() {
            tracing::info!("analysis queue empty");
            break;
        }

        tracing::info!(size = batch.len(), batch = batches, "analyzing");

        stream::iter(batch)
            .for_each_concurrent(parallelism, |item| {
                let pool = pool.clone();
                let ok = Arc::clone(&ok);
                let failed = Arc::clone(&failed);

                async move {
                    let path = PathBuf::from(&item.storage_path);
                    let checksum = item.checksum.clone();

                    // spawn_blocking porque parsing de AST satura uma
                    // thread; deixar isso no runtime async trava o
                    // scheduler e mata a concorrência do resto.
                    let result =
                        tokio::task::spawn_blocking(move || extract::analyze_tarball(&path)).await;

                    match result {
                        Ok(Ok(m)) => match store::save(&pool, &checksum, &m).await {
                            Ok(()) => {
                                ok.fetch_add(1, Ordering::Relaxed);
                                tracing::debug!(
                                    %checksum,
                                    rust_loc = m.rust_loc,
                                    unsafe_blocks = m.unsafe_blocks,
                                    "analyzed"
                                );
                            }
                            Err(e) => {
                                failed.fetch_add(1, Ordering::Relaxed);
                                tracing::warn!(%checksum, error = %e, "save failed");
                            }
                        },
                        Ok(Err(e)) => {
                            failed.fetch_add(1, Ordering::Relaxed);
                            store::mark_failed(&pool, &checksum, &e.to_string())
                                .await
                                .ok();
                            tracing::warn!(%checksum, error = %e, "analysis failed");
                        }
                        Err(e) => {
                            failed.fetch_add(1, Ordering::Relaxed);
                            store::mark_failed(&pool, &checksum, "analyzer panicked")
                                .await
                                .ok();
                            tracing::error!(%checksum, error = %e, "analyzer task panicked");
                        }
                    }
                }
            })
            .await;

        batches += 1;
        if let Some(max) = max_batches {
            if batches >= max {
                break;
            }
        }
    }

    tracing::info!(
        analyzed = ok.load(Ordering::Relaxed),
        failed = failed.load(Ordering::Relaxed),
        "analysis run complete"
    );

    Ok(())
}
