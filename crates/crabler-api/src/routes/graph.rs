use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;
use sqlx::PgPool;

use crate::error::ApiResult;
use crate::models::{GraphEdgeOut, GraphNode, GraphResponse};

#[derive(Debug, Deserialize)]
pub struct NeighborhoodQuery {
    #[serde(default = "default_depth")]
    pub depth: i32,
}

fn default_depth() -> i32 {
    2
}

/// Subgrafo ao redor de um crate, até `depth` saltos.
///
/// A travessia é um CTE recursivo em vez de N round-trips: expandir
/// dois níveis a partir do cliente exigiria uma query por nó
/// descoberto. A profundidade é limitada a 3 porque o fan-out do grafo
/// de dependências é alto o bastante para que o nível 4 já retorne
/// uma fração significativa do registry.
pub async fn neighborhood(
    State(pool): State<PgPool>,
    Path(name): Path<String>,
    Query(params): Query<NeighborhoodQuery>,
) -> ApiResult<Json<GraphResponse>> {
    let depth = params.depth.clamp(1, 3);

    let edges = sqlx::query_as::<_, GraphEdgeOut>(
        r#"
        WITH RECURSIVE walk AS (
            SELECT cl.crate_id, cl.name, 0 AS level
            FROM crate_latest cl
            WHERE lower(cl.name) = lower($1)

            UNION

            SELECT tc.id, tc.name, w.level + 1
            FROM walk w
            JOIN crate_latest cl ON cl.crate_id = w.crate_id
            JOIN resolved_dependencies rd ON rd.version_id = cl.version_id
            JOIN crates tc ON tc.id = rd.target_crate_id
            WHERE w.level < $2 AND rd.kind = 'normal' AND NOT rd.optional
        )
        SELECT DISTINCT w.name AS source, tc.name AS target
        FROM walk w
        JOIN crate_latest cl ON cl.crate_id = w.crate_id
        JOIN resolved_dependencies rd ON rd.version_id = cl.version_id
        JOIN crates tc ON tc.id = rd.target_crate_id
        WHERE rd.kind = 'normal'
          AND NOT rd.optional
          AND tc.id IN (SELECT crate_id FROM walk)
          AND tc.id <> w.crate_id
        LIMIT 2000
        "#,
    )
    .bind(&name)
    .bind(depth)
    .fetch_all(&pool)
    .await?;

    // Nós são derivados das arestas para garantir que o grafo devolvido
    // seja consistente: nenhum nó órfão, nenhuma aresta pendurada.
    let mut names: Vec<String> = edges
        .iter()
        .flat_map(|e| [e.source.clone(), e.target.clone()])
        .collect();
    names.sort();
    names.dedup();

    let nodes = sqlx::query_as::<_, GraphNode>(
        r#"
        SELECT cl.name AS id, cl.rust_loc, cl.unsafe_blocks,
               cd.direct_dependents AS dependents
        FROM crate_latest cl
        LEFT JOIN crate_dependents cd ON cd.crate_id = cl.crate_id
        WHERE cl.name = ANY($1)
        "#,
    )
    .bind(&names)
    .fetch_all(&pool)
    .await?;

    Ok(Json(GraphResponse { nodes, edges }))
}
