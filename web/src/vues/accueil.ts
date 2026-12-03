import { el } from "../dom";
import { config } from "../config";
import { nomAleatoire, normaliserBoite } from "../noms";

export function accueil(racine: HTMLElement): void {
  const champ = el("input", {
    id: "nom-boite",
    type: "text",
    name: "boite",
    autocomplete: "off",
    spellcheck: "false",
    placeholder: "nom-de-boite",
    "aria-describedby": "aide-boite",
    required: true,
  });
  const erreur = el("p", { class: "erreur", role: "alert" });
  const ouvrir = (nom: string) => {
    window.location.hash = `#/b/${encodeURIComponent(nom)}`;
  };
  const formulaire = el(
    "form",
    {
      class: "recherche",
      onsubmit: (e: Event) => {
        e.preventDefault();
        const nom = normaliserBoite(champ.value);
        if (!nom) {
          erreur.textContent = "Lettres minuscules, chiffres, « . », « _ » ou « - », 64 caractères au plus.";
          return;
        }
        ouvrir(nom);
      },
    },
    el("label", { for: "nom-boite" }, "Nom de boîte"),
    el(
      "div",
      { class: "ligne-saisie" },
      champ,
      el("span", { class: "domaine" }, `@${config.domaine}`),
    ),
    el(
      "div",
      { class: "actions" },
      el("button", { type: "submit", class: "principal" }, "Ouvrir"),
      el("button", { type: "button", onclick: () => ouvrir(nomAleatoire()) }, "Au hasard"),
    ),
    erreur,
  );
  racine.append(
    el("h1", {}, el("span", { class: "accent" }, "Mail jetable"), ", en réception seule"),
    formulaire,
    el(
      "ul",
      { class: "rappels", id: "aide-boite" },
      el("li", {}, "Toute adresse en ", el("code", {}, `@${config.domaine}`), " reçoit, sans création préalable."),
      el("li", {}, el("strong", {}, "Rien n'est privé"), " : tout inscrit qui connaît l'adresse lit la boîte."),
      el("li", {}, "Chaque mail est supprimé 1 h après réception, 20 mails au plus par boîte."),
    ),
  );
  champ.focus();
}
