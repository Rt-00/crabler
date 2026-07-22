import logging

from .db import connection

log = logging.getLogger(__name__)

# Resolução em SQL puro. A tentação é carregar as arestas em Python,
# fazer o lookup num dict e reinserir; isso transferiria dezenas de
# milhões de linhas em ambas as direções para uma operação que o
# planner resolve com um hash join sobre um índice existente.
RESOLVE_SQL = """
INSERT INTO resolved_dependencies (version_id, target_crate_id, kind, optional)
SELECT DISTINCT ON (d.version_id, c.id, d.kind)
    d.version_id, c.id, d.kind, d.optional
FROM crate_dependencies d
JOIN crates c ON lower(c.name) = lower(d.target_crate_name)
ON CONFLICT (version_id, target_crate_id, kind) DO NOTHING
"""

ORPHAN_SQL = """
INSERT INTO orphan_dependencies (version_id, target_crate_name, kind)
SELECT DISTINCT d.version_id, d.target_crate_name, d.kind
FROM crate_dependencies d
LEFT JOIN crates c ON lower(c.name) = lower(d.target_crate_name)
WHERE c.id IS NULL
ON CONFLICT DO NOTHING
"""


def resolve_edges() -> tuple[int, int]:
    """Resolve nomes textuais de dependência em foreign keys.

    Idempotente: rodar de novo após um novo crawl adiciona apenas as
    arestas novas.
    """
    with connection() as conn, conn.cursor() as cur:
        # Case-insensitive porque o registry normaliza nomes para
        # lowercase no index mas preserva o case original no manifesto.
        cur.execute(RESOLVE_SQL)
        resolved = cur.rowcount

        cur.execute(ORPHAN_SQL)
        orphans = cur.rowcount

        conn.commit()

    log.info("resolved %d edges, %d orphans", resolved, orphans)
    return resolved, orphans


def refresh_views() -> None:
    """Atualiza as materialized views.

    CONCURRENTLY exige o índice único que cada view declara e permite
    leituras durante o refresh. Sem isso a view fica bloqueada por
    minutos, o que inviabiliza servir consultas enquanto o pipeline roda.
    """
    for view in ("crate_latest", "crate_dependents"):
        with connection() as conn, conn.cursor() as cur:
            log.info("refreshing %s", view)
            cur.execute(f"REFRESH MATERIALIZED VIEW CONCURRENTLY {view}")
            conn.commit()
