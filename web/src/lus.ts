const lus = new Set<string>();

export function estLu(id: string): boolean {
  return lus.has(id);
}

export function marquerLu(id: string): void {
  lus.add(id);
}
