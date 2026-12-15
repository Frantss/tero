export type SampleSpec = { count?: number; percent?: number };

export function mulberry32(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function shuffled<T>(items: T[], random: () => number): T[] {
  const copy = [...items];
  for (let at = copy.length - 1; at > 0; at--) {
    const other = Math.floor(random() * (at + 1));
    [copy[at], copy[other]] = [copy[other], copy[at]];
  }
  return copy;
}

export function sampleSize(total: number, spec: SampleSpec): number {
  if (spec.percent !== undefined) return Math.max(1, Math.ceil((total * spec.percent) / 100));
  return Math.max(1, Math.floor(spec.count ?? 1));
}

export function sampleFraction(total: number, spec: SampleSpec): number {
  if (spec.percent !== undefined) return spec.percent / 100;
  return Math.min(1, sampleSize(total, spec) / Math.max(1, total));
}

export function stratified<T extends { leaves: string[] }>(
  slots: T[],
  keyOf: (slot: T) => string,
  leaves: string[],
  spec: SampleSpec,
  random: () => number,
): T[] {
  const ordered = [...slots].sort((a, b) => (keyOf(a) < keyOf(b) ? -1 : 1));
  const wanted = sampleSize(ordered.length, spec);
  const chosen = new Set<T>();
  for (const leaf of shuffled(leaves, random)) {
    const candidates = ordered.filter((slot) => slot.leaves.includes(leaf));
    if (candidates.length === 0 || candidates.some((slot) => chosen.has(slot))) continue;
    chosen.add(candidates[Math.floor(random() * candidates.length)]);
  }
  for (const slot of shuffled(ordered, random)) {
    if (chosen.size >= wanted) break;
    chosen.add(slot);
  }
  return ordered.filter((slot) => chosen.has(slot));
}

export function subset(values: string[], fraction: number, random: () => number, cap = 64): string[] {
  const count = Math.min(values.length, Math.max(1, Math.min(cap, Math.ceil(values.length * fraction))));
  return shuffled(values, random).slice(0, count).sort();
}
