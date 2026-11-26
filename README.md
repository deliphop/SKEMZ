# SKEMZ

Schémas techniques (flux de signal, câblage, régie) sur un tableau blanc local, écrit en Rust avec egui. Pas de compte, pas de cloud, aucune connexion réseau.

SKEMZ s'appelait « Tableau » jusqu'à la version 0.5.

## Installer sur macOS

1. Installer les outils de compilation d'Apple (une seule fois) :
   ```sh
   xcode-select --install
   ```
2. Installer Rust (une seule fois) :
   ```sh
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```
   Puis fermer et rouvrir le Terminal.
3. Dans le dossier du projet :
   ```sh
   ./creer-app-mac.sh
   ```
   La première compilation prend quelques minutes (téléchargement et compilation des dépendances). Elle produit `SKEMZ.app`, à glisser dans `/Applications`.

Pour lancer sans créer l'app : `cargo run --release`.

## Partager avec des collègues (Mac, Windows, Linux)

Les versions à distribuer, une par système :

| Fichier | Pour | Comment |
|---|---|---|
| `SKEMZ-x.y.z-pour-Windows.exe` | Windows 10/11 64 bits | Installateur sans droits administrateur : menu Démarrer, bureau, double-clic sur un `.board`, désinstallation dans Paramètres |
| `SKEMZ-x.y.z-Windows-portable.zip` | Windows, sans installation (clé USB) | `SKEMZ.exe` à lancer tel quel |
| `SKEMZ-x.y.z-x86_64.AppImage` | Ubuntu 20.04+, Debian 10+, Fedora 29+… (PC x86_64) | Un seul fichier : le rendre exécutable, double-clic |
| `SKEMZ-x.y.z-Mac.zip` | Mac Intel et Apple Silicon, macOS 11+ | `SKEMZ.app` à glisser dans Applications |

Chaque paquet contient un guide en français pour le collègue (sources dans `distribution-guides/`). L'app n'étant pas signée (c'est payant chez Apple et Microsoft), macOS et Windows affichent un avertissement au premier lancement ; le guide explique comment passer outre.

Rien n'est mis en ligne : on transmet les fichiers par mail, disque partagé ou clé USB.

**Les construire.** Deux chemins :

- **Depuis Linux, les quatre d'un coup** : `./construire-paquets.sh` (prérequis en tête du script : zig, cargo-zigbuild, nsis, windres, llvm, rcodesign, appimagetool). Pour le Mac, il faut un kit `MacOSX*.sdk` (variable `SDKROOT`). Ce kit fait partie de Xcode, dont la licence en réserve l'usage aux Mac : c'est une zone grise, à toi de voir. La version Mac ainsi produite est signée « ad hoc » comme celle faite sur un Mac.
- **Depuis un Mac** : `./construire-tout.sh` (ou `./construire-tout.sh windows`…) produit des archives `.zip`/`.tar.gz` plus simples (pas d'installateur Windows, pas d'AppImage). Le premier lancement installe les cibles Rust et `zig` et prend une dizaine de minutes.

## Utilisation

| Action | Comment |
|---|---|
| Outils | Barre du haut, ou touches **V** sélection, **S** post-it, **R** rectangle, **O** ellipse, **T** texte, **G** tableau, **A** flèche |
| Créer | Clic (taille par défaut) ou glisser (taille libre) avec l'outil choisi |
| Texte libre | Double-clic dans le vide |
| Éditer un texte | Double-clic sur l'élément, ou **Entrée** quand il est sélectionné. **Échap** pour terminer |
| Mise en forme | Sélectionner une ou plusieurs formes (ou éditer) : une barre apparaît au-dessus. Police, taille, gras, italique, souligné, barré, alignement. Le style s'applique à tout le texte de la forme. **Cmd+B / Cmd+I / Cmd+U** marchent aussi pendant la frappe |
| Listes | Taper `- ` (ou `* `) en début de ligne crée une puce. **Entrée** continue la liste, **Entrée** sur une puce vide en sort. **Tab / Maj+Tab** changent le niveau (• ◦ ▪). Boutons **• Liste** et **1. Liste** dans la barre ; les numéros se recalculent seuls |
| Importer une image | **Fichier > Importer une image…** (**Maj+Cmd+K**) ou glisser un fichier PNG, JPEG ou SVG depuis le Finder. L'image est enregistrée dans le fichier `.board`. Redimensionner garde les proportions (**Maj** pour les libérer) |
| Tableau | Outil **Tableau** (**G**) : un clic crée un tableau de 3 × 3 prêt à remplir. Ou copier des cases dans Excel, Numbers ou Google Sheets puis **Cmd+V** sur le schéma. Voir la section dédiée plus bas |
| Bibliothèque | Bouton **Bibliothèque** (ou **Cmd+L**) : panneau à droite avec des symboles prêts (caméras, mélangeur, matrice, projecteur…). **Clic** sur une vignette : posée au centre de la vue. **Glisser** une vignette : posée là où tu lâches. Clic droit : renommer, afficher dans le dossier, supprimer. Voir la section dédiée plus bas |
| Exporter en PDF | **Fichier > Exporter en PDF…** (**Cmd+E**). Format ajusté au contenu, A4 ou A3, orientation, tout le tableau ou seulement la sélection. Le PDF est vectoriel : texte sélectionnable, logos SVG nets |
| Forme suivante | Survoler une forme ou une image fait apparaître 4 **+**. Clic : crée la forme suivante de ce côté, reliée par une flèche, prête à écrire. Glisser depuis un **+** : relie à l'élément visé, ou crée une forme là où tu lâches. Depuis une image, la forme créée est un rectangle standard |
| Relier | Outil flèche : glisser d'un élément à un autre. La flèche suit les éléments |
| Style de lien | Les liens sont coudés et choisissent seuls leurs côtés d'attache. Sélectionner un lien affiche dans la barre **Coudé / Droit**, puis les pointes : **→** (le signal va dans ce sens), **↔** (dans les deux sens) ou **—** (simple trait, quand il n'y a pas de sens : réseau, alimentation, intercom), **Pointillé** (sans fil, secours) et **Inverser** (échange départ et arrivée, ports de la fiche compris). Le lien suivant reprend les dernières pointes et le dernier trait choisis ; un embranchement reprend ceux de sa flèche mère |
| Déplacer un bout de flèche | Sélectionner la flèche, glisser le rond à son départ ou à sa pointe. Lâché **près d'un bord** : fixé à cet endroit précis (aimant au milieu du côté). Lâché **au centre d'une forme** : côté automatique. Lâché **sur une autre flèche** : embranchement. Lâché **dans le vide** : bout libre |
| Ajuster le tracé | Glisser les petites poignées au milieu des segments : le couloir se décale, des coudes s'ajoutent si besoin. **Route auto** dans la barre revient au tracé automatique |
| Embranchement | Outil flèche (ou **Option**+glisser) en partant d'une flèche existante. La branche garde la couleur de sa mère ; un point marque la jonction |
| Étiquette de flèche | **Entrée** quand elle est sélectionnée, ou bouton **Étiquette**. **Entrée** ou **Échap** pour terminer |
| Fiche d'un objet ou d'une flèche | Double-clic sur le symbole ou sur la flèche (voir « Fiches ») |
| Sélection multiple | **Maj**+clic, ou glisser dans le vide (lasso) |
| Repères | En déplaçant un bloc, il se cale sur les bords et centres des autres (lignes roses) et sur des **écarts égaux** (écart affiché en rose) : entre deux blocs, ou pour prolonger une série régulière. Le redimensionnement se cale aussi. **Cmd** maintenu : déplacement libre |
| Aligner / répartir | Avec 2 blocs ou plus sélectionnés, la barre propose : aligner à gauche, au centre, à droite, en haut, au milieu, en bas. Avec 3 ou plus : **répartir** horizontalement ou verticalement (écarts égaux, les blocs des extrémités ne bougent pas) |
| Redimensionner | Poignée en bas à droite de l'élément sélectionné |
| Couleur | Pastilles de la barre : s'appliquent à la sélection et aux prochains éléments |
| Opacité | Menu **Opacité** de la barre au-dessus de la sélection : **fond**, **contour** et **texte** réglables séparément, de 0 à 100 % (pour une image : son opacité). Pratique pour une zone « Régie » ou « Plateau » en fond, texte bien lisible. **Tout opaque** remet à 100 % |
| Ordre des calques | Menu **Ordre** : **Premier plan** (**Cmd+Maj+]**), **Avancer** (**Cmd+]**), **Reculer** (**Cmd+[**), **Arrière-plan** (**Cmd+Maj+[**). Avancer et reculer passent le bloc au-dessus (ou en dessous) du bloc qu'il chevauche. Déplacer un bloc ne change pas son plan |
| Déplacer la vue | Défilement deux doigts, **Espace**+glisser, ou clic droit/milieu+glisser |
| Zoom | Pincer, ou **Cmd**+molette. **Cmd+0** = 100 %, **Cmd+1** = tout voir |
| Supprimer | **Retour arrière** ou **Suppr** |
| Annuler / Rétablir | **Cmd+Z** / **Maj+Cmd+Z** |
| Dupliquer | **Cmd+D** |
| Copier / Coller | **Cmd+C** / **Cmd+V**, y compris avec les autres apps : coller du texte venu d'ailleurs crée un post-it |
| Déplacer finement | Flèches du clavier (**Maj** = pas de 10) |
| Fichier | **Cmd+N** nouveau, **Cmd+O** ouvrir, **Cmd+S** enregistrer, **Maj+Cmd+S** enregistrer sous |

## Tableaux

Un tableau se comporte comme un bloc : il se déplace, se relie par des flèches, a ses « + » et se cale sur les repères.

- **Remplir** : double-clic sur une case (ou **Entrée** quand le tableau est sélectionné). **Tab** passe à la case suivante ; Tab dans la dernière case ajoute une ligne. **Maj+Tab** recule, **Entrée** descend, **Échap** termine.
- **Coller depuis un tableur** : sur le schéma, crée un nouveau tableau ; dans une case en cours d'édition, remplit à partir de cette case (et agrandit le tableau si besoin). Une colonne copiée seule (sans tabulation) se colle seulement de cette seconde façon : sur le schéma, elle deviendrait un post-it.
- **Copier vers un tableur** : sélectionner le tableau, **Cmd+C**, puis coller dans Excel : les valeurs arrivent dans les cases.
- **Lignes et colonnes** : avec le tableau sélectionné, la barre propose **+ Ligne**, **+ Colonne**, **− Ligne**, **− Colonne** (par rapport à la dernière case cliquée) et **En-tête** (première ligne en titres). Glisser le bord d'une colonne change sa largeur ; la poignée du coin élargit toutes les colonnes. La hauteur des lignes suit le texte.
- **Mise en forme** : police, taille, gras, italique… s'appliquent au tableau entier. Sans alignement choisi, les nombres sont à droite et le texte à gauche.

**Calculs.** Une case qui commence par `=` est une formule :

| Exemple | Résultat |
|---|---|
| `=B2*C2` | produit de deux cases (colonnes en lettres, lignes à partir de 1, en-tête compris, comme dans Excel) |
| `=(B2+B3)/2` | les 4 opérations et les parenthèses |
| `=SOMME(C2:C8)` | aussi `MOYENNE`, `MIN`, `MAX`, `NB` (nombre de cases chiffrées), ou leurs noms anglais `SUM`, `AVERAGE`, `COUNT` |
| `=SOMME(B2;B5;10)` | plusieurs arguments, séparés par `;` |
| `=C2*7,7%` | décimales avec `,` ou `.`, pourcentages |

Les nombres se lisent comme on les écrit : `1'200.50`, `1 200,50`, `CHF 300.–`, `12 %`. Un résultat s'affiche en écriture suisse (`8'400.50`), avec 2 décimales s'il n'est pas entier. Une erreur s'affiche en rouge : `#REF!` (case inexistante ou supprimée), `#DIV/0!`, `#CYCLE!` (formule qui dépend d'elle-même), `#VALEUR!` (texte dans un calcul), `#NOM?` (fonction inconnue), `#ERREUR!` (formule mal écrite).

Ajouter ou supprimer une ligne ou une colonne met les formules à jour, comme Excel. En plus : une ligne ajoutée juste sous la dernière ligne d'une somme placée plus bas entre dans la somme (le cas « ajouter un appareil au-dessus du total »).

## Fiches des objets et des flèches

**Double-clic sur un objet** (un symbole de la bibliothèque ou une image) : sa **fiche** s'ouvre. Pour un rectangle, une ellipse ou un post-it, le double-clic édite le texte ; la fiche est dans la barre au-dessus du bloc (**Fiche…**).

| Champ | Remarque |
|---|---|
| Nom | Facultatif. Vide : « Modèle N », par exemple « Caméra PTZ 2 ». Le numéro commence à 1 pour chaque modèle, il est donné à la pose puis ne bouge plus (supprimer la caméra 2 ne renumérote pas la 3). Une copie reçoit le numéro libre suivant. |
| Fabricant, Modèle | Le modèle est pré-rempli avec le nom du symbole. Le changer (« AW-UE150 ») change le nom par défaut. |
| Emplacement | Régie, plateau cour… |
| Adresse IP, Masque, Passerelle, DNS, VLAN, Adresse MAC | Contrôlés à la saisie : IPv4, masque `255.255.255.0` ou `/24`, plusieurs DNS séparés par des virgules, MAC `00:1A:2B:3C:4D:5E`. La fiche signale une **IP déjà utilisée** par un autre objet et une **passerelle hors du réseau**. |
| N° de série, Prix (CHF), Notes | Le prix est un prix unitaire, écrit comme on veut (`1'250`, `1250.50`). |

Chaque champ a sa coche **Sur le schéma** : les champs cochés s'affichent sous l'objet, à l'écran et dans le PDF (le nom en gras). Par défaut, seul le nom est coché. Un objet posé depuis la bibliothèque reçoit sa fiche tout de suite ; un objet posé avant la 0.12 n'en a pas tant qu'on ne l'ouvre pas.

**Double-clic sur une flèche** : sa fiche, avec l'étiquette, le port de départ, le port d'arrivée, le câble, la longueur, le repère et des notes. Les champs cochés s'ajoutent à l'étiquette sur la flèche : `SDI 12G · → IN 2 · 40 m`. Le bouton **Étiquette** de la barre écrit toujours directement sur la flèche.

**Export PDF, pages en plus** (Fichier > Exporter en PDF, cases à cocher) :

- **Liste du matériel** : regroupée par fabricant et modèle, avec quantité, noms, emplacements, prix unitaire et total. Les images sans fiche ne sont pas comptées, et la page dit combien il y en a.
- **Tableau des connexions** : une ligne par flèche (repère, de, port, vers, port, signal, câble, longueur). Une flèche en embranchement part de la source de sa flèche mère.
- **Plan d'adressage IP** : les objets qui ont une donnée réseau, triés par adresse ; en rouge, ceux qui ont un problème (IP en double, passerelle hors réseau).
- **CSV pour Excel** : les mêmes tableaux dans des fichiers à côté du PDF (`schema-materiel.csv`, `schema-connexions.csv`, `schema-adresses-ip.csv`). Séparateur `;`, UTF-8 : Excel les ouvre directement avec les accents. Les prix y sont écrits sans apostrophe (`1250`) pour qu'Excel les reconnaisse comme des nombres.

Ces pages sont en A4 paysage, à la suite du schéma, numérotées. Avec **Sélection seulement**, les tableaux ne reprennent que la sélection.

**Le plan d'adressage révèle l'architecture du réseau.** Le PDF et les CSV ne quittent la machine que si tu les envoies, mais un fichier `.board` contient aussi ces fiches : le partager, c'est partager les adresses.

## Bibliothèque d'objets

La bibliothèque est **un simple dossier d'images** (PNG, JPEG ou SVG). Chaque sous-dossier devient une catégorie du panneau ; une image posée à la racine va dans « Sans catégorie ». Le panneau relit le dossier toutes les 2 secondes : une image copiée depuis le Finder ou l'Explorateur apparaît d'elle-même.

- **Ajouter** : menu **Options > Ajouter des images…**, ou sélectionner une image du schéma puis **Options > Ajouter l'image sélectionnée** (une fenêtre propose aussitôt de la renommer). Ou tout simplement copier des fichiers dans le dossier (**Options > Ouvrir le dossier**). Un fichier existant n'est jamais écrasé : le nouveau devient « Nom (2) ».
- **Emplacement par défaut** : dossier `Bibliothèque` à côté de la session (`~/Library/Application Support/SKEMZ/` sur Mac, `%APPDATA%\SKEMZ\` sur Windows, `~/.local/share/skemz/` sur Linux). Au tout premier lancement, SKEMZ y dépose 19 symboles génériques. Une mise à jour qui apporte de nouveaux symboles les ajoute une seule fois (la 0.9 ajoute Caméra NDI, Mur LED et Routeur). Seulement dans le dossier par défaut : une bibliothèque partagée n'est jamais modifiée d'office, il faut y faire **Remettre les symboles de départ**. Un symbole que tu as supprimé ne revient pas tout seul : **Options > Remettre les symboles de départ** les recopie (sans rien écraser).
- **Partager avec l'équipe** : **Options > Changer d'emplacement…** et choisir un dossier commun (disque réseau, dossier synchronisé, clé USB). Tout le monde voit alors les mêmes objets. Supprimer ou renommer une vignette agit sur le fichier, donc pour tout le monde : la fenêtre de suppression le rappelle. **Revenir au dossier par défaut** ne supprime rien.
- **Dans le schéma**, une image posée depuis la bibliothèque est **copiée** dans le fichier `.board`, comme une image importée. Modifier ou supprimer l'objet de la bibliothèque ne change pas les schémas déjà faits, et un `.board` envoyé à un collègue s'ouvre sans sa bibliothèque.
- **Symboles fournis** : dessins génériques faits pour SKEMZ (mêmes couleurs que le logo), sans marque. Ce ne sont **pas** des représentations d'un ATEM ou d'une caméra précise. Pour des modèles réels, importer ses propres images (photos produit, pictos du fabricant) : vérifier alors que leur licence permet cet usage, surtout si les schémas sortent de la maison.

## Piloter SKEMZ par un agent (MCP)

SKEMZ contient un serveur MCP : un agent comme **Claude Desktop** peut dessiner un schéma à partir d'une demande en langage courant (« 3 caméras PTZ en SDI vers l'ATEM, sortie vers la matrice, 2 projecteurs »). L'agent pose les symboles de la bibliothèque, trace les flèches avec leurs étiquettes, range le tout, ajoute un tableau, exporte en PDF.

**Confidentialité.** Le serveur lui-même ne touche pas au réseau : il dialogue avec l'agent par un simple canal entre deux programmes (entrée et sortie standard), sans port ouvert. Mais **ce que l'agent lit part chez le fournisseur de son modèle** (Anthropic pour Claude), fiches comprises. N'activer le serveur que si c'est acceptable pour les schémas concernés.

**Brancher Claude Desktop (Mac, Windows) : l'extension.** Double-cliquer sur `SKEMZ-x.y.z.mcpb` (ou le glisser sur la fenêtre de Claude, ou Paramètres > Extensions > Paramètres avancés > Installer une extension), puis **Installer**. Claude demande alors les **dossiers autorisés** (par défaut : Documents) : SKEMZ refuse de lire ou d'écrire un schéma ailleurs, même si l'agent le demande (les liens et les `..` ne permettent pas d'en sortir). L'extension s'allume et s'éteint d'un interrupteur dans Paramètres > Extensions ; les dossiers s'y changent aussi. L'extension contient sa propre copie de SKEMZ : la réinstaller à chaque nouvelle version.

**À la main (Linux, ou sans extension).** Ajouter dans `claude_desktop_config.json` (Paramètres > Développeur > Modifier la configuration), **à l'intérieur** de `"mcpServers"` s'il existe déjà, puis relancer Claude Desktop :

```json
{
  "mcpServers": {
    "skemz": {
      "command": "/Applications/SKEMZ.app/Contents/MacOS/skemz",
      "args": ["mcp", "/Users/toi/Documents/Schemas"]
    }
  }
}
```

Les chemins après `"mcp"` sont les dossiers autorisés ; sans eux, l'agent peut écrire partout où l'utilisateur le peut.

- Windows (installateur) : `"command": "C:\\Users\\<toi>\\AppData\\Local\\Programs\\SKEMZ\\SKEMZ.exe"`.
- Linux : `"command": "/chemin/vers/SKEMZ-x.y.z-x86_64.AppImage"`.

Ensuite, demander par exemple : « Crée ~/Documents/regie.board et dessine… ». Les chemins sont absolus (ou commencent par `~`) et doivent être dans un dossier autorisé. Si le schéma est ouvert dans SKEMZ, l'app le **recharge toute seule** dès qu'il change sur le disque, et **Cmd+Z** annule ce que l'agent a fait. Si tu as des modifications non enregistrées, SKEMZ demande quelle version garder.

**Outils proposés à l'agent** : `schema_creer`, `schema_lire` (fiches et alertes réseau comprises), `bibliotheque_lister`, `objet_ajouter` (symbole avec sa fiche ; `legende` = nom), `bloc_ajouter`, `tableau_ajouter` (formules comprises), `relier` (avec étiquette, pointes `fin` / `deux` / `aucune`, pointillés), `fiche_modifier` (fiche d'un objet ou d'une flèche, mêmes contrôles que la fenêtre), `modifier` (texte, couleur, taille, opacité, plan ; pointes, pointillés et sens d'un lien), `supprimer`, `disposer` (rangement automatique dans le sens du signal), `exporter_pdf` (avec liste du matériel, connexions, plan d'adressage, CSV). Le serveur n'écrit que des fichiers `.board`, `.pdf` et les `.csv` à côté du PDF.

**Attention aux fiches** : un agent qui lit un schéma lit aussi ses adresses IP, MAC et numéros de série, et les envoie au fournisseur du modèle. Ne pas brancher l'agent sur des schémas dont le plan d'adressage est confidentiel.

## Où sont mes données ?

- **Tes tableaux** : fichiers `.board` là où tu les enregistres. C'est du JSON lisible, que tu peux sauvegarder, versionner avec git ou ouvrir dans un éditeur de texte. Les images importées sont dedans (en base64) : un fichier se partage seul. Une image de plus de 3000 px est réduite à l'import.
- **Compatibilité** : un fichier sans image ni texte mis en forme reste au format 1, lisible par la version 0.3. Avec ces nouveautés, il passe au format 2, que la 0.3 refusera d'ouvrir. Un fichier qui contient un tableau passe au format 3 : les versions avant la 0.10 refusent de l'ouvrir (avec un message clair). Les fiches (0.12) et l'opacité (0.11) ne changent pas le format : une version plus ancienne ouvre le fichier mais **ne les voit pas, et les perd si elle enregistre**. Mettre à jour tous les postes de l'équipe en même temps.
- **La bibliothèque** : un dossier d'images ordinaire (voir plus haut). Son emplacement, s'il a été changé, est noté dans `reglages.json`, à côté de la session.
- **La session en cours** : `~/Library/Application Support/SKEMZ/session.json`, réécrite quelques secondes après chaque modification et à la fermeture. Au lancement suivant, tu retrouves exactement ton travail, même non enregistré. Au premier lancement, SKEMZ reprend la session laissée par l'ancienne app « Tableau ».

Rien d'autre n'est écrit nulle part, et rien ne sort de la machine (sauf ce que tu choisis de montrer à un agent, voir MCP).

## Vérifier toi-même l'absence de réseau

```sh
cargo tree -e normal | grep -iE "reqwest|hyper|ureq|curl|rustls|openssl|tokio|socket2" || echo "aucune crate réseau"
grep -rnE "TcpStream|UdpSocket|std::net" src/ || echo "aucun usage réseau"
```

Pour une preuve à l'exécution : lance l'app, puis dans un Terminal `lsof -i -a -c skemz` ne doit rien afficher.

## Limites connues (version 0.12)

- Un seul utilisateur, pas de collaboration.
- La mise en forme s'applique au bloc entier : pas de gras sur un seul mot.
- Une ligne de liste trop longue revient à la marge gauche (pas de retrait suspendu).
- Coller une image depuis le presse-papiers n'est pas pris en charge : passer par l'import ou le glisser-déposer.
- Pas d'export PNG ni SVG, seulement PDF.
- Pas de groupes, ni de grille magnétique.
- Les repères ne prennent en compte que les blocs à portée de vue, et pas les flèches.
- Une image redimensionnée en gardant ses proportions ne se cale pas sur les repères.
- Routage automatique : chaque flèche essaie plusieurs tracés (L, Z, U et couloirs parallèles) et garde le meilleur, en évitant les formes et les autres flèches. Des flèches qui partent du même point partagent un tronc, si elles ont la même allure (mêmes pointes, même trait) ; sinon, ou accrochées à des points différents, elles gardent chacune leur couloir. Les liens contournent aussi les lignes de fiche affichées sous les objets. Ce n'est pas un contournement complet : dans un tableau très dense, une flèche peut traverser une forme. Il reste alors l'ajustement à la main.
- Sur une ellipse, un bout fixé se place toujours au milieu d'un côté.
- L'étiquette d'une flèche est toujours au milieu de son tracé.
- Le tableau des connexions garde les colonnes « De » et « Vers » même pour un lien sans pointe : c'est l'ordre dans lequel il a été tracé.
- Un lien n'a que trois allures (→, ↔, —) en trait plein ou pointillé : pas d'épaisseur réglable, pas de pointe pleine, pas de rond ou de carré au bout.
- Au-delà de quelques centaines de flèches, le recalcul pendant un déplacement peut ralentir.
- Ouvrir un `.board` par double-clic : Windows (avec l'installateur) et Mac (depuis la 0.10.2). Pas sous Linux avec l'AppImage : passer par **Fichier > Ouvrir**.
- Windows : testée sous Wine (Linux), installateur compris, jamais sur un vrai PC Windows.
- Mac : la version compilée depuis Linux n'a jamais été lancée sur un vrai Mac.
- Linux : PC 64 bits x86_64 seulement (pas de version ARM).
- Bibliothèque : seulement des images. Enregistrer un groupe de formes et de flèches comme objet réutilisable est prévu pour plus tard.
- Bibliothèque sur un disque réseau lent : la relecture du dossier s'espace d'elle-même (jusqu'à 30 s) pour ne pas figer l'app, une image ajoutée par un collègue peut donc mettre un peu plus de temps à apparaître. Pas de verrou : deux personnes qui renomment le même fichier en même temps, la dernière gagne.
- Tableaux : pas de fusion de cases, pas de mise en forme case par case (ni couleur, ni gras sur une seule case), pas de tri, pas de hauteur de ligne réglable à la main.
- Formules : uniquement les opérations et fonctions listées plus haut (pas de `SI`, pas de texte entre guillemets, pas de référence vers un autre tableau). Coller depuis Excel apporte les **valeurs**, jamais les formules : un total collé ne se recalcule pas.
- Coller dans une case remplace le contenu des cases visées, formules comprises (comme dans Excel).
- Ordre des calques : les flèches sont toujours dessinées sous les blocs ; sur une zone de fond, elles en prennent la teinte (baisser l'opacité du fond).
- Raccourcis Cmd+] / Cmd+[ : sur un clavier suisse romand ou français, les crochets demandent Alt (ou Option) et le raccourci peut ne pas répondre ; le menu **Ordre** marche toujours.
- MCP : un seul schéma ouvert dans l'app à la fois ; deux agents qui écrivent le même fichier en même temps, le dernier gagne. Le rangement automatique (`disposer`) range les blocs reliés en colonnes et aligne tous les autres (tableau, zone de fond comprise) sur une rangée à la suite : à appeler avant d'ajouter tableau et zones, pas après.
- Fiches : les champs sont fixes (pas de champ personnalisé), un seul prix par objet, une seule adresse IP par objet (pas de deuxième carte réseau ni d'adresse Dante séparée : la mettre dans les notes). Le prix est en CHF, sans TVA ni remise.
- Les lignes de fiche sous un objet ne sont pas cliquables et ne comptent pas pour les repères d'alignement. Un objet posé juste en dessous peut les recouvrir.
- Tableau des connexions : les ports sont du texte libre, SKEMZ ne vérifie pas qu'un port est utilisé deux fois.
- Liste du matériel : les objets sont regroupés par fabricant et modèle exactement (« AW-UE150 » et « AWUE150 » font deux lignes).
- L'historique d'annulation garde les 200 dernières étapes et ne survit pas à la fermeture.

## Structure du code

- `src/board.rs` : modèle de données, historique, caméra. Aucune dépendance à l'interface, entièrement testé (`cargo test`).
- `src/route.rs` : routage des flèches, testé.
- `src/app.rs` : interface et interactions.
- `src/files.rs` : enregistrement atomique, session, boîtes de dialogue.
- `src/text.rs` : mise en page du texte, partagée par l'écran, l'éditeur et le PDF.
- `src/lists.rs` : listes et indentation automatiques, testées.
- `src/fonts.rs` : polices embarquées.
- `src/images.rs` : import et affichage des images.
- `src/export.rs` : export PDF (via SVG et svg2pdf).
- `src/layout.rs` : alignement, répartition et repères, testés.
- `src/table.rs` : tableaux (grille, formules, lecture des nombres, collage), testé.
- `src/table_ui.rs` : tableaux à l'écran (dessin, édition des cases, barre).
- `src/fiche.rs` : fiches (champs, contrôles, numérotation), liste du matériel, connexions, plan d'adressage, CSV, testé.
- `src/fiche_ui.rs` : fenêtre Fiche et lignes affichées sous les objets.
- `src/rapport.rs` : pages de tableaux du PDF et assemblage d'un PDF de plusieurs pages.
- `src/mcp.rs` : serveur MCP (JSON-RPC sur l'entrée/sortie standard), testé.
- `src/layer_ui.rs`, `src/disk_ui.rs` : menus Opacité et Ordre, rechargement d'un fichier modifié ailleurs.
- `src/ouverture.rs` : fichiers ouverts depuis le Finder (macOS).
- `src/library.rs` : dossier de la bibliothèque (lecture, ajout, renommage, réglages), testé.
- `src/library_panel.rs` : panneau de la bibliothèque.
- `paquets/` : installateur Windows (NSIS), AppImage Linux, assemblage de l'app Mac depuis Linux.
- `assets/bibliotheque/` : sources SVG des symboles de départ.

## Icône

`assets/icon/icon.svg` (grandes tailles) et `assets/icon/icon-petit.svg` (16 et 32 px, simplifiée pour rester lisible) sont les sources. `SKEMZ.icns` (macOS) et `icon-256.png` (icône de fenêtre) en sont tirés. Le symbole : une route coudée, comme les flèches de l'app, qui dessine un S, d'un point de départ à un bloc d'arrivée. Si le Finder affiche encore l'ancienne icône après une mise à jour, déplacer `SKEMZ.app` hors de `/Applications` puis l'y remettre.

## Polices

Inter, Poppins, Source Serif 4 et JetBrains Mono sont embarquées dans l'app (licence SIL Open Font License, textes dans `assets/fonts/`). Elles sont réduites aux alphabets latin, grec et cyrillique et aux symboles courants. Aucune police système n'est utilisée, pour que l'écran et le PDF soient identiques sur toutes les machines.
