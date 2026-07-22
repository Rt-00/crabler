use crate::metrics::{Metrics, ANALYZER_VERSION};
use anyhow::Result;
use sqlx::PgPool;

#[derive(Debug, sqlx::FromRow)]
pub struct PendingAnalysis {
    pub checksum: String,
    pub storage_path: String,
}

pub async fn enqueue_all(pool: &PgPool) -> Result<u64> {
    let r = sqlx::query(
        r#"
        INSERT INTO analysis_queue (checksum)
        SELECT checksum FROM crate_blobs
        ON CONFLICT (checksum) DO NOTHING
        "#,
    )
    .execute(pool)
    .await?;
    Ok(r.rows_affected())
}

pub async fn claim_batch(pool: &PgPool, size: i64) -> Result<Vec<PendingAnalysis>> {
    let rows = sqlx::query_as::<_, PendingAnalysis>(
        r#"
        WITH claimed AS (
            SELECT q.checksum
            FROM analysis_queue q
            WHERE q.status IN ('pending', 'failed') AND q.attempts < 3
            ORDER BY q.checksum
            LIMIT $1
            FOR UPDATE SKIP LOCKED
        )
        UPDATE analysis_queue q
        SET status = 'in_progress', updated_at = now()
        FROM claimed c
        JOIN crate_blobs b ON b.checksum = c.checksum
        WHERE q.checksum = c.checksum
        RETURNING q.checksum, b.storage_path
        "#,
    )
    .bind(size)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn save(pool: &PgPool, checksum: &str, m: &Metrics) -> Result<()> {
    let mut tx = pool.begin().await?;

    sqlx::query(
        r#"
        INSERT INTO blob_analysis (
            checksum, analyzer_version, total_files, rust_files,
            total_loc, rust_loc, unsafe_blocks, unsafe_fns, unsafe_impls,
            extern_blocks, macro_rules_count, proc_macro_count,
            has_build_script, build_script_loc, edition, license, parse_failures
        )
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17)
        ON CONFLICT (checksum) DO UPDATE SET
            analyzer_version = EXCLUDED.analyzer_version,
            total_files = EXCLUDED.total_files,
            rust_files = EXCLUDED.rust_files,
            total_loc = EXCLUDED.total_loc,
            rust_loc = EXCLUDED.rust_loc,
            unsafe_blocks = EXCLUDED.unsafe_blocks,
            unsafe_fns = EXCLUDED.unsafe_fns,
            unsafe_impls = EXCLUDED.unsafe_impls,
            extern_blocks = EXCLUDED.extern_blocks,
            macro_rules_count = EXCLUDED.macro_rules_count,
            proc_macro_count = EXCLUDED.proc_macro_count,
            has_build_script = EXCLUDED.has_build_script,
            build_script_loc = EXCLUDED.build_script_loc,
            edition = EXCLUDED.edition,
            license = EXCLUDED.license,
            parse_failures = EXCLUDED.parse_failures,
            analyzed_at = now()
        "#,
    )
    .bind(checksum)
    .bind(ANALYZER_VERSION)
    .bind(m.total_files)
    .bind(m.rust_files)
    .bind(m.total_loc)
    .bind(m.rust_loc)
    .bind(m.unsafe_blocks)
    .bind(m.unsafe_fns)
    .bind(m.unsafe_impls)
    .bind(m.extern_blocks)
    .bind(m.macro_rules_count)
    .bind(m.proc_macro_count)
    .bind(m.has_build_script)
    .bind(m.build_script_loc)
    .bind(m.edition.as_deref())
    .bind(m.license.as_deref())
    .bind(m.parse_failures)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "UPDATE analysis_queue SET status = 'done', updated_at = now() WHERE checksum = $1",
    )
    .bind(checksum)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn mark_failed(pool: &PgPool, checksum: &str, error: &str) -> Result<()> {
    sqlx::query(
        r#"
        UPDATE analysis_queue
        SET status = 'failed', attempts = attempts + 1,
            last_error = $2, updated_at = now()
        WHERE checksum = $1
        "#,
    )
    .bind(checksum)
    .bind(error)
    .execute(pool)
    .await?;
    Ok(())
}
