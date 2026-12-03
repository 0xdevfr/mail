import "./style.css";
import { connecte, creerCompte, email, initialiser, seConnecter, seDeconnecter } from "./auth";
import { el, vider } from "./dom";
import { accueil } from "./vues/accueil";
import { boite } from "./vues/boite";
import { cles } from "./vues/cles";
import { mail } from "./vues/mail";

const app = document.getElementById("app") as HTMLElement;
const navigation = document.getElementById("navigation") as HTMLElement;
let nettoyer: (() => void) | void;

function navigationConnectee(): void {
  vider(
    navigation,
    el("a", { href: "#/cles" }, "Clés API"),
    el("span", { class: "compte" }, email() ?? ""),
    el("button", { type: "button", onclick: () => void seDeconnecter() }, "Déconnexion"),
  );
}

function pageConnexion(): void {
  vider(navigation);
  vider(
    app,
    el("h1", {}, el("span", { class: "accent" }, "Mail jetable"), ", en réception seule"),
    el(
      "p",
      {},
      "Recevez des mails sur n'importe quelle adresse du domaine, lisez-les ici ou par API, ils disparaissent au bout d'1 h. Un compte est nécessaire pour lire les boîtes.",
    ),
    el(
      "div",
      { class: "actions" },
      el("button", { type: "button", class: "principal", onclick: () => void seConnecter() }, "Se connecter"),
      el("button", { type: "button", onclick: () => void creerCompte() }, "Créer un compte"),
    ),
  );
}

function router(): void {
  if (typeof nettoyer === "function") nettoyer();
  nettoyer = undefined;
  if (!connecte()) {
    pageConnexion();
    return;
  }
  navigationConnectee();
  vider(app);
  const morceaux = window.location.hash.replace(/^#\/?/, "").split("/").map(decodeURIComponent);
  if (morceaux[0] === "b" && morceaux[1] && morceaux[2] === "m" && morceaux[3]) {
    nettoyer = mail(app, morceaux[1], morceaux[3]);
  } else if (morceaux[0] === "b" && morceaux[1]) {
    nettoyer = boite(app, morceaux[1]);
  } else if (morceaux[0] === "cles") {
    cles(app);
  } else {
    accueil(app);
  }
  window.scrollTo(0, 0);
}

initialiser()
  .catch(() => undefined)
  .finally(() => {
    window.addEventListener("hashchange", router);
    router();
  });
