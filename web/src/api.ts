import { jeton } from "./auth";
import { config } from "./config";

export interface Resume {
  id: string;
  expediteur: string;
  sujet: string;
  recu_le: string;
  expire_le: string;
  taille: number;
}

export interface PieceJointe {
  index: number;
  nom: string;
  type_mime: string;
  taille: number;
}

export interface Mail extends Resume {
  en_tetes: { nom: string; valeur: string }[];
  texte: string | null;
  html: string | null;
  pieces_jointes: PieceJointe[];
}

export interface Cle {
  id: string;
  nom: string;
  prefixe: string;
  cree_le: string;
  derniere_utilisation: string | null;
}

export interface CleCreee extends Cle {
  secret: string;
}

export class ErreurApi extends Error {
  constructor(
    public statut: number,
    public code: string,
    message: string,
  ) {
    super(message);
  }
}

async function requete(chemin: string, init: RequestInit = {}): Promise<Response> {
  const valeur = await jeton();
  const entetes = new Headers(init.headers);
  if (valeur) entetes.set("Authorization", `Bearer ${valeur}`);
  let reponse: Response;
  try {
    reponse = await fetch(`${config.api}${chemin}`, { ...init, headers: entetes });
  } catch {
    throw new ErreurApi(0, "reseau", "Serveur injoignable, vérifiez votre connexion.");
  }
  if (!reponse.ok) {
    let code = "erreur";
    let message = `Erreur ${reponse.status}`;
    try {
      const corps = await reponse.json();
      code = corps.code ?? code;
      message = corps.message ?? message;
    } catch {
      message = `Erreur ${reponse.status}`;
    }
    throw new ErreurApi(reponse.status, code, message);
  }
  return reponse;
}

const boite = (nom: string) => `/v1/boxes/${encodeURIComponent(nom)}`;

export async function listerMails(nom: string): Promise<Resume[]> {
  return (await requete(`${boite(nom)}/messages`)).json();
}

export async function lireMail(nom: string, id: string): Promise<Mail> {
  return (await requete(`${boite(nom)}/messages/${encodeURIComponent(id)}`)).json();
}

export async function lireSource(nom: string, id: string): Promise<string> {
  return (await requete(`${boite(nom)}/messages/${encodeURIComponent(id)}/raw`)).text();
}

export async function telechargerPieceJointe(nom: string, id: string, index: number): Promise<Blob> {
  return (await requete(`${boite(nom)}/messages/${encodeURIComponent(id)}/attachments/${index}`)).blob();
}

export async function supprimerMail(nom: string, id: string): Promise<void> {
  await requete(`${boite(nom)}/messages/${encodeURIComponent(id)}`, { method: "DELETE" });
}

export function urlFlux(nom: string): string {
  return `${config.api}${boite(nom)}/stream`;
}

export async function listerCles(): Promise<Cle[]> {
  return (await requete("/v1/keys")).json();
}

export async function creerCle(nom: string): Promise<CleCreee> {
  return (
    await requete("/v1/keys", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ nom }),
    })
  ).json();
}

export async function revoquerCle(id: string): Promise<void> {
  await requete(`/v1/keys/${encodeURIComponent(id)}`, { method: "DELETE" });
}
