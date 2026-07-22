import type { Stats } from "../api";

function compact(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`;
  return n.toLocaleString();
}

export function StatBar({ stats }: { stats: Stats }) {
  const resolutionRate =
    stats.resolved_edges + stats.orphan_edges > 0
      ? (100 * stats.resolved_edges) /
        (stats.resolved_edges + stats.orphan_edges)
      : 0;

  const items = [
    { label: "crates", value: compact(stats.crates) },
    { label: "versions", value: compact(stats.versions) },
    { label: "analyzed", value: compact(stats.analyzed_blobs) },
    { label: "edges", value: compact(stats.resolved_edges) },
    { label: "resolved", value: `${resolutionRate.toFixed(1)}%` },
    { label: "rust LOC", value: compact(stats.total_rust_loc ?? 0) },
    { label: "unsafe blocks", value: compact(stats.total_unsafe_blocks ?? 0) },
  ];

  return (
    <dl className="mt-4 flex flex-wrap gap-x-8 gap-y-2">
      {items.map((item) => (
        <div key={item.label}>
          <dt className="text-[10px] uppercase tracking-wider text-ink-400">
            {item.label}
          </dt>
          <dd className="font-mono text-lg tabular-nums text-ink-100">
            {item.value}
          </dd>
        </div>
      ))}
    </dl>
  );
}
