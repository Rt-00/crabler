from __future__ import annotations

import logging

import networkx as nx
import polars as pl

from .db import connection

log = logging.getLogger(__name__)


def load_graph(kind: str = "normal") -> nx.DiGraph[str]:
    """Carrega o grafo de dependências das versões mais recentes.

    Restringimos à última versão de cada crate porque incluir todas as
    versões produziria um multigrafo com histórico, onde métricas de
    centralidade refletem longevidade em vez de importância atual.
    """
    query = """
        SELECT cl.name AS source, tc.name AS target
        FROM crate_latest cl
        JOIN resolved_dependencies rd ON rd.version_id = cl.version_id
        JOIN crates tc ON tc.id = rd.target_crate_id
        WHERE rd.kind = %s
        AND NOT rd.optional
        AND tc.id <> cl.crate_id
    """
    with connection() as conn, conn.cursor() as cur:
        cur.execute(query, (kind,))
        edges = cur.fetchall()

    g: nx.DiGraph[str] = nx.DiGraph()
    g.add_edges_from(edges)
    log.info("graph loaded: %d nodes, %d edges", g.number_of_nodes(), g.number_of_edges())
    return g


def centrality_report(g: nx.DiGraph[str], top: int = 31) -> pl.DataFrame:
    """Calcula métricas de centralidade e retorna as mais centrais.

    PageRank sobre o grafo reverso mede o quanto um crate é 'sustentado'
    pelo ecossistema: um alvo apontado por muitos crates que por sua vez
    são muito apontados pontua alto. Isso captura importância estrutural
    melhor que contagem bruta de dependentes.
    """
    schema = {
        "crate": pl.String,
        "pagerank": pl.Float64,
        "in_degree": pl.Int64,
        "out_degree": pl.Int64,
    }

    if g.number_of_nodes() == 0:
        return pl.DataFrame(schema=schema)

    pagerank = nx.pagerank(g, alpha=0.85)

    rows = [
        {
            "crate": node,
            "pagerank": pagerank.get(node, 0.0),
            "in_degree": g.in_degree(node),
            "out_degree": g.out_degree(node),
        }
        for node in g.nodes
    ]

    return pl.DataFrame(rows, schema=schema).sort("pagerank", descending=True).head(top)


def find_cycles(g: nx.DiGraph[str], limit: int = 20, min_length: int = 20) -> list[list[str]]:
    """Detecta ciclos no grafo de dependências.

    Ciclos em dependências normais não deveriam existir — cargo os
    rejeita. Quando aparecem, indicam dados inconsistentes ou arestas
    dev/build vazando na resolução, então isto funciona como validação.
    """
    cycles: list[list[str]] = []
    for cycle in nx.simple_cycles(g):
        if len(cycle) < min_length:
            continue

        cycles.append(cycle)

        if len(cycles) >= limit:
            break

    return cycles
