import { ErreurApi, lireMail, lireSource, Mail, supprimerMail, telechargerPieceJointe } from "../api";
import { confirmerAuSecondClic, el, vider } from "../dom";
import { icone } from "../icones";
import { marquerLu } from "../lus";
import { cadreMail } from "../rendu";
import { bientotExpire, dateComplete, depuis, heure, restant, taille } from "../temps";

type Onglet = "html" | "texte" | "en-tetes" | "source";

const message = (e: unknown, defaut: string) => (e instanceof ErreurApi ? e.message : defaut);

function telecharger(blob: Blob, nom: string): void {
  const lien = el("a", { href: URL.createObjectURL(blob), download: nom });
  document.body.append(lien);
  lien.click();
  lien.remove();
  setTimeout(() => URL.revokeObjectURL(lien.href), 1000);
}

export function lecture(conteneur: HTMLElement, nom: string, id: string, surSupprime: () => void): () => void {
  let actif = true;
  const retour = el("a", { class: "retour", href: `#/b/${encodeURIComponent(nom)}` }, icone("retour"), "Boîte");
  vider(
    conteneur,
    retour,
    el(
      "div",
      { class: "squelette-lecture", "aria-busy": "true", "aria-label": "Chargement du mail" },
      el("span", { class: "os os-titre" }),
      el("span", { class: "os os-ligne" }),
      el("span", { class: "os os-ligne court" }),
      el("span", { class: "os os-bloc" }),
    ),
  );

  const afficher = (m: Mail) => {
    marquerLu(m.id);
    const recu = new Date(m.recu_le);
    const expire = new Date(m.expire_le);
    const corps = el("div", { class: "corps-mail", role: "tabpanel" });
    const onglets: [Onglet, string, boolean][] = [
      ["html", "HTML", m.html !== null],
      ["texte", "Texte", m.texte !== null],
      ["en-tetes", "En-têtes", true],
      ["source", "Source", true],
    ];
    const boutons = new Map<Onglet, HTMLButtonElement>();
    const choisir = async (onglet: Onglet) => {
      for (const [cle, bouton] of boutons) {
        bouton.setAttribute("aria-selected", String(cle === onglet));
        bouton.tabIndex = cle === onglet ? 0 : -1;
      }
      if (onglet === "html") {
        vider(corps, m.html ? cadreMail(m.html) : el("p", { class: "calme" }, "Ce mail n'a pas de version HTML."));
      } else if (onglet === "texte") {
        vider(corps, m.texte ? el("pre", { class: "texte" }, m.texte) : el("p", { class: "calme" }, "Ce mail n'a pas de version texte."));
      } else if (onglet === "en-tetes") {
        vider(corps, el("dl", { class: "en-tetes" }, ...m.en_tetes.flatMap((h) => [el("dt", {}, h.nom), el("dd", {}, h.valeur)])));
      } else {
        vider(corps, el("span", { class: "os os-bloc" }));
        try {
          const source = await lireSource(nom, id);
          if (actif) vider(corps, el("pre", { class: "texte" }, source));
        } catch (e) {
          if (actif) vider(corps, el("p", { class: "erreur" }, message(e, "Source indisponible, réessayez.")));
        }
      }
    };
    const barreOnglets = el("div", { class: "onglets", role: "tablist", "aria-label": "Affichage du mail" });
    for (const [cle, texte, present] of onglets) {
      const bouton = el(
        "button",
        { type: "button", role: "tab", class: present ? undefined : "absent", onclick: () => void choisir(cle) },
        texte,
      );
      bouton.addEventListener("keydown", (e) => {
        const cles = [...boutons.keys()];
        const i = cles.indexOf(cle);
        const suivant = e.key === "ArrowRight" ? cles[(i + 1) % cles.length] : e.key === "ArrowLeft" ? cles[(i + cles.length - 1) % cles.length] : null;
        if (suivant) {
          e.preventDefault();
          void choisir(suivant);
          boutons.get(suivant)?.focus();
        }
      });
      boutons.set(cle, bouton);
      barreOnglets.append(bouton);
    }

    const boutonSupprimer = el("button", { type: "button", class: "danger-discret" }, icone("corbeille"), el("span", { class: "libelle" }, "Supprimer"));
    confirmerAuSecondClic(boutonSupprimer, "Confirmer la suppression", async () => {
      try {
        await supprimerMail(nom, id);
        surSupprime();
      } catch (e) {
        window.alert(message(e, "Suppression impossible, réessayez."));
      }
    });
    const boutonEml = el(
      "button",
      {
        type: "button",
        onclick: async () => {
          try {
            telecharger(new Blob([await lireSource(nom, id)], { type: "message/rfc822" }), `${id}.eml`);
          } catch (e) {
            window.alert(message(e, "Téléchargement impossible, réessayez."));
          }
        },
      },
      icone("telecharger"),
      ".eml",
    );

    const pieces = m.pieces_jointes.length
      ? el(
          "ul",
          { class: "pieces", "aria-label": "Pièces jointes" },
          ...m.pieces_jointes.map((p) =>
            el(
              "li",
              {},
              el(
                "button",
                {
                  type: "button",
                  class: "piece",
                  title: `Télécharger ${p.nom}`,
                  onclick: async () => {
                    try {
                      telecharger(await telechargerPieceJointe(nom, id, p.index), p.nom);
                    } catch (e) {
                      window.alert(message(e, "Téléchargement impossible, réessayez."));
                    }
                  },
                },
                icone("trombone"),
                el("span", { class: "nom-piece" }, p.nom),
                el("span", { class: "taille-piece" }, taille(p.taille)),
              ),
            ),
          ),
        )
      : null;

    vider(
      conteneur,
      retour,
      el(
        "article",
        { class: "mail" },
        el(
          "header",
          { class: "entete-mail" },
          el("h1", {}, m.sujet || "(sans objet)"),
          el("div", { class: "actions-mail" }, boutonEml, boutonSupprimer),
          el(
            "dl",
            { class: "meta-mail" },
            el("dt", {}, "De"),
            el("dd", {}, m.expediteur || "(expéditeur inconnu)"),
            el("dt", {}, "Reçu"),
            el("dd", {}, el("time", { datetime: m.recu_le, title: dateComplete(recu) }, `${heure(recu)}, ${depuis(recu)}`)),
            el("dt", {}, "Supprimé dans"),
            el("dd", { class: bientotExpire(expire) ? "bientot" : undefined }, el("time", { datetime: m.expire_le, title: dateComplete(expire) }, restant(expire))),
            el("dt", {}, "Taille"),
            el("dd", {}, taille(m.taille)),
          ),
          pieces,
        ),
        barreOnglets,
        corps,
      ),
    );
    void choisir(m.html ? "html" : "texte");
  };

  lireMail(nom, id)
    .then((m) => {
      if (actif) afficher(m);
    })
    .catch((e) => {
      if (!actif) return;
      const introuvable = e instanceof ErreurApi && e.statut === 404;
      vider(
        conteneur,
        retour,
        el(
          "div",
          { class: "vide" },
          el("h2", {}, introuvable ? "Ce mail n'existe plus" : "Mail indisponible"),
          el("p", {}, introuvable ? "Il a expiré ou quelqu'un l'a supprimé." : message(e, "Le chargement a échoué. Réessayez dans un instant.")),
        ),
      );
    });

  return () => {
    actif = false;
  };
}
