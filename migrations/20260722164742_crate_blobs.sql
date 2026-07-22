-- Blobs baixados. A chave é o checksum, não (crate, version): crates
-- distintos podem publicar tarballs byte-idênticos, e não queremos
-- armazenar o mesmo conteúdo duas vezes.
CREATE TABLE crate_blobs (
    checksum        TEXT PRIMARY KEY,
    size_bytes      BIGINT NOT NULL,
    storage_path    TEXT NOT NULL,
    downloaded_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Fila de download com estado explícito, para retomada após falha.
CREATE TYPE download_status AS ENUM ('pending', 'in_progress', 'done', 'failed', 'skipped');

CREATE TABLE download_queue (
    version_id      BIGINT PRIMARY KEY REFERENCES crate_versions(id) ON DELETE CASCADE,
    status          download_status NOT NULL DEFAULT 'pending',
    attempts        INT NOT NULL DEFAULT 0,
    last_error      TEXT,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Índice parcial: só as linhas pendentes importam para o claim da fila,
-- e elas são uma fração pequena do total em regime estacionário.
CREATE INDEX idx_download_queue_pending
    ON download_queue (version_id)
    WHERE status IN ('pending', 'failed');