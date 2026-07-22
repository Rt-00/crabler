import {
  forceCenter,
  forceLink,
  forceManyBody,
  forceSimulation,
  type SimulationNodeDatum,
} from "d3-force";
import { useEffect, useState } from "react";
import { api, type GraphResponse } from "../api";

interface SimNode extends SimulationNodeDatum {
  id: string;
  dependents: number;
  unsafeBlocks: number;
}

interface SimLink {
  source: string | SimNode;
  target: string | SimNode;
}

interface GraphState {
  key: string;
  data: GraphResponse;
}

const WIDTH = 560;
const HEIGHT = 480;

export function DependencyGraph({ name }: { name: string }) {
  const [state, setState] = useState<GraphState | null>(null);
  const [nodes, setNodes] = useState<SimNode[]>([]);
  const [links, setLinks] = useState<SimLink[]>([]);
  const [depth, setDepth] = useState(2);
  const [hovered, setHovered] = useState<string | null>(null);

  const key = `${name}:${depth}`;

  useEffect(() => {
    let cancelled = false;

    api
      .graph(name, depth)
      .then((data) => {
        if (!cancelled) setState({ key: `${name}:${depth}`, data });
      })
      .catch(() => {
        if (!cancelled) setState(null);
      });

    return () => {
      cancelled = true;
    };
  }, [name, depth]);

  // Estado derivado, não sincronizado: se a chave do que carregamos não
  // bate com a atual, o dado em mãos é de outra seleção e não deve ser
  // renderizado. Isso substitui o setData(null) síncrono e ainda cobre
  // o caso de respostas fora de ordem.
  const data = state?.key === key ? state.data : null;

  useEffect(() => {
    if (!data) return;

    const simNodes: SimNode[] = data.nodes.map((n) => ({
      id: n.id,
      dependents: n.dependents ?? 0,
      unsafeBlocks: n.unsafe_blocks ?? 0,
    }));
    const simLinks: SimLink[] = data.edges.map((e) => ({
      source: e.source,
      target: e.target,
    }));

    const sim = forceSimulation(simNodes)
      .force(
        "link",
        forceLink<SimNode, SimLink>(simLinks)
          .id((d) => d.id)
          .distance(70),
      )
      .force("charge", forceManyBody().strength(-220))
      .force("center", forceCenter(WIDTH / 2, HEIGHT / 2))
      .on("tick", () => {
        setNodes([...simNodes]);
        setLinks([...simLinks]);
      });

    return () => {
      sim.stop();
    };
  }, [data]);

  return (
    <div className="rounded-lg border border-ink-700 bg-ink-800/40">
      <div className="flex items-center justify-between border-b border-ink-700 px-4 py-2.5">
        <span className="font-mono text-sm text-rust-300">{name}</span>
        <div className="flex items-center gap-2">
          <span className="text-[10px] uppercase tracking-wider text-ink-400">
            depth
          </span>
          {[1, 2, 3].map((d) => (
            <button
              key={d}
              onClick={() => setDepth(d)}
              className={`h-6 w-6 rounded text-xs transition-colors ${
                depth === d
                  ? "bg-rust-500 text-ink-900"
                  : "bg-ink-700 text-ink-200 hover:bg-ink-600"
              }`}
            >
              {d}
            </button>
          ))}
        </div>
      </div>

      {!data ? (
        <div className="flex h-[480px] items-center justify-center text-sm text-ink-400">
          loading graph…
        </div>
      ) : (
        <>
          <svg width={WIDTH} height={HEIGHT} className="block">
            {links.map((l, i) => {
              const s = l.source as SimNode;
              const t = l.target as SimNode;
              const active = hovered === s.id || hovered === t.id;
              return (
                <line
                  key={i}
                  x1={s.x ?? 0}
                  y1={s.y ?? 0}
                  x2={t.x ?? 0}
                  y2={t.y ?? 0}
                  stroke={active ? "#d1653a" : "#30363d"}
                  strokeWidth={active ? 1.5 : 1}
                />
              );
            })}
            {nodes.map((n) => {
              const isRoot = n.id === name;
              const r = isRoot
                ? 9
                : 4 + Math.min(7, Math.log1p(n.dependents) * 1.5);
              return (
                <g
                  key={n.id}
                  transform={`translate(${n.x ?? 0},${n.y ?? 0})`}
                  onMouseEnter={() => setHovered(n.id)}
                  onMouseLeave={() => setHovered(null)}
                  className="cursor-pointer"
                >
                  <circle
                    r={r}
                    fill={
                      isRoot
                        ? "#d1653a"
                        : n.unsafeBlocks > 0
                          ? "#f0883e"
                          : "#3d5a80"
                    }
                    stroke={hovered === n.id ? "#e6edf3" : "none"}
                    strokeWidth={1.5}
                  />
                  {(isRoot || hovered === n.id || n.dependents > 5) && (
                    <text
                      dx={r + 4}
                      dy={4}
                      className="pointer-events-none fill-ink-200 font-mono text-[10px]"
                    >
                      {n.id}
                    </text>
                  )}
                </g>
              );
            })}
          </svg>

          <div className="flex items-center gap-4 border-t border-ink-700 px-4 py-2 text-[10px] text-ink-400">
            <span>{data.nodes.length} nodes</span>
            <span>{data.edges.length} edges</span>
            <span className="ml-auto flex items-center gap-1.5">
              <span className="inline-block h-2 w-2 rounded-full bg-danger-400" />
              contains unsafe
            </span>
          </div>
        </>
      )}
    </div>
  );
}
