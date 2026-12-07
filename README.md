# oxlab

Mail jetable en réception seule, outil de la marque oxlab.fr : toute adresse `*@in.oxlab.fr` reçoit, chaque mail vit 1 h, et un compte Keycloak (realm `jetable`) est nécessaire pour lire, par l'UI web ou par une API à clé.

| Rôle | Hôte | Variable du compose |
| --- | --- | --- |
| Adresses jetables et MX | `in.oxlab.fr` (MX `mx.in.oxlab.fr`) | `DOMAINE_RECEPTION` |
| UI web | `mail.oxlab.fr` | `HOTE_WEB` |
| API | `api.mail.oxlab.fr` | `HOTE_API` |

La racine `oxlab.fr` reste libre pour les autres outils.

## Architecture

| Composant | Dossier | Rôle |
| --- | --- | --- |
| `oxlab-core` | `crates/core` | Noms de boîte, limites, stockage Redis (scripts Lua), analyse des mails, diffusion pub/sub |
| `oxlab-smtp` | `crates/smtp` | Serveur SMTP en réception seule (port 25), purge chaque minute, métriques Prometheus |
| `oxlab-api` | `crates/api` | API REST Axum : boîtes, long-polling, SSE, clés API, OpenAPI, serveur MCP |
| UI web | `web` | Vite + TypeScript, servie par nginx |
| Déploiement | `deploy` | Dockerfiles, `compose.yml` pour Dokploy, realm et thème Keycloak |

Le SMTP écrit dans Redis, l'API y lit et s'abonne aux arrivées. Postgres ne garde que les clés API, Keycloak que les comptes. Aucun mail n'est écrit sur disque : Redis tourne sans RDB ni AOF.

### Clés Redis

| Clé | Type | Contenu | Durée |
| --- | --- | --- | --- |
| `msg:<id>` | hash | `.eml` brut, expéditeur, sujet, date, taille, boîte | TTL 1 h |
| `box:<nom>` | sorted set | ids par date, tronqué à 20 | TTL 1 h, renouvelé à chaque mail |
| `bytes:total` | compteur | octets de mails en mémoire | permanent |
| `expiry` | sorted set | `id\|taille\|boîte` par date d'expiration | permanent |
| canal `box:<nom>` | pub/sub | id du mail arrivé | aucune |
| `rl:*` | sorted set | fenêtres glissantes du rate limit | 1 fenêtre |

## Développement

Prérequis : Rust stable, Node 22, Redis et Postgres locaux.

```bash
export TEST_REDIS_URL=redis://127.0.0.1:6379/15
export TEST_DATABASE_URL=postgres://oxlab:oxlab@127.0.0.1/oxlab_test
scripts/check.sh
```

Sans `TEST_REDIS_URL` et `TEST_DATABASE_URL`, les tests d'intégration sont ignorés. Ils vident la base Redis indiquée : utilisez un numéro de base dédié.

Lancer en local :

```bash
SMTP_DOMAINE=in.localhost cargo run -p oxlab-smtp
DATABASE_URL=postgres://… KEYCLOAK_URL=http://localhost:8180 KEYCLOAK_SECRET_API=… ORIGINES_AUTORISEES=http://localhost:5173 cargo run -p oxlab-api
cd web && npm run dev
```

L'UI lit sa configuration dans `web/public/config.js` en local, et dans `/config.js` généré au démarrage du conteneur en production.

## Configuration

### SMTP

| Variable | Défaut | Rôle |
| --- | --- | --- |
| `SMTP_DOMAINE` | requis | Domaine de réception : `in.oxlab.fr` |
| `SMTP_NOM_HOTE` | `mx.<SMTP_DOMAINE>` | Nom annoncé dans la bannière et `Received:` |
| `SMTP_ECOUTE` | `0.0.0.0:2525` | Adresse d'écoute (le compose publie 25 → 2525) |
| `REDIS_URL` | `redis://127.0.0.1:6379` | |
| `TLS_CERTIFICAT`, `TLS_CLE` | absents | PEM du certificat de `mx.in.oxlab.fr`, relus chaque minute ; sans eux, pas de STARTTLS |
| `PLAFOND_MEMOIRE_OCTETS` | 536870912 | Au-delà, `452` |
| `MAX_CONNEXIONS`, `MAX_CONNEXIONS_PAR_IP` | 200, 10 | |
| `DELAI_COMMANDE_SECONDES`, `DUREE_MAX_SESSION_SECONDES` | 30, 120 | |
| `METRIQUES_ECOUTE` | `0.0.0.0:9025` | `/metrics` et `/sante`, réseau interne seulement |

### API

| Variable | Défaut | Rôle |
| --- | --- | --- |
| `DATABASE_URL` | requis | Migrations appliquées au démarrage |
| `REDIS_URL` | `redis://127.0.0.1:6379` | |
| `KEYCLOAK_URL` | requis | Adresse publique de Keycloak, celle qui figure dans l'`iss` des jetons |
| `KEYCLOAK_URL_INTERNE` | `KEYCLOAK_URL` | Adresse utilisée par l'API pour joindre Keycloak (clés JWKS, compte de service, admin), par exemple `http://<conteneur-keycloak>:8080` sur le réseau Docker partagé |
| `KEYCLOAK_REALM` | `jetable` | |
| `KEYCLOAK_CLIENT_WEB` | `oxlab-web` | Client public de l'UI, vérifié dans `azp` |
| `KEYCLOAK_CLIENT_API`, `KEYCLOAK_SECRET_API` | `oxlab-api`, requis | Compte de service qui vérifie qu'un compte n'est pas désactivé |
| `ORIGINES_AUTORISEES` | vide | CORS, séparées par des virgules |
| `LIMITE_PAR_CLE`, `LIMITE_PAR_IP`, `FENETRE_LIMITE_SECONDES` | 120, 300, 60 | Rate limit en fenêtre glissante |
| `FLUX_MAX_PAR_COMPTE` | 5 | SSE et long-polling simultanés par clé ou session |
| `PROXY_DE_CONFIANCE` | `true` | IP client lue dans `X-Real-Ip` posé par Traefik |

## Serveur MCP

L'API expose un serveur MCP sur `https://api.mail.oxlab.fr/mcp` (transport Streamable HTTP, sans session, réponses JSON). Il exige une clé API `oxl_` en `Authorization: Bearer`, à créer depuis l'UI web : un jeton de session est refusé (`403 cle_requise`). La clé est soumise au même rate limit que l'API REST et `attendre_mail` compte parmi les flux simultanés.

| Outil | Rôle |
| --- | --- |
| `lister_mails` | Mails d'une boîte, du plus récent au plus ancien |
| `lire_mail` | Résumé, corps texte, pièces jointes ; HTML et en-têtes en option |
| `attendre_mail` | Attend un mail (30 s au plus), après l'appel ou après un identifiant |
| `source_mail` | Source `.eml` brute, tronquée à 100 000 caractères |
| `supprimer_mail` | Supprime un mail |

Avec Claude Code :

```bash
claude mcp add --transport http oxlab https://api.mail.oxlab.fr/mcp --header "Authorization: Bearer oxl_…"
```

Avec un client configuré en JSON :

```json
{
  "mcpServers": {
    "oxlab": {
      "type": "http",
      "url": "https://api.mail.oxlab.fr/mcp",
      "headers": { "Authorization": "Bearer oxl_…" }
    }
  }
}
```

## Déploiement

1. **Keycloak** : générer le realm puis l'importer (console d'admin, « Create realm », ou `kc.sh import`).
   ```bash
   deploy/keycloak/generer-realm.sh in.oxlab.fr mail.oxlab.fr > realm-jetable.json
   ```
   Renseigner ensuite le SMTP du realm (celui de plbls.fr), régénérer le secret du client `oxlab-api`, et copier `deploy/keycloak/themes/oxlab` dans les thèmes de Keycloak.
2. **DNS** : `MX in.oxlab.fr` → `mx.in.oxlab.fr` ; `A mx.in.oxlab.fr` → IP du VPS, **non proxifié** chez Cloudflare ; `mail.oxlab.fr` et `api.mail.oxlab.fr` vers Traefik. PTR de l'IP réglé chez OVH (conseillé).
3. **Certificat SMTP** : déposer `mx.crt` et `mx.key` dans `CHEMIN_CERTIFICATS` (certbot en DNS-01, ou export depuis Traefik). Le SMTP les recharge sans redémarrer.
4. **Pare-feu** : ouvrir le port 25 entrant.
5. **Dokploy** : application compose sur `deploy/compose.yml`, variables d'après `deploy/.env.exemple`.

### Images publiées

Le workflow `.github/workflows/images.yml` construit `oxlab-smtp`, `oxlab-api` et `oxlab-web` (linux/amd64) et les pousse sur `ghcr.io/0xdevfr/` :

| Déclencheur | Étiquettes |
|---|---|
| tag `oxlab-vX.Y.Z` | `X.Y.Z`, `X.Y`, `latest`, `sha-…` |
| push sur `main` | `main`, `sha-…` |
| lancement manuel | nom de la branche, `sha-…` |
| pull request | construit sans pousser |

Les packages héritent de la visibilité du dépôt (public aujourd'hui) ; elle se change dans les réglages de chaque package. Pour déployer sans construire sur le VPS, remplacer dans `deploy/compose.yml` chaque bloc `build:` par `image: ghcr.io/0xdevfr/oxlab-<service>:X.Y.Z`.

Logs : une ligne JSON par session SMTP (IP, HELO, destinataires, taille, code), jamais le contenu. Postgres entre dans les backups Dokploy ; Redis n'est pas sauvegardé.

## Choix faits sur les points ouverts

- Connexion de l'UI : PKCE direct sur le client public `oxlab-web`, jeton d'accès envoyé en `Bearer` à l'API.
- Redis partagé, plafond suivi par le compteur `bytes:total`.
- Suppression manuelle d'un mail : ouverte à tout lecteur.
- Rate limit : 120 requêtes/min par clé ou session, 300/min par IP, réglables.
- SPF/DKIM : pas d'affichage pour l'instant.
