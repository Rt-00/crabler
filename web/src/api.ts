export interface CrateSummary {
  crate_id: number;
  name: string;
  version: string;
  rust_loc: number | null;
  unsafe_blocks: number | null;
  has_build_script: boolean | null;
  edition: string | null;
  license: string | null;
  direct_dependents: number | null;
}

export interface CrateDetail extends CrateSummary {
  checksum: string;
  rust_version: string | null;
  total_files: number | null;
  rust_files: number | null;
  unsafe_fns: number | null;
  unsafe_impls: number | null;
  extern_blocks: number | null;
  macro_rules_count: number | null;
}

export interface Stats {
  crates: number;
  versions: number;
  analyzed_blobs: number;
  resolved_edges: number;
  orphan_edges: number;
  total_rust_loc: number | null;
  total_unsafe_blocks: number | null;
}

export interface GraphNode {
  id: string;
  rust_loc: number | null;
  unsafe_blocks: number | null;
  dependents: number | null;
}

export interface GraphEdge {
  source: string;
  target: string;
}

export interface GraphResponse {
  nodes: GraphNode[];
  edges: GraphEdge[];
}

type SortKey = "dependents" | "loc" | "unsafe" | "name";

async function get<T>(path: string): Promise<T> {
  const res = await fetch(path);
  if (!res.ok) {
    const body = (await res.json().catch(() => ({}))) as { error?: string };
    throw new Error(body.error ?? `request failed: ${res.status}`);
  }
  return res.json() as Promise<T>;
}

export const api = {
  stats: () => get<Stats>("/api/stats"),

  listCrates: (opts: { q?: string; sort?: SortKey; limit?: number } = {}) => {
    const params = new URLSearchParams();
    if (opts.q) params.set("q", opts.q);
    if (opts.sort) params.set("sort", opts.sort);
    params.set("limit", String(opts.limit ?? 50));
    return get<CrateSummary[]>(`/api/crates?${params}`);
  },

  getCrate: (name: string) =>
    get<CrateDetail>(`/api/crates/${encodeURIComponent(name)}`),

  graph: (name: string, depth = 2) =>
    get<GraphResponse>(`/api/graph/${encodeURIComponent(name)}?depth=${depth}`),
};
