use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Uma linha do arquivo de index de um crate. O sparse index serve
/// NDJSON: uma linha por versão publicada, em ordem de publicação.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexEntry {
    pub name: String,
    pub vers: String,
    pub deps: Vec<IndexDependency>,
    /// sha256 hex do arquivo .crate. Chave natural para dedup de download.
    pub cksum: String,
    #[serde(default)]
    pub features: BTreeMap<String, Vec<String>>,
    pub yanked: bool,
    #[serde(default)]
    pub links: Option<String>,
    #[serde(default)]
    pub rust_version: Option<String>,
    /// Versão do schema do index. Entradas antigas não têm este campo.
    #[serde(default)]
    pub v: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexDependency {
    pub name: String,
    pub req: String,
    #[serde(default)]
    pub features: Vec<String>,
    pub optional: bool,
    pub default_features: bool,
    #[serde(default)]
    pub target: Option<String>,
    pub kind: DependencyKind,
    /// Presente quando a dependência foi renomeada via `package = "..."`.
    #[serde(default)]
    pub package: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DependencyKind {
    Normal,
    Build,
    Dev,
}

impl DependencyKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Build => "build",
            Self::Dev => "dev",
        }
    }
}

/// Constrói o caminho de um crate no sparse index.
///
/// O layout usa buckets por comprimento do nome para evitar diretórios
/// com centenas de milhares de arquivos:
///   1 char  -> 1/{name}
///   2 chars -> 2/{name}
///   3 chars -> 3/{first}/{name}
///   4+      -> {first2}/{next2}/{name}
///
/// Nomes são sempre lowercase no path, mesmo que o crate use maiúsculas.
pub fn index_path(name: &str) -> String {
    let lower = name.to_lowercase();
    match lower.len() {
        0 => unreachable!("crate names are never empty"),
        1 => format!("1/{lower}"),
        2 => format!("2/{lower}"),
        3 => format!("3/{}/{}", &lower[0..1], lower),
        _ => format!("{}/{}/{}", &lower[0..2], &lower[2..4], lower),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_path_buckets_by_name_length() {
        assert_eq!(index_path("a"), "1/a");
        assert_eq!(index_path("ab"), "2/ab");
        assert_eq!(index_path("abc"), "3/a/abc");
        assert_eq!(index_path("serde"), "se/rd/serde");
        assert_eq!(index_path("tokio"), "to/ki/tokio");
    }

    #[test]
    fn index_path_lowercases_names() {
        assert_eq!(index_path("Inflector"), "in/fl/inflector");
    }

    #[test]
    fn parses_entry_without_optional_fields() {
        let line =
            r#"{"name":"foo","vers":"0.1.0","deps":[],"cksum":"abc","features":{},"yanked":false}"#;
        let entry: IndexEntry = serde_json::from_str(line).unwrap();
        assert_eq!(entry.name, "foo");
        assert!(entry.rust_version.is_none());
        assert!(entry.v.is_none());
    }
}
