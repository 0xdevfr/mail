import { Cle, creerCle, ErreurApi, listerCles, revoquerCle } from "../api";
import { config } from "../config";
import { copier, el, vider } from "../dom";
import { depuis } from "../temps";

const message = (e: unknown) => (e instanceof ErreurApi ? e.message : "Action impossible.");

export function cles(racine: HTMLElement): void {
  const liste = el("ul", { class: "liste-cles" });
  const etat = el("p", { class: "etat" }, "Chargement…");
  const nouvelle = el("div", { class: "nouvelle-cle", "aria-live": "polite" });
  const champ = el("input", { id: "nom-cle", type: "text", maxlength: "64", required: true, placeholder: "ex. : CI GitHub" });

  const afficher = (cles: Cle[]) => {
    etat.textContent = cles.length ? "" : "Aucune clé active.";
    vider(
      liste,
      ...cles.map((c) =>
        el(
          "li",
          {},
          el("span", { class: "nom" }, c.nom),
          el("code", {}, `${c.prefixe}…`),
          el(
            "span",
            { class: "meta" },
            `créée ${depuis(new Date(c.cree_le))} · ${c.derniere_utilisation ? `utilisée ${depuis(new Date(c.derniere_utilisation))}` : "jamais utilisée"}`,
          ),
          el(
            "button",
            {
              type: "button",
              class: "danger",
              onclick: async () => {
                if (!window.confirm(`Révoquer la clé « ${c.nom} » ? Elle cessera de fonctionner immédiatement.`)) return;
                try {
                  await revoquerCle(c.id);
                  await charger();
                } catch (e) {
                  window.alert(message(e));
                }
              },
            },
            "Révoquer",
          ),
        ),
      ),
    );
  };

  const charger = async () => {
    try {
      afficher(await listerCles());
    } catch (e) {
      etat.textContent = message(e);
    }
  };

  const formulaire = el(
    "form",
    {
      class: "creation-cle",
      onsubmit: async (e: Event) => {
        e.preventDefault();
        try {
          const cle = await creerCle(champ.value);
          champ.value = "";
          const bouton = el("button", { type: "button" }, "Copier");
          bouton.addEventListener("click", () => copier(cle.secret, bouton));
          vider(
            nouvelle,
            el("p", {}, el("strong", {}, "Copiez cette clé maintenant"), " : elle ne sera plus jamais affichée."),
            el("div", { class: "secret" }, el("code", { class: "accent" }, cle.secret), bouton),
          );
          await charger();
        } catch (err) {
          vider(nouvelle, el("p", { class: "erreur" }, message(err)));
        }
      },
    },
    el("label", { for: "nom-cle" }, "Nom de la nouvelle clé"),
    el("div", { class: "ligne-saisie" }, champ, el("button", { type: "submit", class: "principal" }, "Créer")),
  );

  racine.append(
    el("h1", {}, el("span", { class: "accent" }, "Clés API")),
    el(
      "p",
      { class: "rappel" },
      "Envoyez la clé dans l'en-tête ",
      el("code", {}, "Authorization: Bearer bvd_…"),
      ". Contrat : ",
      el("a", { href: `${config.api}/v1/openapi.json`, target: "_blank", rel: "noopener noreferrer" }, "OpenAPI"),
      ".",
    ),
    formulaire,
    nouvelle,
    etat,
    liste,
  );
  void charger();
}
