// "Ports" covers every native PC version of a console game: static recompilations,
// decompilation ports and other native ports. The catalog's `method` (recomp, decomp, runtime)
// says which; without it the type is worked out from known entries.

export type PortType = "recomp" | "decomp" | "port";

const DECOMP = new Set(["shipwright", "2ship2harkinian", "starship", "spaghettikart"]);

export function portType(item: { id: string; method?: string | null }): PortType {
  const t = item.method?.toLowerCase();
  if (t === "recomp" || t === "decomp") return t;
  if (t === "native" || t === "port" || t === "runtime") return "port";
  if (DECOMP.has(item.id)) return "decomp";
  return /recomp/i.test(item.id) ? "recomp" : "port";
}


/** How a port was made, said in its description rather than on its tile. */
export const howMade: Record<PortType, string> = {
  recomp: "Made by static recompilation of the original game.",
  decomp: "Built from a decompilation of the original game's code.",
  port: "A native PC port.",
};

/** Label for a catalog entry of either kind: ports are all just "Port". */
export function kindLabel(item: { kind: string }): string {
  return item.kind === "emulator" ? "Emulator" : "Port";
}
