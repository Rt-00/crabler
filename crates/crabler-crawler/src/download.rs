use anyhow::{Result};
use futures::StreamExt;
use reqwest::{Client, StatusCode};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

#[derive(Debug, sqlx::FromRow)]
pub struct PendingDownload {
    pub version_id: i64,
    pub crate_name: String,
    pub version: String,
    pub checksum: String,
}

/// Reivindica um lote de downloads pendentes.
///
/// FOR UPDATE SKIP LOCKED permite múltiplos workers na mesma fila sem
/// que dois peguem a mesma linha e sem que um bloqueie o outro. É o
/// padrão canônico de fila em Postgres — vale mais que uma tabela de
/// locks feita à mão.
pub async fn claim_batch(pool: &PgPool, size: i64) -> Result<Vec<PendingDownload>> {
    let rows = sqlx::query_as::<_, PendingDownload>(
        r#"
        WITH claimed AS (
            SELECT q.version_id
            FROM download_queue q
            WHERE q.status IN ('pending', 'failed')
              AND q.attempts < 3
            ORDER BY q.version_id
            LIMIT $1
            FOR UPDATE SKIP LOCKED
        )
        UPDATE download_queue q
        SET status = 'in_progress', updated_at = now()
        FROM claimed c
        JOIN crate_versions cv ON cv.id = c.version_id
        JOIN crates cr ON cr.id = cv.crate_id
        WHERE q.version_id = c.version_id
        RETURNING q.version_id, cr.name AS crate_name, cv.version, cv.checksum
        "#,
    )
    .bind(size)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

fn blob_path(root: &Path, checksum: &str) -> PathBuf {
    // Fan-out por prefixo do hash: evita um diretório com centenas de
    // milhares de entradas, que degrada listagem e alguns filesystems.
    root.join(&checksum[0..2])
        .join(&checksum[2..4])
        .join(format!("{checksum}.crate"))
}

/// Baixa um tarball, verifica o checksum e grava no storage local.
///
/// Retorna Ok(false) quando o blob já existia — o caller conta isso
/// como dedup hit, não como erro.
pub async fn download_one(
    client: &Client,
    pool: &PgPool,
    root: &Path,
    item: &PendingDownload,
) -> Result<bool> {
    // Dedup: outro crate/versão pode ter publicado bytes idênticos.
    let exists: Option<String> =
        sqlx::query_scalar("SELECT checksum FROM crate_blobs WHERE checksum = $1")
            .bind(&item.checksum)
            .fetch_optional(pool)
            .await?;

    if exists.is_some() {
        mark_done(pool, item.version_id).await?;
        return Ok(false);
    }

    let url = format!(
        "https://static.crates.io/crates/{}/{}-{}.crate",
        item.crate_name, item.crate_name, item.version
    );

    let resp = client.get(&url).send().await?;

    if resp.status() == StatusCode::NOT_FOUND {
        // Versões yanked às vezes somem do CDN. Não é falha recuperável.
        mark_skipped(pool, item.version_id, "not found on cdn").await?;
        return Ok(false);
    }
    let resp = resp.error_for_status()?;

    let path = blob_path(root, &item.checksum);
    tokio::fs::create_dir_all(path.parent().unwrap()).await?;

    // Grava em arquivo temporário e faz rename atômico no final. Se o
    // processo morrer no meio, não fica um .crate truncado no storage
    // que uma rodada futura trataria como válido.
    let tmp = path.with_extension("part");
    let mut file = tokio::fs::File::create(&tmp).await?;
    let mut hasher = Sha256::new();
    let mut size: u64 = 0;

    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        hasher.update(&chunk);
        size += chunk.len() as u64;
        file.write_all(&chunk).await?;
    }
    file.flush().await?;
    drop(file);

    let actual = hex::encode(hasher.finalize());
    if actual != item.checksum {
        tokio::fs::remove_file(&tmp).await.ok();
        mark_failed(
            pool,
            item.version_id,
            &format!(
                "checksum mismatch: expected {}, got {}",
                item.checksum, actual
            ),
        )
        .await?;
        anyhow::bail!("checksum mismatch for {}-{}", item.crate_name, item.version);
    }

    tokio::fs::rename(&tmp, &path).await?;

    let mut tx = pool.begin().await?;
    sqlx::query(
        r#"
        INSERT INTO crate_blobs (checksum, size_bytes, storage_path)
        VALUES ($1, $2, $3)
        ON CONFLICT (checksum) DO NOTHING
        "#,
    )
    .bind(&item.checksum)
    .bind(size as i64)
    .bind(path.to_string_lossy().as_ref())
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "UPDATE download_queue SET status = 'done', updated_at = now() WHERE version_id = $1",
    )
    .bind(item.version_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(true)
}

async fn mark_done(pool: &PgPool, version_id: i64) -> Result<()> {
    sqlx::query(
        "UPDATE download_queue SET status = 'done', updated_at = now() WHERE version_id = $1",
    )
    .bind(version_id)
    .execute(pool)
    .await?;
    Ok(())
}

async fn mark_skipped(pool: &PgPool, version_id: i64, reason: &str) -> Result<()> {
    sqlx::query(
        "UPDATE download_queue SET status = 'skipped', last_error = $2, updated_at = now() WHERE version_id = $1",
    )
    .bind(version_id)
    .bind(reason)
    .execute(pool)
    .await?;
    Ok(())
}

async fn mark_failed(pool: &PgPool, version_id: i64, error: &str) -> Result<()> {
    sqlx::query(
        r#"
        UPDATE download_queue
        SET status = 'failed', attempts = attempts + 1,
            last_error = $2, updated_at = now()
        WHERE version_id = $1
        "#,
    )
    .bind(version_id)
    .bind(error)
    .execute(pool)
    .await?;
    Ok(())
}

/// Popula a fila a partir das versões já ingeridas. Idempotente.
pub async fn enqueue_all(pool: &PgPool) -> Result<u64> {
    let result = sqlx::query(
        r#"
        INSERT INTO download_queue (version_id)
        SELECT id FROM crate_versions WHERE NOT yanked
        ON CONFLICT (version_id) DO NOTHING
        "#,
    )
    .execute(pool)
    .await?;

    Ok(result.rows_affected())
}
