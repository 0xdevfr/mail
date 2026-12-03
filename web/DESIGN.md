# Buvard : système visuel

Client mail d'outil de développement, dans la lignée de Mailpit et Mailtrap : liste à gauche, lecture à droite, rien qui ne serve à lire ou à copier un mail. Le monde visuel apporte quatre choses seulement : une typographie système, une palette de neutres froids, une densité de liste serrée et un accent sarcelle unique.

## Principes

- La voie standard, jouée sans ironie : chaque motif doit être celui qu'un développeur reconnaît sans réfléchir (champ d'adresse avec suffixe, onglets HTML / Texte / En-têtes / Source, raccourcis j/k).
- Un seul accent. Le sarcelle marque l'action principale, le non-lu, la sélection et le focus. Rien d'autre n'est coloré, sauf l'ambre (expiration proche) et le rouge (suppression, erreur).
- Le contenu du mail n'est jamais restylé : il s'affiche dans une iframe isolée, sur fond blanc même en thème sombre, comme dans un vrai client.
- Rien n'est enregistré dans le navigateur : pas d'historique de boîtes, pas de préférence stockée. L'état lu / non lu vit en mémoire et disparaît au rechargement ; seul le jeton de connexion est gardé en `sessionStorage`, le temps de l'onglet.
- Pas d'eyebrows, pas de dégradés, pas de bordure latérale de couleur, pas de glyphes à la place d'icônes, pas de modale : les confirmations destructives se font au second clic sur le bouton.

## Couleurs

Définies dans `src/style.css` sur `:root`, redéfinies sous `prefers-color-scheme: dark`.

| Jeton | Clair | Sombre | Usage |
|---|---|---|---|
| `--fond` | `#ffffff` | `#121519` | Volet de lecture, pages |
| `--fond-2` | `#f3f5f7` | `#181c21` | Barre, colonne de liste, blocs de code |
| `--fond-3` | `#e9edf1` | `#20252b` | Survol |
| `--bord` | `#dce1e6` | `#2a3038` | Séparateurs |
| `--bord-fort` | `#c3cad2` | `#3a424c` | Contours de champs et boutons |
| `--texte` | `#14181d` | `#e7eaee` | Texte principal |
| `--texte-2` | `#56606b` | `#9ba5b0` | Libellés, métadonnées |
| `--accent` | `#0b6b74` | `#4dc0ca` | Action principale, non-lu, focus |
| `--accent-pale` | `#e2f0f1` | `#12343a` | Ligne sélectionnée, halo de focus |
| `--ambre` | `#8a5300` | `#e5a83f` | Expiration dans moins de 5 min |
| `--rouge` | `#b42318` | `#f47b70` | Suppression, erreurs |
| `--succes` | `#1b7a43` | `#5cc98b` | Pastille « En direct », copie réussie |

Les paires texte / fond respectent le contraste AA.

## Typographie

- Pile système (`--police`) pour l'interface, pile mono (`--chasse`) pour tout ce qui se copie : adresses, clés, commandes, en-têtes, source.
- Échelle fixe : 12, 13, 14 (corps), 16, 18, 22, 26 px. Chiffres tabulaires partout.
- Graisses : 400 et 600 ; 650 pour les titres de page.

## Mise en page

- Barre de 52 px : marque, champ « Aller à une boîte » (masqué sur l'accueil), Clés API, compte, Déconnexion.
- Vue boîte : grille `minmax(300px, 400px) / 1fr` sur toute la hauteur. Sous 860 px, un seul volet à la fois avec un lien retour. Sous 640 px, libellés de la barre remplacés par les icônes et formulaires en colonne.
- Pages simples (accueil, connexion, clés) : colonne centrée de 512 px, 832 px pour le tableau des clés.
- Espacements multiples de 4 px ; rayon de 6 px.

## Composants

- **Ligne de mail** : point non-lu, expéditeur (nom seul, adresse en infobulle), heure, objet, « reste X ». Non-lu en 600, lu en `--texte-2`. Sélection par `--accent-pale`, sans contour.
- **Indicateur de flux** : pastille et libellé, « En direct », « Connexion… » ou « Reconnexion… ».
- **Bouton** : secondaire par défaut (contour `--bord-fort`), principal en sarcelle plein, une seule action principale par vue.
- **Copier** : le libellé devient « Copié » avec l'icône de validation pendant 1,5 s.
- **Onglets** : soulignement sarcelle, navigation au clavier par flèches ; un onglet sans contenu est grisé.
- **Squelettes** : blocs `--os` qui pulsent, désactivés avec `prefers-reduced-motion`.
- **Icônes** : SVG maison à trait de 1,5 px dans `src/icones.ts`, toujours accompagnées d'un libellé ou d'un `aria-label`.

## Thème de connexion

`deploy/keycloak/themes/buvard` reprend les mêmes couleurs (fond `--fond-2`, carte blanche bordée, bouton sarcelle) pour que le passage de l'UI à Keycloak ne change pas d'identité.
