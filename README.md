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

Depuis ton Mac, une seule commande prépare une version prête à lancer pour chaque système :

```sh
./construire-tout.sh            # les trois
./construire-tout.sh windows    # ou seulement certains : mac, windows, linux
```

Le premier lancement installe ce qui manque (cibles Rust, `zig` pour compiler vers Windows et Linux) et prend une dizaine de minutes. Le dossier `distribution/` contient ensuite :

| Fichier | Pour | Contenu |
|---|---|---|
| `SKEMZ-x.y.z-mac.zip` | Mac Intel et Apple Silicon, macOS 11+ | `SKEMZ.app` + LISEZ-MOI |
| `SKEMZ-x.y.z-windows.zip` | Windows 10/11 64 bits | `SKEMZ.exe` (sans installation) + LISEZ-MOI |
| `SKEMZ-x.y.z-linux.tar.gz` | Ubuntu 20.04+, Debian 10+, Fedora 29+… | binaire, `installer.sh` (menu des applications), LISEZ-MOI |

Chaque archive contient un guide en français pour le collègue (sources dans `distribution-guides/`). L'app n'étant pas signée (c'est payant chez Apple et Microsoft), macOS et Windows affichent un avertissement au premier lancement ; le guide explique comment passer outre.

Rien n'est mis en ligne : on transmet les archives par mail, disque partagé ou clé USB.

## Utilisation

| Action | Comment |
|---|---|
| Outils | Barre du haut, ou touches **V** sélection, **S** post-it, **R** rectangle, **O** ellipse, **T** texte, **A** flèche |
| Créer | Clic (taille par défaut) ou glisser (taille libre) avec l'outil choisi |
| Texte libre | Double-clic dans le vide |
| Éditer un texte | Double-clic sur l'élément, ou **Entrée** quand il est sélectionné. **Échap** pour terminer |
| Mise en forme | Sélectionner une ou plusieurs formes (ou éditer) : une barre apparaît au-dessus. Police, taille, gras, italique, souligné, barré, alignement. Le style s'applique à tout le texte de la forme. **Cmd+B / Cmd+I / Cmd+U** marchent aussi pendant la frappe |
| Listes | Taper `- ` (ou `* `) en début de ligne crée une puce. **Entrée** continue la liste, **Entrée** sur une puce vide en sort. **Tab / Maj+Tab** changent le niveau (• ◦ ▪). Boutons **• Liste** et **1. Liste** dans la barre ; les numéros se recalculent seuls |
| Importer une image | **Fichier > Importer une image…** (**Maj+Cmd+K**) ou glisser un fichier PNG, JPEG ou SVG depuis le Finder. L'image est enregistrée dans le fichier `.board`. Redimensionner garde les proportions (**Maj** pour les libérer) |
| Exporter en PDF | **Fichier > Exporter en PDF…** (**Cmd+E**). Format ajusté au contenu, A4 ou A3, orientation, tout le tableau ou seulement la sélection. Le PDF est vectoriel : texte sélectionnable, logos SVG nets |
| Forme suivante | Survoler une forme ou une image fait apparaître 4 **+**. Clic : crée la forme suivante de ce côté, reliée par une flèche, prête à écrire. Glisser depuis un **+** : relie à l'élément visé, ou crée une forme là où tu lâches. Depuis une image, la forme créée est un rectangle standard |
| Relier | Outil flèche : glisser d'un élément à un autre. La flèche suit les éléments |
| Style de flèche | Les flèches sont coudées et choisissent seules leurs côtés d'attache. Sélectionner une flèche affiche **Coudée / Droite** dans la barre |
| Déplacer un bout de flèche | Sélectionner la flèche, glisser le rond à son départ ou à sa pointe. Lâché **près d'un bord** : fixé à cet endroit précis (aimant au milieu du côté). Lâché **au centre d'une forme** : côté automatique. Lâché **sur une autre flèche** : embranchement. Lâché **dans le vide** : bout libre |
| Ajuster le tracé | Glisser les petites poignées au milieu des segments : le couloir se décale, des coudes s'ajoutent si besoin. **Route auto** dans la barre revient au tracé automatique |
| Embranchement | Outil flèche (ou **Option**+glisser) en partant d'une flèche existante. La branche garde la couleur de sa mère ; un point marque la jonction |
| Étiquette de flèche | Double-clic sur la flèche (ou **Entrée** quand elle est sélectionnée). **Entrée** ou **Échap** pour terminer |
| Sélection multiple | **Maj**+clic, ou glisser dans le vide (lasso) |
| Repères | En déplaçant un bloc, il se cale sur les bords et centres des autres (lignes roses) et sur des **écarts égaux** (écart affiché en rose) : entre deux blocs, ou pour prolonger une série régulière. Le redimensionnement se cale aussi. **Cmd** maintenu : déplacement libre |
| Aligner / répartir | Avec 2 blocs ou plus sélectionnés, la barre propose : aligner à gauche, au centre, à droite, en haut, au milieu, en bas. Avec 3 ou plus : **répartir** horizontalement ou verticalement (écarts égaux, les blocs des extrémités ne bougent pas) |
| Redimensionner | Poignée en bas à droite de l'élément sélectionné |
| Couleur | Pastilles de la barre : s'appliquent à la sélection et aux prochains éléments |
| Déplacer la vue | Défilement deux doigts, **Espace**+glisser, ou clic droit/milieu+glisser |
| Zoom | Pincer, ou **Cmd**+molette. **Cmd+0** = 100 %, **Cmd+1** = tout voir |
| Supprimer | **Retour arrière** ou **Suppr** |
| Annuler / Rétablir | **Cmd+Z** / **Maj+Cmd+Z** |
| Dupliquer | **Cmd+D** |
| Copier / Coller | **Cmd+C** / **Cmd+V**, y compris avec les autres apps : coller du texte venu d'ailleurs crée un post-it |
| Déplacer finement | Flèches du clavier (**Maj** = pas de 10) |
| Fichier | **Cmd+N** nouveau, **Cmd+O** ouvrir, **Cmd+S** enregistrer, **Maj+Cmd+S** enregistrer sous |

## Où sont mes données ?

- **Tes tableaux** : fichiers `.board` là où tu les enregistres. C'est du JSON lisible, que tu peux sauvegarder, versionner avec git ou ouvrir dans un éditeur de texte. Les images importées sont dedans (en base64) : un fichier se partage seul. Une image de plus de 3000 px est réduite à l'import.
- **Compatibilité** : un fichier sans image ni texte mis en forme reste au format 1, lisible par la version 0.3. Avec ces nouveautés, il passe au format 2, que la 0.3 refusera d'ouvrir.
- **La session en cours** : `~/Library/Application Support/SKEMZ/session.json`, réécrite quelques secondes après chaque modification et à la fermeture. Au lancement suivant, tu retrouves exactement ton travail, même non enregistré. Au premier lancement, SKEMZ reprend la session laissée par l'ancienne app « Tableau ».

Rien d'autre n'est écrit nulle part, et rien ne sort de la machine.

## Vérifier toi-même l'absence de réseau

```sh
cargo tree -e normal | grep -iE "reqwest|hyper|ureq|curl|rustls|openssl|tokio|socket2" || echo "aucune crate réseau"
grep -rnE "TcpStream|UdpSocket|std::net" src/ || echo "aucun usage réseau"
```

Pour une preuve à l'exécution : lance l'app, puis dans un Terminal `lsof -i -a -c skemz` ne doit rien afficher.

## Limites connues (version 0.7)

- Un seul utilisateur, pas de collaboration.
- La mise en forme s'applique au bloc entier : pas de gras sur un seul mot.
- Une ligne de liste trop longue revient à la marge gauche (pas de retrait suspendu).
- Coller une image depuis le presse-papiers n'est pas pris en charge : passer par l'import ou le glisser-déposer.
- Pas d'export PNG ni SVG, seulement PDF.
- Pas de groupes, ni de grille magnétique.
- Les repères ne prennent en compte que les blocs à portée de vue, et pas les flèches.
- Une image redimensionnée en gardant ses proportions ne se cale pas sur les repères.
- Routage automatique : chaque flèche essaie plusieurs tracés (L, Z, U et couloirs parallèles) et garde le meilleur, en évitant les formes et les autres flèches. Des flèches qui partent du même point partagent un tronc ; accrochées à des points différents, elles gardent chacune leur couloir. Ce n'est pas un contournement complet : dans un tableau très dense, une flèche peut traverser une forme. Il reste alors l'ajustement à la main.
- Sur une ellipse, un bout fixé se place toujours au milieu d'un côté.
- L'étiquette d'une flèche est toujours au milieu de son tracé.
- Au-delà de quelques centaines de flèches, le recalcul pendant un déplacement peut ralentir.
- Double-cliquer un fichier `.board` dans le Finder n'ouvre pas encore l'app : utiliser **Fichier > Ouvrir**.
- Windows : version jamais exécutée par son auteur (compilée depuis un Mac) ; le `.exe` n'a pas d'icône dans l'Explorateur (seulement dans la fenêtre et la barre des tâches).
- Linux : PC 64 bits x86_64 seulement (pas de version ARM).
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

## Icône

`assets/icon/icon.svg` (grandes tailles) et `assets/icon/icon-petit.svg` (16 et 32 px, simplifiée pour rester lisible) sont les sources. `SKEMZ.icns` (macOS) et `icon-256.png` (icône de fenêtre) en sont tirés. Le symbole : une route coudée, comme les flèches de l'app, qui dessine un S, d'un point de départ à un bloc d'arrivée. Si le Finder affiche encore l'ancienne icône après une mise à jour, déplacer `SKEMZ.app` hors de `/Applications` puis l'y remettre.

## Polices

Inter, Poppins, Source Serif 4 et JetBrains Mono sont embarquées dans l'app (licence SIL Open Font License, textes dans `assets/fonts/`). Elles sont réduites aux alphabets latin, grec et cyrillique et aux symboles courants. Aucune police système n'est utilisée, pour que l'écran et le PDF soient identiques sur toutes les machines.
