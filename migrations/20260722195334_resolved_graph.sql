-- Add migration script here
-- Arestas resolvidas: target_crate_name virou FK real. Separada de
-- crate_dependencies porque aquela é dado bruto do index e esta é
-- produto do ETL — reconstruível, descartável, e com ciclo de vida
-- diferente.
CREATE TABLE resolved_dependencies (
    version_id          BIGINT NOT NULL REFERENCES crate_versions(id) ON DELETE CASCADE,
    target_crate_id     BIGINT NOT NULL REFERENCES crates(id) ON DELETE CASCADE,
    kind                TEXT NOT NULL,
    optional            BOOLEAN NOT NULL,
    PRIMARY KEY (version_id, target_crate_id, kind)
);

CREATE INDEX idx_resolved_target ON resolved_dependencies (target_crate_id);

-- Arestas que não resolveram: alvo não existe no registry. Guardar
-- explicitamente em vez de descartar — a taxa de órfãs é ela própria
-- um sinal (typos, crates removidos, deps de git/path).
CREATE TABLE orphan_dependencies (
    version_id          BIGINT NOT NULL REFERENCES crate_versions(id) ON DELETE CASCADE,
    target_crate_name   TEXT NOT NULL,
    kind                TEXT NOT NULL,
    PRIMARY KEY (version_id, target_crate_name, kind)
);

-- Snapshot por crate da versão mais recente não-yanked, com métricas.
-- Materializada porque a query subjacente faz três joins e um
-- DISTINCT ON sobre a tabela maior; refazer isso a cada consulta
-- analítica não escala.
CREATE MATERIALIZED VIEW crate_latest AS
SELECT DISTINCT ON (c.id)
    c.id                AS crate_id,
    c.name,
    cv.id               AS version_id,
    cv.version,
    cv.checksum,
    cv.rust_version,
    a.rust_loc,
    a.unsafe_blocks,
    a.unsafe_fns,
    a.extern_blocks,
    a.has_build_script,
    a.edition,
    a.license,
    cv.ingested_at
FROM crates c
JOIN crate_versions cv ON cv.crate_id = c.id AND NOT cv.yanked
LEFT JOIN blob_analysis a ON a.checksum = cv.checksum
-- string_to_array com cast numérico ordena semver corretamente para
-- os casos comuns; pre-releases caem no fim, que é o desejado aqui.
ORDER BY c.id, string_to_array(regexp_replace(cv.version, '[^0-9.].*$', ''), '.')::int[] DESC NULLS LAST;

CREATE UNIQUE INDEX idx_crate_latest_crate_id ON crate_latest (crate_id);
CREATE INDEX idx_crate_latest_name ON crate_latest (name);

-- Grau de entrada: quantos crates distintos dependem de cada alvo.
CREATE MATERIALIZED VIEW crate_dependents AS
SELECT
    rd.target_crate_id  AS crate_id,
    count(DISTINCT cv.crate_id) FILTER (WHERE rd.kind = 'normal')  AS direct_dependents,
    count(DISTINCT cv.crate_id) FILTER (WHERE rd.kind = 'dev')     AS dev_dependents,
    count(DISTINCT cv.crate_id) FILTER (WHERE rd.kind = 'build')   AS build_dependents,
    count(DISTINCT cv.crate_id)                                    AS total_dependents
FROM resolved_dependencies rd
JOIN crate_versions cv ON cv.id = rd.version_id
GROUP BY rd.target_crate_id;

CREATE UNIQUE INDEX idx_crate_dependents_crate_id ON crate_dependents (crate_id);