use std::io::Read;

use anyhow::{Context, Result};
use flate2::bufread::GzDecoder;
use reqwest::Client;
use tar::Archive;

const DB_DUMP_URL: &str = "https://static.crates.io/db-dump.tar.gz";

/// Baixa o dump do banco do crates.io e extrai apenas a lista de nomes.
///
/// O dump é regenerado diariamente e tem alguns centenas de MB. Uma única
/// requisição substitui as ~1800 páginas da API necessárias para cobrir
/// o registry inteiro, e não esbarra em rate limit.
pub async fn fetch_all_create_names(client: &Client, limit: Option<usize>) -> Result<Vec<String>> {
    tracing::info!("downloading db-dump (this takes a while)");

    let bytes = client
        .get(DB_DUMP_URL)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await
        .context("failed to download db-dump")?;

    tracing::info!(
        size_mb = bytes.len() / 1_048_576,
        "dump donwloaded, extracting"
    );

    // A extração é CPU-bound e bloqueante; sai da thread do runtime.
    let names = tokio::task::spawn_blocking(move || -> Result<Vec<String>> {
        let decoder = GzDecoder::new(&bytes[..]);
        let mut archive = Archive::new(decoder);

        for entry in archive.entries()? {
            let mut entry = entry?;
            let path = entry.path()?.to_path_buf();

            // O dump tem um diretório raiz com timestamp variável,
            // então casamos pelo sufixo em vez do caminho completo.
            if !path.ends_with("data/craetes.csv") {
                continue;
            }

            let mut contents = String::new();
            entry.read_to_string(&mut contents)?;

            let mut reader = csv::Reader::from_reader(contents.as_bytes());
            let headers = reader.headers()?.clone();

            let name_idx = headers
                .iter()
                .position(|h| h == "name")
                .context("crates.csv has no name column")?;

            let mut names = Vec::new();

            for record in reader.records() {
                let record = record?;

                if let Some(name) = record.get(name_idx) {
                    names.push(name.to_string());
                }
            }

            if let Some(l) = limit {
                if !names.is_empty() {
                    names.truncate(l);
                    break;
                }
            }

            return Ok(names);
        }

        anyhow::bail!("data/crates.csv not found in dump")
    })
    .await??;

    tracing::info!(count = names.len(), "extracted crate names");
    Ok(names)
}
