const HEURE = new Intl.DateTimeFormat("fr-FR", { hour: "2-digit", minute: "2-digit" });
const JOUR = new Intl.DateTimeFormat("fr-FR", { day: "numeric", month: "short" });
const COMPLET = new Intl.DateTimeFormat("fr-FR", { dateStyle: "long", timeStyle: "medium" });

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
  if (secondes < 60) return "moins d'1 min";
  return `${Math.ceil(secondes / 60)} min`;
}

export function bientotExpire(expiration: Date, maintenant: Date = new Date()): boolean {
  return expiration.getTime() - maintenant.getTime() < 5 * 60 * 1000;
}

export function heure(date: Date, maintenant: Date = new Date()): string {
  const memeJour = date.toDateString() === maintenant.toDateString();
  return memeJour ? HEURE.format(date) : `${JOUR.format(date)} ${HEURE.format(date)}`;
}

export function dateComplete(date: Date): string {
  return COMPLET.format(date);
}

export function taille(octets: number): string {
  if (octets < 1024) return `${octets} o`;
  if (octets < 1024 * 1024) return `${(octets / 1024).toFixed(1).replace(".", ",")} Ko`;
  return `${(octets / 1024 / 1024).toFixed(1).replace(".", ",")} Mo`;
}
