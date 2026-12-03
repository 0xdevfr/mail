import { config } from "../config";
import { el } from "../dom";
import { icone } from "../icones";
import { nomAleatoire, normaliserBoite } from "../noms";

export function accueil(racine: HTMLElement): () => void {
  const ouvrir = (nom: string) => {
    window.location.hash = `#/b/${encodeURIComponent(nom)}`;
  };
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
  const aide = el("p", { class: "aide", id: "aide-boite" }, "Lettres minuscules, chiffres, « . », « _ » ou « - ». Un « +tag » est ignoré.");
  racine.append(
    el(
      "section",
      { class: "page etroite" },
      el("h1", {}, "Ouvrir une boîte"),
      el(
        "form",
        {
          class: "ouverture",
          novalidate: true,
          onsubmit: (e: Event) => {
            e.preventDefault();
            const nom = normaliserBoite(champ.value);
            if (!nom) {
              champ.setAttribute("aria-invalid", "true");
              aide.classList.add("erreur");
              aide.textContent = "Ce nom n'est pas valide : lettres minuscules, chiffres, « . », « _ » ou « - », 64 caractères au plus.";
              champ.focus();
              return;
            }
            ouvrir(nom);
          },
        },
        el("label", { for: "nom-boite" }, "Adresse"),
        el("div", { class: "groupe-saisie" }, champ, el("span", { class: "suffixe" }, `@${config.domaine}`)),
        aide,
        el(
          "div",
          { class: "actions" },
          el("button", { type: "submit", class: "principal" }, "Ouvrir la boîte"),
          el("button", { type: "button", onclick: () => ouvrir(nomAleatoire()) }, icone("hasard"), "Nom au hasard"),
        ),
      ),
      el(
        "p",
        { class: "note" },
        "Les boîtes ne sont pas privées : tout inscrit qui connaît l'adresse la lit. Chaque mail est supprimé 1 h après réception.",
      ),
    ),
  );
  champ.focus();
  return () => undefined;
}
