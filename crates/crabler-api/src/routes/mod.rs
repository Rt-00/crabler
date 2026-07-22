pub mod crates;
pub mod graph;
pub mod stats;

use axum::routing::get;
use axum::Router;
use metrics_exporter_prometheus::PrometheusHandle;
use sqlx::PgPool;
use tower_http::compression::CompressionLayer;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

pub fn router(pool: PgPool, metrics: PrometheusHandle) -> Router {
    Router::new()
        .route("/health", get(stats::health))
        .route(
            "/metrics",
            get(move || std::future::ready(metrics.render())),
        )
        .route("/api/stats", get(stats::stats))
        .route("/api/crates", get(crates::list_crates))
        .route("/api/crates/{name}", get(crates::get_crate))
        .route(
            "/api/crates/{name}/dependencies",
            get(crates::get_dependencies),
        )
        .route("/api/crates/{name}/dependents", get(crates::get_dependents))
        .route("/api/graph/{name}", get(graph::neighborhood))
        .layer(axum::middleware::from_fn(crate::metrics::track))
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
        // CORS aberto porque a API serve apenas dados públicos derivados
        // do registry e não tem autenticação nem estado por usuário.
        .layer(CorsLayer::new().allow_origin(Any).allow_methods(Any))
        .with_state(pool)
}
