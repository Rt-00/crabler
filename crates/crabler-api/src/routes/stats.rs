use axum::extract::State;
use axum::Json;
use sqlx::PgPool;

use crate::error::ApiResult;
use crate::models::Stats;

pub async fn stats(State(pool): State<PgPool>) -> ApiResult<Json<Stats>> {
    let row = sqlx::query_as::<_, Stats>(
        r#"
        SELECT
            (SELECT count(*) FROM crates)                     AS crates,
            (SELECT count(*) FROM crate_versions)             AS versions,
            (SELECT count(*) FROM blob_analysis)              AS analyzed_blobs,
            (SELECT count(*) FROM resolved_dependencies)      AS resolved_edges,
            (SELECT count(*) FROM orphan_dependencies)        AS orphan_edges,
            (SELECT sum(rust_loc)::bigint FROM blob_analysis)      AS total_rust_loc,
            (SELECT sum(unsafe_blocks)::bigint FROM blob_analysis) AS total_unsafe_blocks
        "#,
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(row))
}

pub async fn health(State(pool): State<PgPool>) -> ApiResult<Json<serde_json::Value>> {
    sqlx::query("SELECT 1").execute(&pool).await?;
    Ok(Json(serde_json::json!({ "status": "ok" })))
}
