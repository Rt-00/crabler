use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct CrateSummary {
    pub crate_id: i64,
    pub name: String,
    pub version: String,
    pub rust_loc: Option<i64>,
    pub unsafe_blocks: Option<i32>,
    pub has_build_script: Option<bool>,
    pub edition: Option<String>,
    pub license: Option<String>,
    pub direct_dependents: Option<i64>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct CrateDetail {
    pub crate_id: i64,
    pub name: String,
    pub version: String,
    pub checksum: String,
    pub rust_version: Option<String>,
    pub total_files: Option<i32>,
    pub rust_files: Option<i32>,
    pub rust_loc: Option<i64>,
    pub unsafe_blocks: Option<i32>,
    pub unsafe_fns: Option<i32>,
    pub unsafe_impls: Option<i32>,
    pub extern_blocks: Option<i32>,
    pub macro_rules_count: Option<i32>,
    pub has_build_script: Option<bool>,
    pub edition: Option<String>,
    pub license: Option<String>,
    pub direct_dependents: Option<i64>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct DependencyEdge {
    pub name: String,
    pub kind: String,
    pub optional: bool,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct GraphNode {
    pub id: String,
    pub rust_loc: Option<i64>,
    pub unsafe_blocks: Option<i32>,
    pub dependents: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct GraphResponse {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdgeOut>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct GraphEdgeOut {
    pub source: String,
    pub target: String,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Stats {
    pub crates: i64,
    pub versions: i64,
    pub analyzed_blobs: i64,
    pub resolved_edges: i64,
    pub orphan_edges: i64,
    pub total_rust_loc: Option<i64>,
    pub total_unsafe_blocks: Option<i64>,
}

fn default_limit() -> i64 {
    50
}


#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default = "default_sort")]
    pub sort: String,
    #[serde(default = "default_limit")]
    pub limit: i64,
    #[serde(default)]
    pub offset: i64,
}

impl SearchQuery {
    pub fn validated(&self) -> (i64, i64) {
        (self.limit.clamp(1, 200), self.offset.max(0))
    }
}

fn default_sort() -> String {
    "dependents".to_string()
}
