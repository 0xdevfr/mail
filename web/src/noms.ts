const MOTS = [
  "buvard", "encre", "plume", "gomme", "agrafe", "cahier", "crayon", "marge", "pivoine",
  "ardoise", "craie", "tampon", "trombone", "papier", "carnet", "feutre", "encrier", "rature",
];

export function nomAleatoire(aleatoire: () => number = Math.random): string {
  const mot = MOTS[Math.floor(aleatoire() * MOTS.length) % MOTS.length];
  const nombre = Math.floor(aleatoire() * 9000) + 1000;
  return `${mot}-${nombre}`;
}

export function normaliserBoite(saisie: string): string | null {
  const locale = saisie.trim().split("@")[0].split("+")[0].toLowerCase();
  if (locale.length === 0 || locale.length > 64) return null;
  return /^[a-z0-9._-]+$/.test(locale) ? locale : null;
}
