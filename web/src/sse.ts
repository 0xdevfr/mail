export interface EvenementSse {
  type: string;
  donnees: string;
  id?: string;
}

export class AnalyseurSse {
  private tampon = "";
  private type = "";
  private donnees: string[] = [];
  private id: string | undefined;

  pousser(morceau: string): EvenementSse[] {
    this.tampon += morceau;
    const evenements: EvenementSse[] = [];
    let fin: number;
    while ((fin = this.tampon.search(/\r\n|\r|\n/)) >= 0) {
      const ligne = this.tampon.slice(0, fin);
      const longueurFin = this.tampon.startsWith("\r\n", fin) ? 2 : 1;
      this.tampon = this.tampon.slice(fin + longueurFin);
      const evenement = this.ligne(ligne);
      if (evenement) evenements.push(evenement);
    }
    return evenements;
  }

  private ligne(ligne: string): EvenementSse | null {
    if (ligne === "") {
      if (this.donnees.length === 0) {
        this.type = "";
        return null;
      }
      const evenement: EvenementSse = {
        type: this.type || "message",
        donnees: this.donnees.join("\n"),
        id: this.id,
      };
      this.type = "";
      this.donnees = [];
      return evenement;
    }
    if (ligne.startsWith(":")) return null;
    const separateur = ligne.indexOf(":");
    const champ = separateur < 0 ? ligne : ligne.slice(0, separateur);
    let valeur = separateur < 0 ? "" : ligne.slice(separateur + 1);
    if (valeur.startsWith(" ")) valeur = valeur.slice(1);
    if (champ === "event") this.type = valeur;
    else if (champ === "data") this.donnees.push(valeur);
    else if (champ === "id") this.id = valeur;
    return null;
  }
}

export interface OptionsFlux {
  url: string;
  jeton: () => Promise<string | null>;
  surEvenement: (evenement: EvenementSse) => void;
  surConnexion: () => void;
  surCoupure: () => void;
  signal: AbortSignal;
}

export async function ecouter(options: OptionsFlux): Promise<void> {
  let attente = 1000;
  while (!options.signal.aborted) {
    try {
      const jeton = await options.jeton();
      const reponse = await fetch(options.url, {
        headers: {
          Accept: "text/event-stream",
          ...(jeton ? { Authorization: `Bearer ${jeton}` } : {}),
        },
        signal: options.signal,
      });
      if (!reponse.ok || !reponse.body) throw new Error(`flux ${reponse.status}`);
      attente = 1000;
      options.surConnexion();
      const lecteur = reponse.body.pipeThrough(new TextDecoderStream()).getReader();
      const analyseur = new AnalyseurSse();
      for (;;) {
        const { value, done } = await lecteur.read();
        if (done) break;
        for (const evenement of analyseur.pousser(value)) options.surEvenement(evenement);
      }
    } catch {
      if (options.signal.aborted) return;
    }
    if (options.signal.aborted) return;
    options.surCoupure();
    await new Promise((resoudre) => setTimeout(resoudre, attente));
    attente = Math.min(attente * 2, 30000);
  }
}
