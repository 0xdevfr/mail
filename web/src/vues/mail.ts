import { ErreurApi, lireMail, lireSource, Mail, supprimerMail, telechargerPieceJointe } from "../api";
import { el, vider } from "../dom";
import { cadreMail } from "../rendu";
import { depuis, restant, taille } from "../temps";

type Onglet = "html" | "texte" | "en-tetes" | "source";

export function mail(racine: HTMLElement, nom: string, id: string): () => void {
  let actif = true;
  const retour = el("a", { href: `#/b/${encodeURIComponent(nom)}`, class: "retour" }, "← Retour à la boîte");
  const contenu = el("section", { class: "contenu-mail" }, el("p", { class: "etat" }, "Chargement…"));
  racine.append(retour, contenu);

  const afficher = (m: Mail) => {
    const corps = el("div", { class: "corps-mail" });
    const onglets: [Onglet, string][] = [
      ["html", "HTML"],
      ["texte", "Texte"],
      ["en-tetes", "En-têtes"],
      ["source", "Source brute"],
    ];
    const boutons = new Map<Onglet, HTMLButtonElement>();
    const choisir = async (onglet: Onglet) => {
      for (const [cle, bouton] of boutons) bouton.setAttribute("aria-selected", String(cle === onglet));
      if (onglet === "html") {
        vider(corps, m.html ? cadreMail(m.html) : el("p", { class: "etat" }, "Pas de version HTML."));
      } else if (onglet === "texte") {
        vider(corps, m.texte ? el("pre", { class: "texte" }, m.texte) : el("p", { class: "etat" }, "Pas de version texte."));
      } else if (onglet === "en-tetes") {
        vider(
          corps,
          el(
            "dl",
            { class: "en-tetes" },
            ...m.en_tetes.flatMap((h) => [el("dt", {}, h.nom), el("dd", {}, h.valeur)]),
          ),
        );
      } else {
        vider(corps, el("p", { class: "etat" }, "Chargement…"));
        try {
          const source = await lireSource(nom, id);
          vider(corps, el("pre", { class: "texte" }, source));
        } catch (e) {
          vider(corps, el("p", { class: "erreur" }, e instanceof ErreurApi ? e.message : "Chargement impossible."));
        }
      }
    };
    const barre = el("div", { class: "onglets", role: "tablist" });
    for (const [cle, libelle] of onglets) {
      const bouton = el("button", { type: "button", role: "tab", onclick: () => void choisir(cle) }, libelle);
      boutons.set(cle, bouton);
      barre.append(bouton);
    }

    const pieces = m.pieces_jointes.length
      ? el(
          "ul",
          { class: "pieces-jointes" },
          ...m.pieces_jointes.map((p) =>
            el(
              "li",
              {},
              el(
                "button",
                {
                  type: "button",
                  onclick: async () => {
                    const blob = await telechargerPieceJointe(nom, id, p.index);
                    const lien = el("a", { href: URL.createObjectURL(blob), download: p.nom });
                    lien.click();
                    setTimeout(() => URL.revokeObjectURL(lien.href), 1000);
                  },
                },
                `${p.nom} (${taille(p.taille)})`,
              ),
            ),
          ),
        )
      : null;

    const supprimer = el(
      "button",
      {
        type: "button",
        class: "danger",
        onclick: async () => {
          if (!window.confirm("Supprimer ce mail pour tout le monde ?")) return;
          try {
            await supprimerMail(nom, id);
            window.location.hash = `#/b/${encodeURIComponent(nom)}`;
          } catch (e) {
            window.alert(e instanceof ErreurApi ? e.message : "Suppression impossible.");
          }
        },
      },
      "Supprimer",
    );

    const maintenant = new Date();
    vider(
      contenu,
      el("h1", {}, m.sujet || "(sans sujet)"),
      el("p", { class: "expediteur" }, m.expediteur || "(expéditeur inconnu)"),
      el(
        "p",
        { class: "meta" },
        `${depuis(new Date(m.recu_le), maintenant)} · ${restant(new Date(m.expire_le), maintenant)} · ${taille(m.taille)}`,
      ),
      el("div", { class: "actions" }, supprimer),
      pieces,
      barre,
      corps,
    );
    void choisir(m.html ? "html" : "texte");
  };

  lireMail(nom, id)
    .then((m) => {
      if (actif) afficher(m);
    })
    .catch((e) => {
      if (actif) vider(contenu, el("p", { class: "erreur" }, e instanceof ErreurApi ? e.message : "Chargement impossible."));
    });

  return () => {
    actif = false;
  };
}
