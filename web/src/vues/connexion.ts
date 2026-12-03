import { creerCompte, seConnecter } from "../auth";
import { config } from "../config";
import { el } from "../dom";

export function connexion(racine: HTMLElement): void {
  racine.append(
    el(
      "section",
      { class: "page etroite connexion" },
      el("h1", {}, "Des adresses jetables pour tester vos mails"),
      el(
        "p",
        { class: "chapo" },
        "Écrivez à n'importe quelle adresse ",
        el("code", {}, `@${config.domaine}`),
        ", lisez le mail ici ou par API quelques secondes plus tard. Il s'efface au bout d'une heure.",
      ),
      el(
        "div",
        { class: "actions" },
        el("button", { type: "button", class: "principal", onclick: () => void seConnecter() }, "Se connecter"),
        el("button", { type: "button", onclick: () => void creerCompte() }, "Créer un compte"),
      ),
      el(
        "dl",
        { class: "faits" },
        el("dt", {}, "Réception seule"),
        el("dd", {}, "Aucun envoi, aucune réponse, aucun transfert."),
        el("dt", {}, "Rien n'est privé"),
        el("dd", {}, "Tout inscrit qui connaît une adresse peut lire sa boîte."),
        el("dt", {}, "Une heure, vingt mails"),
        el("dd", {}, "Chaque mail est supprimé 1 h après réception ; une boîte en garde 20 au plus."),
      ),
    ),
  );
}
