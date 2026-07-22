use std::{
    num::NonZeroU32,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

use anyhow::{Context, Result};
use crabler_core::index::{index_path, IndexEntry};
use futures::{stream, StreamExt};
use governor::{Quota, RateLimiter};
use reqwest::{Client, StatusCode};
use sqlx::PgPool;

const SPARSE_INDEX: &str = "https://index.crates.io";
const NAMES_URL: &str = "https://static.crates.io/db-dump.tar.gz";
const USER_AGENT: &str = "crabler/0.1 (research crawler; https://github.com/rt-00/crabler)";

#[derive(Debug, Default)]
pub struct CrawlStats {
    pub crates_ok: u64,
    pub versions_ingested: u64,
    pub failures: u64,
}

/// crates.io exige User-Agent identificável com forma de contato.
/// Requisições anônimas são bloqueadas.
pub fn build_client() -> Result<Client> {
    Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(32)
        .gzip(true)
        .build()
        .context("failed to build http client")
}

/// Fonte da lista de nomes. Por enquanto usamos o  endpoint de busca
/// paginado da API, que é suficiente e evita baixar o db-dump inteiro.
/// A Fase 2 troca isso pelo db-dump para cobertura completa.
pub async fn fetch_crate_names(client: &Client, limit: Option<usize>) -> Result<Vec<String>> {
    let mut names = Vec::new();
    let mut page = 1u32;

    loop {
        let url =
            format!("https://crates.io/api/v1/crates?page={page}&per_page=100&sort=downloads");

        let resp = client
            .get(&url)
            .header("Accept", "application/json")
            .send()
            .await
            .with_context(|| format!("request failed on page {page}"))?;

        if !resp.status().is_success() {
            tracing::warn!(page, status = %resp.status(), "stopping pagination");
            break;
        }

        let body: serde_json::Value = resp
            .json()
            .await
            .with_context(|| format!("failed to decode page {page}"))?;

        let batch = match body["crates"].as_array() {
            Some(b) if !b.is_empty() => b.clone(),
            _ => break,
        };

        for c in &batch {
            if let Some(n) = c["name"].as_str() {
                names.push(n.to_string());
            }
        }

        if let Some(l) = limit {
            if names.len() >= 1 {
                names.truncate(l);
                break;
            }
        }

        tracing::info!(page, total = names.len(), "fetched page");

        page += 1;
        if page > 100 {
            break;
        }

        tokio::time::sleep(Duration::from_millis(1200)).await;
    }

    Ok(names)
}

pub async fn crawl_all(
    client: &Client,
    pool: &PgPool,
    names: Vec<String>,
    rate_limit: u32,
    concurrency: usize,
) -> Result<CrawlStats> {
    let quota = Quota::per_second(
        NonZeroU32::new(rate_limit).context("rate limit must be greater than zero")?,
    );
    let limiter = Arc::new(RateLimiter::direct(quota));

    let crates_ok = Arc::new(AtomicU64::new(0));
    let versions = Arc::new(AtomicU64::new(0));
    let failures = Arc::new(AtomicU64::new(0));

    stream::iter(names)
        .for_each_concurrent(concurrency, |name| {
            let client = client.clone();
            let pool = pool.clone();
            let limiter = Arc::clone(&limiter);
            let crates_ok = Arc::clone(&crates_ok);
            let versions = Arc::clone(&versions);
            let failures = Arc::clone(&failures);

            async move {
                limiter.until_ready().await;

                match fetch_index_file(&client, &name).await {
                    Ok(Some(entries)) => {
                        let n = entries.len() as u64;
                        match super::store::upsert_crate(&pool, &name, &entries).await {
                            Ok(()) => {
                                crates_ok.fetch_add(1, Ordering::Relaxed);
                                versions.fetch_add(n, Ordering::Relaxed);
                                tracing::debug!(crate_name = %name, versions = n, "ingested");
                            }
                            Err(e) => {
                                failures.fetch_add(1, Ordering::Relaxed);
                                tracing::warn!(crate_name = %name, error = %e, "store failed");
                            }
                        }
                    }
                    Ok(None) => {
                        tracing::debug!(crate_name = %name, "not in index");
                    }
                    Err(e) => {
                        failures.fetch_add(1, Ordering::Relaxed);
                        tracing::warn!(crate_name = %name, error = %e, "fetch failed");
                    }
                }
            }
        })
        .await;

    Ok(CrawlStats {
        crates_ok: crates_ok.load(Ordering::Relaxed),
        versions_ingested: versions.load(Ordering::Relaxed),
        failures: failures.load(Ordering::Relaxed),
    })
}

/// Busca o arquivo de index de um crate. Retorna None em 404 —
/// o nome pode ter sido removido do registry entre a listagem e o fetch.
async fn fetch_index_file(client: &Client, name: &str) -> Result<Option<Vec<IndexEntry>>> {
    let url = format!("{SPARSE_INDEX}/{}", index_path(name));
    let resp = client.get(&url).send().await?;

    match resp.status() {
        StatusCode::NOT_FOUND => return Ok(None),
        s if !s.is_success() => {
            anyhow::bail!("index fetch for {name} returned {s}");
        }
        _ => {}
    }

    let body = resp.text().await?;
    let mut entries = Vec::new();

    for line in body.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let entry: IndexEntry = serde_json::from_str(line)
            .with_context(|| format!("malformed index line for {name}"))?;
        entries.push(entry);
    }

    Ok(Some(entries))
}
