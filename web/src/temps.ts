export function depuis(date: Date, maintenant: Date = new Date()): string {
  const secondes = Math.max(0, Math.round((maintenant.getTime() - date.getTime()) / 1000));
  if (secondes < 45) return "à l'instant";
  const minutes = Math.round(secondes / 60);
  if (minutes < 60) return `il y a ${minutes} min`;
  const heures = Math.floor(minutes / 60);
  return `il y a ${heures} h`;
}

export function restant(expiration: Date, maintenant: Date = new Date()): string {
  const secondes = Math.round((expiration.getTime() - maintenant.getTime()) / 1000);
  if (secondes <= 0) return "expiré";
  if (secondes < 60) return "supprimé dans moins d'une minute";
  return `supprimé dans ${Math.ceil(secondes / 60)} min`;
}

export function taille(octets: number): string {
  if (octets < 1024) return `${octets} o`;
  if (octets < 1024 * 1024) return `${(octets / 1024).toFixed(1).replace(".", ",")} Ko`;
  return `${(octets / 1024 / 1024).toFixed(1).replace(".", ",")} Mo`;
}
