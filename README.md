# Tableau

Un tableau blanc local, écrit en Rust avec egui. Pas de compte, pas de cloud, aucune connexion réseau.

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
   La première compilation prend quelques minutes (téléchargement et compilation des dépendances). Elle produit `Tableau.app`, à glisser dans `/Applications`.

Pour lancer sans créer l'app : `cargo run --release`.

## Utilisation

| Action | Comment |
|---|---|
| Outils | Barre du haut, ou touches **V** sélection, **S** post-it, **R** rectangle, **O** ellipse, **T** texte, **A** flèche |
| Créer | Clic (taille par défaut) ou glisser (taille libre) avec l'outil choisi |
| Texte libre | Double-clic dans le vide |
| Éditer un texte | Double-clic sur l'élément, ou **Entrée** quand il est sélectionné. **Échap** pour terminer |
| Forme suivante | Survoler une forme fait apparaître 4 **+**. Clic : crée la forme suivante de ce côté, reliée par une flèche, prête à écrire. Glisser depuis un **+** : relie à l'élément visé, ou crée une forme là où tu lâches |
| Relier | Outil flèche : glisser d'un élément à un autre. La flèche suit les éléments |
| Style de flèche | Les flèches sont coudées et choisissent seules leurs côtés d'attache. Sélectionner une flèche affiche **Coudée / Droite** dans la barre |
| Déplacer un bout de flèche | Sélectionner la flèche, glisser le rond à son départ ou à sa pointe. Lâché **près d'un bord** : fixé à cet endroit précis (aimant au milieu du côté). Lâché **au centre d'une forme** : côté automatique. Lâché **sur une autre flèche** : embranchement. Lâché **dans le vide** : bout libre |
| Ajuster le tracé | Glisser les petites poignées au milieu des segments : le couloir se décale, des coudes s'ajoutent si besoin. **Route auto** dans la barre revient au tracé automatique |
| Embranchement | Outil flèche (ou **Option**+glisser) en partant d'une flèche existante. La branche garde la couleur de sa mère ; un point marque la jonction |
| Étiquette de flèche | Double-clic sur la flèche (ou **Entrée** quand elle est sélectionnée). **Entrée** ou **Échap** pour terminer |
| Sélection multiple | **Maj**+clic, ou glisser dans le vide (lasso) |
| Redimensionner | Poignée en bas à droite de l'élément sélectionné |
| Couleur | Pastilles de la barre : s'appliquent à la sélection et aux prochains éléments |
| Déplacer la vue | Défilement deux doigts, **Espace**+glisser, ou clic droit/milieu+glisser |
| Zoom | Pincer, ou **Cmd**+molette. **Cmd+0** = 100 %, **Cmd+1** = tout voir |
| Supprimer | **Retour arrière** ou **Suppr** |
| Annuler / Rétablir | **Cmd+Z** / **Maj+Cmd+Z** |
| Dupliquer | **Cmd+D** |
| Copier / Coller | **Cmd+C** / **Cmd+V**. Coller du texte venant d'une autre app crée un post-it |
| Déplacer finement | Flèches du clavier (**Maj** = pas de 10) |
| Fichier | **Cmd+N** nouveau, **Cmd+O** ouvrir, **Cmd+S** enregistrer, **Maj+Cmd+S** enregistrer sous |

## Où sont mes données ?

- **Tes tableaux** : fichiers `.board` là où tu les enregistres. C'est du JSON lisible, que tu peux sauvegarder, versionner avec git ou ouvrir dans un éditeur de texte.
- **La session en cours** : `~/Library/Application Support/Tableau/session.json`, réécrite quelques secondes après chaque modification et à la fermeture. Au lancement suivant, tu retrouves exactement ton travail, même non enregistré.

Rien d'autre n'est écrit nulle part, et rien ne sort de la machine.

## Vérifier toi-même l'absence de réseau

```sh
cargo tree -e normal | grep -iE "reqwest|hyper|ureq|curl|rustls|openssl|tokio|socket2" || echo "aucune crate réseau"
grep -rnE "TcpStream|UdpSocket|std::net" src/ || echo "aucun usage réseau"
```

Pour une preuve à l'exécution : lance l'app, puis dans un Terminal `lsof -i -a -c tableau` ne doit rien afficher.

## Limites connues (version 0.3)

- Un seul utilisateur, pas de collaboration.
- Pas d'images, pas d'export PNG/PDF.
- Pas de magnétisme (alignement automatique) ni de groupes.
- Routage automatique : chaque flèche essaie plusieurs tracés (L, Z, U et couloirs parallèles) et garde le meilleur, en évitant les formes et les autres flèches. Des flèches qui partent du même point partagent un tronc ; accrochées à des points différents, elles gardent chacune leur couloir. Ce n'est pas un contournement complet : dans un tableau très dense, une flèche peut traverser une forme. Il reste alors l'ajustement à la main.
- Sur une ellipse, un bout fixé se place toujours au milieu d'un côté.
- L'étiquette d'une flèche est toujours au milieu de son tracé.
- Au-delà de quelques centaines de flèches, le recalcul pendant un déplacement peut ralentir.
- Double-cliquer un fichier `.board` dans le Finder n'ouvre pas encore l'app : utiliser **Fichier > Ouvrir**.
- L'historique d'annulation garde les 200 dernières étapes et ne survit pas à la fermeture.

## Structure du code

- `src/board.rs` : modèle de données, historique, caméra. Aucune dépendance à l'interface, entièrement testé (`cargo test`).
- `src/route.rs` : routage des flèches, testé.
- `src/app.rs` : interface et interactions.
- `src/files.rs` : enregistrement atomique, session, boîtes de dialogue.
