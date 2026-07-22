use axum::extract::{Path, Query, State};
use axum::Json;
use sqlx::PgPool;

use crate::error::{ApiError, ApiResult};
use crate::models::{CrateDetail, CrateSummary, DependencyEdge, SearchQuery};

/// Lista crates com filtro e ordenação.
///
/// O parâmetro `sort` é validado contra uma allowlist e mapeado para
/// SQL literal. Interpolar o valor do usuário na query seria injeção
/// direta — ORDER BY não aceita bind de identificador, então a única
/// opção segura é o match exaustivo.
pub async fn list_crates(
    State(pool): State<PgPool>,
    Query(params): Query<SearchQuery>,
) -> ApiResult<Json<Vec<CrateSummary>>> {
    let (limit, offset) = params.validated();

    let order = match params.sort.as_str() {
        "dependents" => "cd.direct_dependents DESC NULLS LAST",
        "loc" => "cl.rust_loc DESC NULLS LAST",
        "unsafe" => "cl.unsafe_blocks DESC NULLS LAST",
        "name" => "cl.name ASC",
        other => {
            return Err(ApiError::BadRequest(format!("unknown sort: {other}")));
        }
    };

    let pattern = params.q.as_deref().map(|q| format!("%{q}%"));

    let sql = format!(
        r#"
        SELECT
            cl.crate_id, cl.name, cl.version, cl.rust_loc,
            cl.unsafe_blocks, cl.has_build_script, cl.edition, cl.license,
            cd.direct_dependents
        FROM crate_latest cl
        LEFT JOIN crate_dependents cd ON cd.crate_id = cl.crate_id
        WHERE ($1::text IS NULL OR cl.name ILIKE $1)
        ORDER BY {order}
        LIMIT $2 OFFSET $3
        "#
    );

    let rows = sqlx::query_as::<_, CrateSummary>(&sql)
        .bind(pattern)
        .bind(limit)
        .bind(offset)
        .fetch_all(&pool)
        .await?;

    Ok(Json(rows))
}

pub async fn get_crate(
    State(pool): State<PgPool>,
    Path(name): Path<String>,
) -> ApiResult<Json<CrateDetail>> {
    let row = sqlx::query_as::<_, CrateDetail>(
        r#"
        SELECT
            cl.crate_id, cl.name, cl.version, cl.checksum, cl.rust_version,
            a.total_files, a.rust_files, cl.rust_loc,
            cl.unsafe_blocks, a.unsafe_fns, a.unsafe_impls,
            a.extern_blocks, a.macro_rules_count,
            cl.has_build_script, cl.edition, cl.license,
            cd.direct_dependents
        FROM crate_latest cl
        LEFT JOIN blob_analysis a ON a.checksum = cl.checksum
        LEFT JOIN crate_dependents cd ON cd.crate_id = cl.crate_id
        WHERE lower(cl.name) = lower($1)
        "#,
    )
    .bind(&name)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| ApiError::NotFound(format!("crate {name} not found")))?;

    Ok(Json(row))
}

pub async fn get_dependencies(
    State(pool): State<PgPool>,
    Path(name): Path<String>,
) -> ApiResult<Json<Vec<DependencyEdge>>> {
    let rows = sqlx::query_as::<_, DependencyEdge>(
        r#"
        SELECT tc.name, rd.kind, rd.optional
        FROM crate_latest cl
        JOIN resolved_dependencies rd ON rd.version_id = cl.version_id
        JOIN crates tc ON tc.id = rd.target_crate_id
        WHERE lower(cl.name) = lower($1)
        ORDER BY rd.kind, tc.name
        "#,
    )
    .bind(&name)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn get_dependents(
    State(pool): State<PgPool>,
    Path(name): Path<String>,
) -> ApiResult<Json<Vec<DependencyEdge>>> {
    let rows = sqlx::query_as::<_, DependencyEdge>(
        r#"
        SELECT DISTINCT sc.name, rd.kind, rd.optional
        FROM crates target
        JOIN resolved_dependencies rd ON rd.target_crate_id = target.id
        JOIN crate_latest cl ON cl.version_id = rd.version_id
        JOIN crates sc ON sc.id = cl.crate_id
        WHERE lower(target.name) = lower($1)
        ORDER BY sc.name
        LIMIT 500
        "#,
    )
    .bind(&name)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}
