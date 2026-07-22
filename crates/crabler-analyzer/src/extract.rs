use crate::metrics::{count_loc, Metrics};
use crate::visitor::UnsafeCounter;
use anyhow::{Context, Result};
use flate2::read::GzDecoder;
use std::io::Read;
use std::path::Path;
use syn::visit::Visit;
use tar::Archive;

/// Analisa um tarball .crate sem extraí-lo para disco.
///
/// A operação é síncrona e CPU-bound; o caller deve rodá-la em
/// spawn_blocking. Descompactar em memória evita I/O de escrita e
/// limpeza de diretórios temporários para centenas de milhares de
/// arquivos.
pub fn analyze_tarball(path: &Path) -> Result<Metrics> {
    let file =
        std::fs::File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let decoder = GzDecoder::new(file);
    let mut archive = Archive::new(decoder);

    let mut m = Metrics::default();
    let mut counter = UnsafeCounter::default();

    for entry in archive.entries()? {
        let mut entry = entry?;
        let header_path = entry.path()?.to_path_buf();

        if !entry.header().entry_type().is_file() {
            continue;
        }

        m.total_files += 1;

        // O tarball tem um diretório raiz `{name}-{version}/`. Removemos
        // para que os caminhos fiquem relativos à raiz do crate.
        let rel: std::path::PathBuf = header_path.components().skip(1).collect();
        let rel_str = rel.to_string_lossy().to_string();

        // Arquivos grandes são quase sempre dados embutidos, não código.
        // 4 MB corta esses casos sem excluir fontes legítimas.
        const MAX_FILE: u64 = 4 * 1024 * 1024;
        if entry.header().size().unwrap_or(0) > MAX_FILE {
            continue;
        }

        let mut contents = String::new();
        // Fontes não-UTF8 existem e não são analisáveis; contam como
        // arquivo mas não como código.
        if entry.read_to_string(&mut contents).is_err() {
            continue;
        }

        let loc = count_loc(&contents);
        m.total_loc += loc;

        if rel_str == "Cargo.toml" {
            apply_manifest(&mut m, &contents);
            continue;
        }

        if rel.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }

        m.rust_files += 1;
        m.rust_loc += loc;

        if rel_str == "build.rs" {
            m.has_build_script = true;
            m.build_script_loc = Some(loc as i32);
        }

        match syn::parse_file(&contents) {
            Ok(ast) => counter.visit_file(&ast),
            // Fontes que não parseiam são esperadas: sintaxe nightly,
            // arquivos de teste com erros propositais, edições antigas.
            // Contamos e seguimos em vez de invalidar o crate inteiro.
            Err(_) => m.parse_failures += 1,
        }
    }

    m.unsafe_blocks = counter.unsafe_blocks;
    m.unsafe_fns = counter.unsafe_fns;
    m.unsafe_impls = counter.unsafe_impls;
    m.extern_blocks = counter.extern_blocks;
    m.macro_rules_count = counter.macro_rules_count;

    Ok(m)
}

/// Extrai edition, license e detecção de proc-macro do manifesto.
fn apply_manifest(m: &mut Metrics, contents: &str) {
    let Ok(value) = contents.parse::<toml::Value>() else {
        m.parse_failures += 1;
        return;
    };

    if let Some(pkg) = value.get("package") {
        m.edition = pkg
            .get("edition")
            .and_then(|v| v.as_str())
            .map(str::to_string);

        m.license = pkg
            .get("license")
            .and_then(|v| v.as_str())
            .or_else(|| pkg.get("license-file").and_then(|v| v.as_str()))
            .map(str::to_string);

        if pkg.get("build").is_some() {
            m.has_build_script = true;
        }
    }

    // `[lib] proc-macro = true` é a única forma de declarar um proc macro.
    if value
        .get("lib")
        .and_then(|l| l.get("proc-macro"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        m.proc_macro_count = 1;
    }
}
