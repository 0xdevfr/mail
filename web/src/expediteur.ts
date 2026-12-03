export function nomAffiche(expediteur: string): string {
  const brut = expediteur.trim();
  const correspondance = /^"?([^"<]*?)"?\s*<([^>]+)>$/.exec(brut);
  if (!correspondance) return brut;
  return correspondance[1].trim() || correspondance[2].trim();
}
