import pytest

from crabler_etl.db import connection


@pytest.fixture
def conn():
    with connection() as c:
        yield c
        c.rollback()


def test_self_dependencies_are_version_bridges(conn):
    """Auto-dependências existem, mas apenas como facades de compatibilidade.

    Um crate pode depender de si mesmo quando uma versão antiga delega
    para a nova (rand 0.3 -> rand ^0.4). O que não pode existir é um
    crate dependendo da própria major line, que seria um ciclo real.
    """
    with conn.cursor() as cur:
        cur.execute("""
            SELECT c.name, cv.version, d.req
            FROM resolved_dependencies rd
            JOIN crate_versions cv ON cv.id = rd.version_id
            JOIN crates c ON c.id = cv.crate_id
            JOIN crate_dependencies d ON d.version_id = rd.version_id
                AND lower(d.target_crate_name) = lower(c.name)
            WHERE cv.crate_id = rd.target_crate_id AND rd.kind = 'normal'
        """)
        rows = cur.fetchall()

    for name, version, req in rows:
        own_major = _major_minor(version)
        req_major = _major_minor(req.lstrip("^~>=< "))
        assert own_major != req_major, (
            f"{name} {version} depends on itself at {req} (same major line)"
        )


def _major_minor(v: str) -> tuple[int, int]:
    parts = v.split("-")[0].split(".")
    major = int(parts[0]) if parts[0].isdigit() else 0
    minor = int(parts[1]) if len(parts) > 1 and parts[1].isdigit() else 0
    return (major, 0) if major > 0 else (0, minor)


def test_self_dependency_rate_is_low(conn):
    with conn.cursor() as cur:
        cur.execute("""
            SELECT count(*) FROM resolved_dependencies rd
            JOIN crate_versions cv ON cv.id = rd.version_id
            WHERE cv.crate_id = rd.target_crate_id AND rd.kind = 'normal'
        """)
        self_deps = cur.fetchone()[0]
        cur.execute("SELECT count(*) FROM resolved_dependencies WHERE kind = 'normal'")
        total = cur.fetchone()[0]
    assert self_deps / total < 0.001


def test_orphan_rate_is_reasonable(conn):
    """Órfãs existem (deps de git/path), mas não devem dominar."""
    with conn.cursor() as cur:
        cur.execute("SELECT count(*) FROM resolved_dependencies")
        resolved = cur.fetchone()[0]
        cur.execute("SELECT count(*) FROM orphan_dependencies")
        orphans = cur.fetchone()[0]

    if resolved == 0:
        pytest.skip("no data ingested")

    assert orphans / (resolved + orphans) < 0.15
