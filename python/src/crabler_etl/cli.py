import logging

import typer
from rich.console import Console
from rich.table import Table

from . import graph, resolve

app = typer.Typer(help="crabler ETL pipeline")
console = Console()

logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(message)s")


@app.command()
def resolve_deps() -> None:
    """Resolve dependency names into foreign keys."""
    resolved, orphans = resolve.resolve_edges()
    console.print(f"[green]resolved[/] {resolved}  [yellow]orphans[/] {orphans}")


@app.command()
def refresh() -> None:
    """Refresh materialized views."""
    resolve.refresh_views()
    console.print("[green]views refreshed[/]")


@app.command()
def centrality(top: int = 30, kind: str = "normal") -> None:
    """Report the most structurally central crates."""
    g = graph.load_graph(kind)
    df = graph.centrality_report(g, top)

    if g.number_of_nodes() == 0:
        console.print("[yellow]graph is empty — run the crawler and resolve-deps first[/]")
        raise typer.Exit(1)

    table = Table(title=f"Top {top} crates by PageRank ({kind} deps)")
    table.add_column("crate", style="cyan")
    table.add_column("pagerank", justify="right")
    table.add_column("dependents", justify="right")
    table.add_column("dependencies", justify="right")

    for row in df.iter_rows(named=True):
        table.add_row(
            row["crate"],
            f"{row['pagerank']:.6f}",
            str(row["in_degree"]),
            str(row["out_degree"]),
        )

    console.print(table)


@app.command()
def cycles(limit: int = 20) -> None:
    """Detect cycles in the dependency graph."""
    g = graph.load_graph()
    found = graph.find_cycles(g, limit)
    if not found:
        console.print("[green]no cycles found[/]")
        return
    for c in found:
        console.print(" -> ".join(c))


@app.command()
def run_all() -> None:
    """Full ETL pass: resolve, then refresh."""
    resolve.resolve_edges()
    resolve.refresh_views()
    console.print("[green]etl complete[/]")


if __name__ == "__main__":
    app()
