-- Resultado da análise de um blob. Chave é o checksum, não a versão:
-- se dois crates publicaram bytes idênticos, a análise é a mesma.
CREATE TABLE blob_analysis (
    checksum            TEXT PRIMARY KEY REFERENCES crate_blobs(checksum) ON DELETE CASCADE,
    analyzer_version    INT NOT NULL,
    total_files         INT NOT NULL,
    rust_files          INT NOT NULL,
    total_loc           BIGINT NOT NULL,
    rust_loc            BIGINT NOT NULL,
    unsafe_blocks       INT NOT NULL,
    unsafe_fns          INT NOT NULL,
    unsafe_impls        INT NOT NULL,
    extern_blocks       INT NOT NULL,
    macro_rules_count   INT NOT NULL,
    proc_macro_count    INT NOT NULL,
    has_build_script    BOOLEAN NOT NULL,
    build_script_loc    INT,
    edition             TEXT,
    license             TEXT,
    parse_failures      INT NOT NULL DEFAULT 0,
    analyzed_at         TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- analyzer_version permite reanalisar quando as regras mudam, sem
-- precisar apagar a tabela: basta filtrar por versão antiga na fila.
CREATE INDEX idx_blob_analysis_version ON blob_analysis (analyzer_version);
CREATE INDEX idx_blob_analysis_unsafe ON blob_analysis (unsafe_blocks) WHERE unsafe_blocks > 0;

-- Fila de análise, mesmo padrão da de download.
CREATE TYPE analysis_status AS ENUM ('pending', 'in_progress', 'done', 'failed');

CREATE TABLE analysis_queue (
    checksum    TEXT PRIMARY KEY REFERENCES crate_blobs(checksum) ON DELETE CASCADE,
    status      analysis_status NOT NULL DEFAULT 'pending',
    attempts    INT NOT NULL DEFAULT 0,
    last_error  TEXT,
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_analysis_queue_pending
    ON analysis_queue (checksum)
    WHERE status IN ('pending', 'failed');