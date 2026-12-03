import { ErreurApi, listerMails, Resume, urlFlux } from "../api";
import { jeton } from "../auth";
import { config } from "../config";
import { copier, el, vider } from "../dom";
import { ecouter } from "../sse";
import { depuis, restant, taille } from "../temps";

export function boite(racine: HTMLElement, nom: string): () => void {
  const adresse = `${nom}@${config.domaine}`;
  const arret = new AbortController();
  let mails: Resume[] = [];
  const liste = el("ul", { class: "liste-mails", "aria-live": "polite" });
  const etat = el("p", { class: "etat" }, "Chargement…");
  const boutonCopie = el("button", { type: "button" }, "Copier");
  boutonCopie.addEventListener("click", () => copier(adresse, boutonCopie));

  racine.append(
    el(
      "div",
      { class: "adresse" },
      el("h1", {}, el("code", { class: "accent" }, adresse)),
      boutonCopie,
    ),
    el("p", { class: "rappel" }, "Boîte lisible par tous les inscrits, vidée 1 h après chaque réception."),
    etat,
    liste,
  );

  const afficher = () => {
    const maintenant = new Date();
    mails = mails.filter((m) => new Date(m.expire_le) > maintenant);
    if (mails.length === 0) {
      vider(liste);
      etat.textContent = "Aucun mail pour l'instant. Les nouveaux s'affichent ici sans recharger.";
      return;
    }
    etat.textContent = `${mails.length} mail${mails.length > 1 ? "s" : ""}`;
    vider(
      liste,
      ...mails.map((m) =>
        el(
          "li",
          {},
          el(
            "a",
            { href: `#/b/${encodeURIComponent(nom)}/m/${encodeURIComponent(m.id)}`, class: "mail" },
            el("span", { class: "expediteur" }, m.expediteur || "(expéditeur inconnu)"),
            el("span", { class: "sujet" }, m.sujet || "(sans sujet)"),
            el(
              "span",
              { class: "meta" },
              `${depuis(new Date(m.recu_le), maintenant)} · ${restant(new Date(m.expire_le), maintenant)} · ${taille(m.taille)}`,
            ),
          ),
        ),
      ),
    );
  };

  const charger = async () => {
    try {
      mails = await listerMails(nom);
      afficher();
    } catch (e) {
      etat.textContent = e instanceof ErreurApi ? e.message : "Chargement impossible.";
    }
  };

  void charger();
  void ecouter({
    url: urlFlux(nom),
    jeton,
    signal: arret.signal,
    surConnexion: () => void charger(),
    surEvenement: (evenement) => {
      if (evenement.type !== "message") return;
      try {
        const resume = JSON.parse(evenement.donnees) as Resume;
        mails = [resume, ...mails.filter((m) => m.id !== resume.id)].slice(0, 20);
        afficher();
      } catch {
        void charger();
      }
    },
  });
  const minuterie = window.setInterval(afficher, 30000);

  return () => {
    arret.abort();
    window.clearInterval(minuterie);
  };
}
