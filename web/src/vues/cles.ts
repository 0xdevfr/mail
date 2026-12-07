import { Cle, creerCle, ErreurApi, listerCles, revoquerCle } from "../api";
import { config } from "../config";
import { confirmerAuSecondClic, copier, el, vider } from "../dom";
import { icone } from "../icones";
import { dateComplete, depuis } from "../temps";

const message = (e: unknown, defaut: string) => (e instanceof ErreurApi ? e.message : defaut);

export const commandeClaudeCode = (secret: string) =>
  `claude mcp add --transport http oxlab ${config.api}/mcp \\\n  --header "Authorization: Bearer ${secret}"`;

function blocCommande(texte: string, nom: string): HTMLElement {
  const bouton = el("button", { type: "button", class: "copier", title: `Copier ${nom}` }, icone("copier"), el("span", { class: "libelle" }, "Copier"));
  bouton.addEventListener("click", () => void copier(texte.replace(/ \\\n\s+/g, " "), bouton));
  return el("div", { class: "bloc-commande" }, el("pre", { class: "commande" }, el("code", {}, texte)), bouton);
}

export function cles(racine: HTMLElement): () => void {
  let actif = true;
  const zone = el("div", { class: "zone-cles" });
  const nouvelle = el("div", { "aria-live": "polite" });
  const erreurCreation = el("p", { class: "erreur", role: "alert" });
  const champ = el("input", { id: "nom-cle", type: "text", maxlength: "64", required: true, autocomplete: "off", placeholder: "CI GitHub, poste de Paul…" });
  const boutonCreer = el("button", { type: "submit", class: "principal" }, "Créer la clé");

  const exemple = `curl -H "Authorization: Bearer oxl_…" \\\n  "${config.api}/v1/boxes/<nom>/messages"`;

  const dessiner = (liste: Cle[]) => {
    if (liste.length === 0) {
      vider(zone, el("p", { class: "calme" }, "Aucune clé active. Créez-en une pour lire les boîtes depuis vos scripts ou votre CI."));
      return;
    }
    vider(
      zone,
      el(
        "table",
        { class: "tableau" },
        el("thead", {}, el("tr", {}, el("th", { scope: "col" }, "Nom"), el("th", { scope: "col" }, "Clé"), el("th", { scope: "col" }, "Créée"), el("th", { scope: "col" }, "Dernière utilisation"), el("th", { scope: "col" }, el("span", { class: "visuellement-cache" }, "Actions")))),
        el(
          "tbody",
          {},
          ...liste.map((c) => {
            const revoquer = el("button", { type: "button", class: "danger-discret" }, el("span", { class: "libelle" }, "Révoquer"));
            confirmerAuSecondClic(revoquer, "Confirmer", async () => {
              try {
                await revoquerCle(c.id);
                await charger();
              } catch (e) {
                window.alert(message(e, "Révocation impossible, réessayez."));
              }
            });
            const cree = new Date(c.cree_le);
            const utilisee = c.derniere_utilisation ? new Date(c.derniere_utilisation) : null;
            return el(
              "tr",
              {},
              el("td", { class: "nom-cle" }, c.nom),
              el("td", {}, el("code", {}, `${c.prefixe}…`)),
              el("td", { "data-libelle": "Créée" }, el("time", { datetime: c.cree_le, title: dateComplete(cree) }, depuis(cree))),
              el("td", { "data-libelle": "Utilisée" }, utilisee ? el("time", { datetime: c.derniere_utilisation ?? "", title: dateComplete(utilisee) }, depuis(utilisee)) : el("span", { class: "calme" }, "Jamais")),
              el("td", { class: "cellule-action" }, revoquer),
            );
          }),
        ),
      ),
    );
  };

  const charger = async () => {
    try {
      const liste = await listerCles();
      if (actif) dessiner(liste);
    } catch (e) {
      if (actif) vider(zone, el("div", { class: "vide" }, el("p", { class: "erreur" }, message(e, "Chargement impossible.")), el("button", { type: "button", onclick: () => void charger() }, "Réessayer")));
    }
  };

  const formulaire = el(
    "form",
    {
      class: "creation",
      onsubmit: async (e: Event) => {
        e.preventDefault();
        erreurCreation.textContent = "";
        if (!champ.value.trim()) {
          erreurCreation.textContent = "Donnez un nom à la clé pour la reconnaître plus tard.";
          champ.focus();
          return;
        }
        boutonCreer.disabled = true;
        try {
          const cle = await creerCle(champ.value);
          champ.value = "";
          const bouton = el("button", { type: "button", class: "copier" }, icone("copier"), el("span", { class: "libelle" }, "Copier"));
          bouton.addEventListener("click", () => void copier(cle.secret, bouton));
          vider(
            nouvelle,
            el(
              "div",
              { class: "secret" },
              el("p", {}, el("strong", {}, `Clé « ${cle.nom} » créée.`), " Copiez-la maintenant : elle ne sera plus jamais affichée."),
              el("div", { class: "ligne-secret" }, el("code", {}, cle.secret), bouton),
              el("p", { class: "aide-secret" }, "Pour l'ajouter à Claude Code :"),
              blocCommande(commandeClaudeCode(cle.secret), "la commande Claude Code"),
            ),
          );
          await charger();
        } catch (err) {
          erreurCreation.textContent = message(err, "Création impossible, réessayez.");
        } finally {
          boutonCreer.disabled = false;
        }
      },
    },
    el("label", { for: "nom-cle" }, "Nom de la nouvelle clé"),
    el("div", { class: "groupe-action" }, champ, boutonCreer),
    erreurCreation,
  );

  racine.append(
    el(
      "section",
      { class: "page" },
      el("h1", {}, "Clés API"),
      el(
        "p",
        { class: "chapo" },
        "Une clé lit toutes les boîtes, comme votre compte, mais ne peut pas créer d'autres clés. Contrat complet : ",
        el("a", { href: `${config.api}/v1/openapi.json`, target: "_blank", rel: "noopener noreferrer" }, "OpenAPI"),
        ".",
      ),
      formulaire,
      nouvelle,
      zone,
      el("h2", {}, "Utilisation"),
      el("h3", { class: "sous-titre-utilisation" }, "API REST"),
      blocCommande(exemple, "la commande curl"),
      el("h3", { class: "sous-titre-utilisation" }, "Serveur MCP dans Claude Code"),
      el(
        "p",
        { class: "calme aide-mcp" },
        "Les outils lister_mails, lire_mail, attendre_mail, source_mail et supprimer_mail deviennent disponibles dans Claude Code. Remplacez oxl_… par votre clé.",
      ),
      blocCommande(commandeClaudeCode("oxl_…"), "la commande Claude Code"),
    ),
  );
  vider(zone, el("div", { class: "squelette-tableau", "aria-busy": "true" }, el("span", { class: "os os-ligne" }), el("span", { class: "os os-ligne" }), el("span", { class: "os os-ligne court" })));
  void charger();
  return () => {
    actif = false;
  };
}
