use serde::{Deserialize, Serialize};

/// Incrementar quando as regras de análise mudarem. Blobs analisados
/// com uma versão anterior podem então ser reenfileirados seletivamente.
pub const ANALYZER_VERSION: i32 = 1;

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Metrics {
    pub total_files: i32,
    pub rust_files: i32,
    pub total_loc: i64,
    pub rust_loc: i64,
    pub unsafe_blocks: i32,
    pub unsafe_fns: i32,
    pub unsafe_impls: i32,
    pub extern_blocks: i32,
    pub macro_rules_count: i32,
    pub proc_macro_count: i32,
    pub has_build_script: bool,
    pub build_script_loc: Option<i32>,
    pub edition: Option<String>,
    pub license: Option<String>,
    pub parse_failures: i32,
}

/// Conta linhas não vazias e não comentadas. Deliberadamente simples:
/// não tenta lidar com comentários de bloco aninhados ou strings
/// multilinha, porque o custo de acertar isso não se paga para uma
/// métrica agregada sobre centenas de milhares de crates.
pub fn count_loc(source: &str) -> i64 {
    source
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("//"))
        .count() as i64
}
