# Surface : UI web de Buvard (toutes les pages)

Mode : Operate. Tâche : ouvrir une boîte, voir arriver un mail, le lire, copier un code ; gérer ses clés API.

## Direction contract

THESIS : un client mail d'outil dev, familier au premier coup d'œil (liste à gauche, lecture à droite, onglets HTML/Texte/En-têtes/Source), qui refuse la page « mail jetable » grise et chargée comme la landing en dégradé.

OWN-WORLD : neutres froids légèrement bleutés, une seconde couche neutre pour la barre et la liste, un seul accent sarcelle pour l'action principale, la sélection et l'état « en direct » ; ambre réservé à l'expiration proche, rouge à la suppression. Pile système, une seule famille, échelle fixe 1,125 ; chasse fixe uniquement pour adresses, codes et source. Icônes SVG d'un seul trait 1,5.

STORY : je tape un nom ou j'en tire un au hasard, je copie l'adresse, le mail arrive en tête sans recharger, je l'ouvre, je copie le code, il s'efface au bout d'une heure.

FIRST VIEWPORT : barre supérieure (Buvard, champ « aller à une boîte », Clés API, compte) ; à gauche l'en-tête de boîte (adresse en chasse fixe, Copier, indicateur En direct, compteur n/20) puis la liste ; à droite le mail ouvert ou, boîte vide, l'adresse et l'exemple d'API pour attendre un mail.

FORM : voie standard (standing exit) ; seed: none (pinned) « Standard du marché », barre de finition « Mailpit / Mailtrap ».

FINISH : unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
