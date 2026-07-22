import { useEffect, useState } from "react";
import { api, type CrateSummary, type Stats } from "./api";
import { DependencyGraph } from "./components/DependencyGraph";
import { StatBar } from "./components/StatBar";

type SortKey = "dependents" | "loc" | "unsafe" | "name";

const SORT_LABELS: Record<SortKey, string> = {
  dependents: "most depended on",
  loc: "largest",
  unsafe: "most unsafe",
  name: "name",
};

export function App() {
  const [stats, setStats] = useState<Stats | null>(null);
  const [crates, setCrates] = useState<CrateSummary[]>([]);
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<SortKey>("dependents");
  const [selected, setSelected] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    api
      .stats()
      .then(setStats)
      .catch((e: Error) => setError(e.message));
  }, []);

  useEffect(() => {
    const timer = setTimeout(() => {
      setLoading(true);
      api
        .listCrates({ q: query || undefined, sort, limit: 50 })
        .then((data) => {
          setCrates(data);
          setError(null);
        })
        .catch((e: Error) => setError(e.message))
        .finally(() => setLoading(false));
    }, 250);
    return () => clearTimeout(timer);
  }, [query, sort]);

  return (
    <div className="min-h-screen bg-ink-900">
      <header className="border-b border-ink-700 bg-ink-800/50 backdrop-blur">
        <div className="mx-auto max-w-7xl px-6 py-5">
          <div className="flex items-baseline gap-3">
            <h1 className="font-mono text-2xl font-bold tracking-tight text-rust-500">
              crabler
            </h1>
            <span className="text-sm text-ink-400">
              crates.io corpus analysis
            </span>
          </div>
          {stats && <StatBar stats={stats} />}
        </div>
      </header>

      <main className="mx-auto max-w-7xl px-6 py-6">
        {error && (
          <div className="mb-4 rounded-md border border-danger-400/30 bg-danger-400/10 px-4 py-3 text-sm text-danger-400">
            {error}
          </div>
        )}

        <div className="mb-5 flex flex-wrap items-center gap-3">
          <div className="relative flex-1 min-w-64">
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="search crates…"
              className="w-full rounded-md border border-ink-600 bg-ink-800 px-3 py-2 font-mono text-sm
                         text-ink-100 placeholder:text-ink-400
                         focus:border-rust-500 focus:outline-none focus:ring-1 focus:ring-rust-500"
            />
            {loading && (
              <span className="absolute right-3 top-2.5 text-xs text-ink-400">
                …
              </span>
            )}
          </div>

          <div className="flex gap-1 rounded-md border border-ink-600 bg-ink-800 p-1">
            {(Object.keys(SORT_LABELS) as SortKey[]).map((key) => (
              <button
                key={key}
                onClick={() => setSort(key)}
                className={`rounded px-3 py-1 text-xs font-medium transition-colors ${
                  sort === key
                    ? "bg-rust-500 text-ink-900"
                    : "text-ink-200 hover:bg-ink-700"
                }`}
              >
                {SORT_LABELS[key]}
              </button>
            ))}
          </div>
        </div>

        <div className="grid gap-6 lg:grid-cols-[1fr_auto]">
          <div className="overflow-hidden rounded-lg border border-ink-700">
            <table className="w-full text-sm">
              <thead className="bg-ink-800 text-left text-xs uppercase tracking-wider text-ink-400">
                <tr>
                  <th className="px-4 py-3 font-medium">crate</th>
                  <th className="px-4 py-3 font-medium">version</th>
                  <th className="px-4 py-3 text-right font-medium">LOC</th>
                  <th className="px-4 py-3 text-right font-medium">unsafe</th>
                  <th className="px-4 py-3 text-right font-medium">
                    dependents
                  </th>
                  <th className="px-4 py-3 font-medium">edition</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-ink-700">
                {crates.map((c) => (
                  <tr
                    key={c.crate_id}
                    onClick={() => setSelected(c.name)}
                    className={`cursor-pointer transition-colors ${
                      selected === c.name
                        ? "bg-rust-500/10"
                        : "hover:bg-ink-800/60"
                    }`}
                  >
                    <td className="px-4 py-2.5 font-mono text-rust-300">
                      {c.name}
                    </td>
                    <td className="px-4 py-2.5 font-mono text-xs text-ink-400">
                      {c.version}
                    </td>
                    <td className="px-4 py-2.5 text-right tabular-nums text-ink-200">
                      {c.rust_loc?.toLocaleString() ?? "—"}
                    </td>
                    <td
                      className={`px-4 py-2.5 text-right tabular-nums ${
                        (c.unsafe_blocks ?? 0) > 0
                          ? "text-danger-400"
                          : "text-ink-400"
                      }`}
                    >
                      {c.unsafe_blocks ?? "—"}
                    </td>
                    <td className="px-4 py-2.5 text-right tabular-nums text-ink-200">
                      {c.direct_dependents?.toLocaleString() ?? 0}
                    </td>
                    <td className="px-4 py-2.5 font-mono text-xs text-ink-400">
                      {c.edition ?? "—"}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>

            {crates.length === 0 && !loading && (
              <div className="px-4 py-12 text-center text-sm text-ink-400">
                no crates match that query
              </div>
            )}
          </div>

          <div className="lg:w-[560px]">
            {selected ? (
              <DependencyGraph name={selected} />
            ) : (
              <div className="flex h-96 items-center justify-center rounded-lg border border-dashed border-ink-700 text-sm text-ink-400">
                select a crate to view its dependency graph
              </div>
            )}
          </div>
        </div>
      </main>
    </div>
  );
}
