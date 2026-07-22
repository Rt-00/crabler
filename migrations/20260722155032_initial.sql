-- Crates: uma linha por nome único no registry.
CREATE TABLE crates (
    id              BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name            TEXT NOT NULL UNIQUE,
    first_seen_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_seen_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Versões: relação 1:N com crates. checksum é o sha256 do .crate publicado,
-- usado como chave natural para deduplicação de download.
CREATE TABLE crate_versions (
    id              BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    crate_id        BIGINT NOT NULL REFERENCES crates(id) ON DELETE CASCADE,
    version         TEXT NOT NULL,
    checksum        TEXT NOT NULL,
    yanked          BOOLEAN NOT NULL DEFAULT false,
    rust_version    TEXT,
    features        JSONB NOT NULL DEFAULT '{}'::jsonb,
    raw_index_entry JSONB NOT NULL,
    ingested_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (crate_id, version)
);

CREATE INDEX idx_crate_versions_crate_id ON crate_versions (crate_id);
CREATE INDEX idx_crate_versions_checksum ON crate_versions (checksum);
-- GIN para consultas sobre feature flags arbitrárias sem schema fixo.
CREATE INDEX idx_crate_versions_features ON crate_versions USING GIN (features);

-- Dependências declaradas: aresta do grafo. Guardamos o nome-alvo como texto
-- porque o crate alvo pode ainda não ter sido ingerido (ordem do index não garante).
CREATE TABLE crate_dependencies (
    id                  BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    version_id          BIGINT NOT NULL REFERENCES crate_versions(id) ON DELETE CASCADE,
    target_crate_name   TEXT NOT NULL,
    req                 TEXT NOT NULL,
    kind                TEXT NOT NULL,   -- normal | build | dev
    optional            BOOLEAN NOT NULL DEFAULT false,
    default_features    BOOLEAN NOT NULL DEFAULT true,
    features            TEXT[] NOT NULL DEFAULT '{}'
);

CREATE INDEX idx_deps_version_id ON crate_dependencies (version_id);
CREATE INDEX idx_deps_target ON crate_dependencies (target_crate_name);

-- Checkpoint do crawler: permite retomar de onde parou após falha.
CREATE TABLE crawl_state (
    key         TEXT PRIMARY KEY,
    value       JSONB NOT NULL,
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);