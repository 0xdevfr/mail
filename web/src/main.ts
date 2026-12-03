import "./style.css";
import { connecte, email, initialiser, seDeconnecter } from "./auth";
import { config } from "./config";
import { el, vider } from "./dom";
import { icone } from "./icones";
import { normaliserBoite } from "./noms";
import { accueil } from "./vues/accueil";
import { boite } from "./vues/boite";
import { cles } from "./vues/cles";
import { connexion } from "./vues/connexion";

const app = document.getElementById("app") as HTMLElement;
const barre = document.getElementById("barre") as HTMLElement;
let nettoyer: (() => void) | void;
let vueBoite: { nom: string; selectionner: (id: string | null) => void; fermer: () => void } | null = null;

function champAller(nomActuel: string | null): HTMLFormElement {
  const champ = el("input", {
    type: "text",
    name: "boite",
    class: "champ-aller",
    autocomplete: "off",
    spellcheck: "false",
    placeholder: "Aller à une boîte",
    "aria-label": "Aller à une boîte",
    value: nomActuel ?? undefined,
  });
  return el(
    "form",
    {
      class: "aller",
      role: "search",
      onsubmit: (e: Event) => {
        e.preventDefault();
        const nom = normaliserBoite(champ.value);
        if (nom) window.location.hash = `#/b/${encodeURIComponent(nom)}`;
        else champ.setAttribute("aria-invalid", "true");
      },
    },
    champ,
    el("span", { class: "suffixe" }, `@${config.domaine}`),
  );
}

function dessinerBarre(page: string, nomActuel: string | null): void {
  if (!connecte()) {
    vider(barre, el("a", { class: "marque", href: "#/" }, icone("boite", 20), "Buvard"));
    return;
  }
  vider(
    barre,
    el("a", { class: "marque", href: "#/" }, icone("boite", 20), "Buvard"),
    page === "accueil" ? el("span", { class: "espace" }) : champAller(nomActuel),
    el(
      "nav",
      { class: "navigation", "aria-label": "Compte" },
      el("a", { href: "#/cles", "aria-current": page === "cles" ? "page" : undefined }, icone("cle"), el("span", {}, "Clés API")),
      el("span", { class: "compte", title: email() ?? "" }, email() ?? ""),
      el(
        "button",
        { type: "button", class: "discret", onclick: () => void seDeconnecter(), title: "Se déconnecter" },
        icone("sortie"),
        el("span", { class: "masque-etroit" }, "Déconnexion"),
      ),
    ),
  );
}

function router(): void {
  const morceaux = window.location.hash.replace(/^#\/?/, "").split("/").filter(Boolean).map(decodeURIComponent);
  if (!connecte()) {
    vueBoite?.fermer();
    vueBoite = null;
    dessinerBarre("connexion", null);
    vider(app);
    connexion(app);
    return;
  }
  if (morceaux[0] === "b" && morceaux[1]) {
    const nom = normaliserBoite(morceaux[1]);
    if (!nom) {
      window.location.hash = "#/";
      return;
    }
    const id = morceaux[2] === "m" ? (morceaux[3] ?? null) : (morceaux[2] ?? null);
    if (vueBoite && vueBoite.nom === nom) {
      vueBoite.selectionner(id);
      return;
    }
    if (typeof nettoyer === "function") nettoyer();
    vueBoite?.fermer();
    dessinerBarre("boite", nom);
    vider(app);
    vueBoite = boite(app, nom, id);
    nettoyer = undefined;
    return;
  }
  if (typeof nettoyer === "function") nettoyer();
  vueBoite?.fermer();
  vueBoite = null;
  vider(app);
  if (morceaux[0] === "cles") {
    dessinerBarre("cles", null);
    nettoyer = cles(app);
  } else {
    dessinerBarre("accueil", null);
    nettoyer = accueil(app);
  }
  window.scrollTo(0, 0);
}

initialiser()
  .catch(() => undefined)
  .finally(() => {
    window.addEventListener("hashchange", router);
    router();
  });
