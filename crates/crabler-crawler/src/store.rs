use anyhow::Result;
use crabler_core::index::IndexEntry;
use sqlx::PgPool;

/// Persiste um crate e todas as suas versões em uma única transação.
///
/// A operação é idempotente: rodar o crawler duas vezes sobre o mesmo
/// estado do index não duplica linhas nem falha. Isso é requisito, não
/// conveniência — o crawler vai ser reexecutado para pegar novidades.
pub async fn upsert_crate(pool: &PgPool, name: &str, entries: &[IndexEntry]) -> Result<()> {
    let mut tx = pool.begin().await?;

    // ON CONFLICT com atualização de last_seen_at nos dá o RETURNING id
    // mesmo quando a linha já existia. DO NOTHING não retornaria nada.
    let crate_id: i64 = sqlx::query_scalar(
        r#"
        INSERT INTO crates (name)
        VALUES ($1)
        ON CONFLICT (name) DO UPDATE SET last_seen_at = now()
        RETURNING id
        "#,
    )
    .bind(name)
    .fetch_one(&mut *tx)
    .await?;

    for entry in entries {
        let features = serde_json::to_value(&entry.features)?;
        let raw = serde_json::to_value(entry)?;

        let version_id: i64 = sqlx::query_scalar(
            r#"
            INSERT INTO crate_versions
                (crate_id, version, checksum, yanked, rust_version, features, raw_index_entry)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            ON CONFLICT (crate_id, version) DO UPDATE SET
                yanked = EXCLUDED.yanked,
                raw_index_entry = EXCLUDED.raw_index_entry
            RETURNING id
            "#,
        )
        .bind(crate_id)
        .bind(&entry.vers)
        .bind(&entry.cksum)
        .bind(entry.yanked)
        .bind(entry.rust_version.as_deref())
        .bind(&features)
        .bind(&raw)
        .fetch_one(&mut *tx)
        .await?;

        // Dependências são imutáveis para uma versão publicada, então
        // apagamos e reinserimos em vez de tentar um diff. Mais simples
        // e correto; o custo é irrelevante dado o tamanho dos conjuntos.
        sqlx::query("DELETE FROM crate_dependencies WHERE version_id = $1")
            .bind(version_id)
            .execute(&mut *tx)
            .await?;

        for dep in &entry.deps {
            // `package` guarda o nome real quando há rename via
            // `foo = { package = "bar" }`. O alvo no grafo é o nome real.
            let target = dep.package.as_deref().unwrap_or(&dep.name);

            sqlx::query(
                r#"
                INSERT INTO crate_dependencies
                    (version_id, target_crate_name, req, kind, optional, default_features, features)
                VALUES ($1, $2, $3, $4, $5, $6, $7)
                "#,
            )
            .bind(version_id)
            .bind(target)
            .bind(&dep.req)
            .bind(dep.kind.as_str())
            .bind(dep.optional)
            .bind(dep.default_features)
            .bind(&dep.features)
            .execute(&mut *tx)
            .await?;
        }
    }

    tx.commit().await?;
    Ok(())
}
