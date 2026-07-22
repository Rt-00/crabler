# crabler

A crawling and static-analysis pipeline over the crates.io registry.

crabler ingests the registry index, downloads every published tarball,
parses the Rust source inside it, and turns the result into a queryable
dependency graph with per-crate structural metrics.

## What it measures

| metric | source |
|---|---|
| unsafe blocks, functions, impls | `syn` AST traversal |
| extern blocks, macro_rules, proc macros | `syn` AST traversal |
| lines of code, file counts | tarball contents |
| edition, license, build scripts | `Cargo.toml` |
| dependency edges by kind | registry index |
| structural centrality | PageRank over the resolved graph |

## Architecture

```
crates.io sparse index ──┐
                         ├──> crabler-crawler (Rust) ──> Postgres
crates.io db-dump ───────┘         │
                                   ├──> content-addressed blob store
                                   ▼
                          crabler-analyzer (Rust)
                                   │  syn AST traversal
                                   ▼
                          crabler-etl (Python)
                                   │  graph resolution, materialized views
                                   ▼
                          crabler-api (Rust/axum) ──> web (React/Vite)
```

Each stage is independently resumable. Queues use `FOR UPDATE SKIP
LOCKED`, so any stage can be run from multiple workers against the same
database without coordination.

## Stack

Rust (tokio, axum, sqlx, syn), Python (polars, networkx, psycopg),
PostgreSQL, TypeScript (React, Vite, d3-force), Nix.

## Getting started

Requires Nix with flakes enabled and a container runtime for Postgres.

```bash
nix develop            # rust, python/uv, node, sqlx-cli
podman-compose up -d   # postgres, prometheus, grafana
sqlx migrate run
```

`DATABASE_URL` is set by the dev shell; every binary also accepts it as
a flag.

## Usage

The pipeline is four stages. Each one is idempotent and resumable —
interrupt it and run it again, it picks up where it left off.

### 1. Crawl the registry

```bash
# ingest metadata for the 3,000 most-downloaded crates
cargo run -p crabler-crawler -- index --limit 3000

# or full registry coverage via the crates.io db-dump
cargo run -p crabler-crawler -- index --full

# queue every known version, then download the tarballs
cargo run -p crabler-crawler -- enqueue
cargo run -p crabler-crawler -- download
```

Downloads are rate-limited and parallel; tune with `--rate-limit`
(requests/s, default 20) and `--concurrency` (in-flight requests,
default 16). Blobs land under `./data/blobs` (`--blob-root` or
`CRABLER_BLOB_ROOT` to change). `download --max-batches N` stops after
N batches instead of draining the queue — useful for a bounded test
run.

### 2. Analyze the source

```bash
cargo run -p crabler-analyzer -- enqueue
cargo run -p crabler-analyzer -- run
```

Analysis is CPU-bound and defaults to one worker per core
(`--parallelism` to override). Multiple analyzer processes can run
against the same database.

### 3. Resolve the graph

```bash
cd python
uv run crabler-etl run-all      # resolve-deps + refresh, in order
```

Or the individual steps and reports:

```bash
uv run crabler-etl resolve-deps          # textual dep names -> edges
uv run crabler-etl refresh               # materialized views
uv run crabler-etl centrality --top 30   # PageRank ranking
uv run crabler-etl cycles --limit 20     # dependency cycles
```

### 4. Query the results

```bash
cargo run -p crabler-api        # listens on 0.0.0.0:3000 (--bind / CRABLER_BIND)
cd web && npm run dev           # interactive graph UI on :5173
```

| endpoint | description |
|---|---|
| `GET /api/stats` | corpus-wide totals |
| `GET /api/crates` | list crates — `q` (name filter), `sort` (`dependents`, `loc`, `unsafe`, `name`), `limit`, `offset` |
| `GET /api/crates/{name}` | metrics for one crate |
| `GET /api/crates/{name}/dependencies` | outgoing edges |
| `GET /api/crates/{name}/dependents` | incoming edges |
| `GET /api/graph/{name}` | neighborhood subgraph — `depth` (default 2) |
| `GET /health` | liveness |
| `GET /metrics` | Prometheus |

```bash
# the ten most unsafe-dense crates in the corpus
curl 'localhost:3000/api/crates?sort=unsafe&limit=10'

# what sits two hops around serde
curl 'localhost:3000/api/graph/serde?depth=2'
```

The database is also meant to be queried directly — see [Sample
findings](#sample-findings).

## Design notes

**Sparse index over git clone.** The registry index is available as a
git repository and over HTTP. The HTTP variant drops the libgit2
dependency, avoids cloning history the pipeline never reads, and
parallelises. The tradeoff is one request per crate, which is why rate
limiting is explicit.

**Content-addressed storage.** Tarballs are keyed by their sha256, not
by crate and version. Identical bytes published under different names
are stored and analysed once. Downloads stream to a `.part` file and
are renamed only after the checksum verifies, so a crash cannot leave a
truncated file that a later run treats as complete.

**AST parsing over text matching.** Counting `unsafe` with a regex
matches comments, string literals, and identifiers. Across this many
crates the noise would swamp the signal, so every file is parsed with
`syn`. Files that fail to parse are counted as a metric rather than
discarding the crate.

**Resolution runs in SQL.** Turning textual dependency names into
foreign keys is a hash join the planner already knows how to do.
Pulling the edges into Python to look them up in a dictionary would
move tens of millions of rows across the wire twice.

**Unresolvable edges are recorded.** A dependency whose target is
absent from the corpus means a git dependency, a path dependency, a
removed crate, or a name outside the crawled subset. The rate at which
these occur is a measurement, not noise to discard.

## Sample findings

Numbers below come from a run over the 3,000 most-downloaded crates.

```sql
-- unsafe density among substantial crates
SELECT c.name, a.unsafe_blocks, a.rust_loc,
       round(a.unsafe_blocks::numeric * 1000 / NULLIF(a.rust_loc, 0), 2) AS per_kloc
FROM blob_analysis a
JOIN crate_versions cv ON cv.checksum = a.checksum
JOIN crates c ON c.id = cv.crate_id
WHERE a.rust_loc > 500
ORDER BY per_kloc DESC LIMIT 10;
```

## Observability

The API exposes Prometheus metrics at `/metrics`, labelled by matched
route rather than raw path to keep cardinality bounded. Grafana runs at
`localhost:3001`.

## License

MIT
