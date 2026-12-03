import { nomAffiche } from "../expediteur";
import { ErreurApi, listerMails, Resume, urlFlux } from "../api";
import { jeton } from "../auth";
import { config } from "../config";
import { copier, el, vider } from "../dom";
import { icone } from "../icones";
import { estLu, marquerLu } from "../lus";
import { ecouter } from "../sse";
import { bientotExpire, dateComplete, heure, restant } from "../temps";
import { lecture } from "./lecture";

type EtatFlux = "connexion" | "direct" | "coupure";

const LIBELLES_FLUX: Record<EtatFlux, string> = {
  connexion: "Connexion…",
  direct: "En direct",
  coupure: "Reconnexion…",
};

export interface VueBoite {
  nom: string;
  selectionner: (id: string | null) => void;
  fermer: () => void;
}

function boutonCopier(adresse: string, texte: string): HTMLButtonElement {
  const bouton = el("button", { type: "button", class: "copier", title: `Copier ${adresse}` }, icone("copier"), el("span", { class: "libelle" }, texte));
  bouton.addEventListener("click", () => void copier(adresse, bouton));
  return bouton;
}

export function boite(racine: HTMLElement, nom: string, idInitial: string | null): VueBoite {
  const adresse = `${nom}@${config.domaine}`;
  const arret = new AbortController();
  let mails: Resume[] | null = null;
  let erreur: string | null = null;
  let selection: string | null = idInitial;
  if (idInitial) marquerLu(idInitial);
  let fermerLecture: (() => void) | null = null;
  const nouveaux = new Set<string>();

  const indicateur = el("span", { class: "direct", "data-etat": "connexion", role: "status" }, el("span", { class: "pastille", "aria-hidden": "true" }), el("span", { class: "libelle" }, LIBELLES_FLUX.connexion));
  const compteur = el("span", { class: "compteur" });
  const zoneListe = el("div", { class: "zone-liste" });
  const lecteur = el("section", { class: "colonne-lecture", "aria-label": "Lecture" });
  const conteneur = el(
    "div",
    { class: "boite" },
    el(
      "section",
      { class: "colonne-liste", "aria-label": `Boîte ${adresse}` },
      el(
        "header",
        { class: "entete-boite" },
        el("div", { class: "ligne-adresse" }, el("code", { class: "adresse", title: adresse }, adresse), boutonCopier(adresse, "Copier")),
        el("div", { class: "ligne-etat" }, indicateur, compteur),
      ),
      zoneListe,
    ),
    lecteur,
  );
  racine.append(conteneur);

  const etatFlux = (etat: EtatFlux) => {
    indicateur.dataset.etat = etat;
    (indicateur.querySelector(".libelle") as HTMLElement).textContent = LIBELLES_FLUX[etat];
  };

  const ouvrir = (id: string) => {
    window.location.hash = `#/b/${encodeURIComponent(nom)}/${encodeURIComponent(id)}`;
  };

  const dessinerListe = () => {
    const maintenant = new Date();
    if (mails === null) {
      compteur.textContent = "";
      vider(
        zoneListe,
        erreur
          ? el("div", { class: "vide" }, el("p", { class: "erreur" }, erreur), el("button", { type: "button", onclick: () => void charger() }, "Réessayer"))
          : el("ul", { class: "liste", "aria-busy": "true", "aria-label": "Chargement" }, ...[0, 1, 2, 3].map(() => el("li", { class: "ligne-squelette" }, el("span", { class: "os os-ligne" }), el("span", { class: "os os-ligne court" })))),
      );
      return;
    }
    mails = mails.filter((m) => new Date(m.expire_le) > maintenant);
    compteur.textContent = `${mails.length} / 20`;
    compteur.title = "Une boîte garde 20 mails au plus ; le plus ancien part au 21e.";
    if (mails.length === 0) {
      vider(zoneListe, el("p", { class: "liste-vide" }, "Aucun mail pour l'instant."));
      return;
    }
    vider(
      zoneListe,
      el(
        "ul",
        { class: "liste" },
        ...mails.map((m) => {
          const expire = new Date(m.expire_le);
          const recu = new Date(m.recu_le);
          const lu = estLu(m.id);
          return el(
            "li",
            { class: nouveaux.has(m.id) ? "nouveau" : undefined },
            el(
              "a",
              {
                class: "ligne",
                href: `#/b/${encodeURIComponent(nom)}/${encodeURIComponent(m.id)}`,
                "aria-current": m.id === selection ? "true" : undefined,
                "data-lu": lu ? "oui" : "non",
              },
              el("span", { class: "point", "aria-hidden": "true" }),
              el("span", { class: "expediteur", title: m.expediteur || undefined }, m.expediteur ? nomAffiche(m.expediteur) : "(expéditeur inconnu)"),
              el("time", { class: "heure", datetime: m.recu_le, title: dateComplete(recu) }, heure(recu, maintenant)),
              el("span", { class: "sujet" }, lu ? "" : el("span", { class: "visuellement-cache" }, "Non lu : "), m.sujet || "(sans objet)"),
              el("span", { class: bientotExpire(expire, maintenant) ? "reste bientot" : "reste" }, `reste ${restant(expire, maintenant)}`),
            ),
          );
        }),
      ),
    );
    nouveaux.clear();
  };

  const dessinerLecture = () => {
    fermerLecture?.();
    fermerLecture = null;
    conteneur.dataset.selection = selection ? "oui" : "non";
    if (selection) {
      fermerLecture = lecture(lecteur, nom, selection, () => {
        mails = (mails ?? []).filter((m) => m.id !== selection);
        window.location.hash = `#/b/${encodeURIComponent(nom)}`;
      });
      return;
    }
    if (mails === null) {
      vider(lecteur);
      return;
    }
    if (mails.length === 0) {
      const commande = `curl -H "Authorization: Bearer $BUVARD_CLE" \\\n  "${config.api}/v1/boxes/${nom}/wait?timeout=30"`;
      vider(
        lecteur,
        el(
          "div",
          { class: "vide attente" },
          el("h2", {}, "En attente du premier mail"),
          el("p", {}, "Écrivez à cette adresse : le mail s'affichera ici sans recharger la page."),
          el("div", { class: "adresse-grande" }, el("code", {}, adresse), boutonCopier(adresse, "Copier l'adresse")),
          el("h3", {}, "Depuis un script ou la CI"),
          el("p", {}, "Cet appel attend jusqu'à 30 s et répond dès qu'un mail arrive. Créez une clé dans ", el("a", { href: "#/cles" }, "Clés API"), "."),
          el("pre", { class: "commande" }, el("code", {}, commande)),
        ),
      );
      return;
    }
    vider(lecteur, el("div", { class: "vide calme" }, el("p", {}, "Sélectionnez un mail."), el("p", { class: "raccourcis" }, el("kbd", {}, "j"), " ", el("kbd", {}, "k"), " pour passer d'un mail à l'autre")));
  };

  const charger = async () => {
    try {
      mails = await listerMails(nom);
      erreur = null;
    } catch (e) {
      erreur = e instanceof ErreurApi ? e.message : "Chargement impossible. Vérifiez votre connexion.";
    }
    dessinerListe();
    if (!selection) dessinerLecture();
  };

  const clavier = (e: KeyboardEvent) => {
    const cible = e.target as HTMLElement;
    if (cible.closest("input, textarea, [contenteditable]") || e.metaKey || e.ctrlKey || e.altKey) return;
    if ((e.key !== "j" && e.key !== "k") || !mails?.length) return;
    const i = selection ? mails.findIndex((m) => m.id === selection) : -1;
    const suivant = e.key === "j" ? Math.min(i + 1, mails.length - 1) : Math.max(i - 1, 0);
    e.preventDefault();
    ouvrir(mails[suivant].id);
  };
  document.addEventListener("keydown", clavier);

  dessinerListe();
  dessinerLecture();
  void charger();
  void ecouter({
    url: urlFlux(nom),
    jeton,
    signal: arret.signal,
    surConnexion: () => {
      etatFlux("direct");
      void charger();
    },
    surCoupure: () => etatFlux("coupure"),
    surEvenement: (evenement) => {
      if (evenement.type !== "message") return;
      try {
        const resume = JSON.parse(evenement.donnees) as Resume;
        nouveaux.add(resume.id);
        mails = [resume, ...(mails ?? []).filter((m) => m.id !== resume.id)].slice(0, 20);
        dessinerListe();
        if (!selection) dessinerLecture();
      } catch {
        void charger();
      }
    },
  });
  const minuterie = window.setInterval(dessinerListe, 30000);

  return {
    nom,
    selectionner: (id) => {
      selection = id;
      if (id) marquerLu(id);
      dessinerListe();
      dessinerLecture();
    },
    fermer: () => {
      arret.abort();
      fermerLecture?.();
      window.clearInterval(minuterie);
      document.removeEventListener("keydown", clavier);
    },
  };
}
