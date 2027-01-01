# BenchUp en vidéo

## Spot promotionnel anglais de 30 secondes

[What will you build next?](promo.en.json) décrit neuf séquences. Chaque séquence indique son début en secondes (`at`), la réplique en anglais (`text`), la mise en scène (`visual`) et le moment à illustrer dans le PDF (`still`). La voix et la musique originales ont été générées avec Sound. Modifier le texte demande de réenregistrer la voix et de vérifier les raccords.

Le montage anime les pièces rectangulaires des modèles `.bup` de BenchUp en 3D. Le script compile temporairement `wood.cpp` avec `g++` pour dessiner les planches et le fil du bois. Pour les plans d’interface, Chromium ouvre l’application web locale en anglais. Le script enregistre chaque image pendant les déplacements, les rotations et les clics. La cadence de capture s’adapte au temps de rendu de WebGL. Au montage, le pointeur suit les événements reçus par le navigateur et chaque clic apparaît au point enregistré.

Le rendu sous Linux demande `g++` compatible C++17, les dépendances installées par `scripts/video/setup.sh` et les sources locales suivantes, conservées hors Git.

- `dist/` ou le dossier choisi avec `--dist` contient une compilation web de BenchUp avec les contraintes des modèles de départ et les vues Checks et CNC. Le serveur temporaire écoute uniquement sur la boucle locale. Utiliser une compilation de confiance.
- `scripts/video/output/promo/audio/` contient les pistes de 30 secondes `advoice.wav` et `music.wav`, ainsi que les prises de voix `constraints.wav` (3,4 s) et `assembly.wav` (5 s, export CNC compris). Conserver une copie de ces sources avant de nettoyer le dossier de sortie.

Depuis la racine, enregistrer les plans dans `scripts/video/output/promo/footage/`, puis monter le film. Les prises utilisent des sessions vierges et des tarifs d’atelier fictifs pour le devis. Pour le CNC, le script ouvre une copie en mémoire du modèle de boîte avec trois formats de panneaux adaptés aux pièces. Chaque prise contient une suite d’images JPEG et un fichier `take.json` qui conserve les événements de souris.

```sh
scripts/video/.venv/bin/python -B scripts/video/record_promo.py --dist dist
scripts/video/.venv/bin/python -B scripts/video/promo.py
```

Après l’animation du plateau de 500 à 750 mm, la voix présente les contraintes de 7 à 9,3 secondes. La première prise (`constraints`) montre la validation de la largeur. La seconde (`linked`) rouvre la même arête pour montrer les sept relations mises à jour. La commande `--only constraints` enregistre les deux prises.

De 20,4 à 22,9 secondes, le couvercle de la boîte pivote autour de son bord arrière pour illustrer le mouvement d’un assemblage. Le plan CNC montre ensuite les panneaux de la même boîte.

Pour reprendre une séquence, ajouter `--only armchair`, `--only constraints`, `--only checks`, `--only shop` ou `--only cnc` à la commande de capture. Les positions correspondent au canevas de la version filmée en 1440 × 900. Si l’interface évolue, vérifier les plans et adapter les coordonnées dans `record_promo.py`. Pour modifier uniquement le montage ou le champ `url` de `promo.en.json`, relancer la deuxième commande. Le texte, le code QR et le lien du PDF utilisent l’adresse [https://benchup.io](https://benchup.io).

Le script produit `BenchUp-Promo-EN.mp4` (H.264/AAC, 1280 × 720, 30 images par seconde) et `BenchUp-Promo-EN.pdf` (storyboard illustré d’une page) dans `scripts/video/output/promo/`. Il remplace les fichiers précédents à la fin du rendu.

## Storyboard anglais de 58 secondes

Le fichier [overview.en.json](overview.en.json) décrit douze plans. Pour chaque plan, `headline` et `caption` apparaissent à l’écran, `text` est lu en anglais américain et `visual` donne les indications de tournage. Les durées sont fixes. Le script refuse un montage de plus de 60 secondes ou une réplique trop longue pour son plan.

Depuis la racine, installer la [voix américaine Lessac de Piper](https://huggingface.co/rhasspy/piper-voices/tree/main/en/en_US/lessac/medium), puis générer la prévisualisation.

```sh
scripts/video/setup.sh --english
scripts/video/.venv/bin/python -B scripts/video/overview.py
```

Les trois fichiers dans `scripts/video/output/overview/` sont remplacés après un rendu réussi. Le PDF contient les minutages et les indications de tournage. Le MP4 illustre le rythme avec des images fixes, la narration et la musique. Le WAV contient uniquement la voix.

Cette prévisualisation utilise les images du projet sans lancer BenchUp. Pour retrouver les cinq vues complémentaires du montage de référence, copier le dossier `references/` du kit dans `scripts/video/output/` avant de lancer le script. Sans ces vues, les plans de contraintes, de vérification, de charnières et de CNC utilisent des illustrations de substitution du projet.

## Démonstration interactive en français

Ce prototype rejoue une démonstration en français sur une version web **déjà compilée** de BenchUp. Le navigateur Chromium fonctionne sans fenêtre. Le film montre comment ouvrir la table d’appoint, sélectionner sa tablette et la retrouver dans la liste de débit.

Depuis la racine de BenchUp, installer les dépendances une fois sous Linux. Prévoir Python 3.13 avec venv, les bibliothèques système de Chromium, une connexion Internet pour l’installation et environ 1,5 Go disponibles.

```sh
scripts/video/setup.sh
```

Utiliser la version web déjà compilée dans `dist/` ou indiquer le dossier d’une autre version avec `--dist`.

```sh
scripts/video/render
scripts/video/render --dist /chemin/vers/benchup/dist --replace
```

Le dossier choisi doit contenir `index.html`, le module WebAssembly et les ressources de l’application, dont le projet d’exemple. Le rendu utilise cette compilation telle quelle. Il ne lance ni compilation ni publication.

## Fichiers locaux

Le film est enregistré dans `scripts/video/output/BenchUp.mp4` au format H.264/AAC stéréo, en 1280 × 720 à 30 images par seconde. Avec `--replace`, il remplace le film précédent uniquement après le succès du nouveau montage. Pour conserver plusieurs versions, utiliser par exemple `--out scripts/video/output/table.mp4`.

Le fichier `.gitignore` exclut le dossier `output/` entier, les dépendances de `.venv/`, la voix téléchargée dans `models/` et les caches Python de cet outil. Les captures, la narration et le storyboard synchronisé sont temporaires. À l’intérieur d’un dépôt Git, `--out` et `--debug-dir` exigent un dossier ignoré. Un chemin extérieur au dépôt est aussi possible. Le dossier web utilisé pour le rendu reste protégé.

## Adapter le récit

- Modifier `text` dans `storyboard.json` pour changer la narration française. Écrire les nombres en lettres permet de régler la prononciation.
- `duration` fixe la durée minimale en secondes. Une voix plus longue allonge la scène au lieu de couper la phrase. Le montage cale les raccords sur des images entières.
- Les trois identifiants `model`, `dimensions`, `cutlist` correspondent aux étapes programmées dans `capture.py`. Pour ajouter une interaction, modifier aussi les actions Playwright, les vérifications et le montage dans ce fichier. Les textes et les mesures cités ne sont pas extraits automatiquement de l’interface.
- `--model /chemin/voix.onnx` choisit une autre voix Piper avec son fichier voisin `.onnx.json`. Choisir une voix adaptée à la langue du texte.
- `--music /chemin/musique.wav` remplace la musique par un enregistrement local. La piste est normalisée, répétée si nécessaire et atténuée en fin de film. `--music-gain -8` réduit le fond de 5 dB supplémentaires par rapport au réglage par défaut de −3 dB après normalisation.

## Ressources du montage

L’installation place les dépendances Python, Chromium et FFmpeg dans `.venv`, et la voix dans `models`. En cas de bibliothèques système manquantes, consulter le diagnostic de Playwright. Les rendus suivants utilisent les ressources locales. La musique d’origine, composée pour cet exemple avec Sound, est dans `audio/atelier.wav`. La synthèse française repose sur [Piper, voix SIWIS medium](https://huggingface.co/rhasspy/piper-voices/tree/main/fr/fr_FR/siwis/medium). La fiche du modèle est enregistrée dans `models/MODEL_CARD` et identifie le [corpus SIWIS](https://datashare.is.ed.ac.uk/handle/10283/2353).

## Quand l’interface évolue

BenchUp dessine les contrôles dans un canevas. Le navigateur rejoue les clics et la molette dans une session vierge et vérifie les états obtenus. L’outil repère l’icône de débit et la position du panneau dans les captures. Il utilise aussi des coordonnées et des couleurs connues pour ce parcours. Une refonte, un autre thème ou une modification du projet d’exemple peut donc exiger un ajustement.

Le montage utilise les captures réelles des étapes et des survols. Il supprime les temps d’attente et anime le pointeur, les cercles de clic et les zooms entre ces images. Il ne reproduit pas toutes les images des animations internes de BenchUp.

En cas d’arrêt sur un écran inattendu, cette commande conserve les captures dans `scripts/video/output/debug/`. Si toutes les étapes réussissent, elle écrit aussi la vidéo muette dans `scripts/video/output/silent.mp4`. Ajouter `--dist` pour choisir une autre compilation.

```sh
scripts/video/.venv/bin/python -B scripts/video/capture.py --debug-dir scripts/video/output/debug
```

Comparer la dernière image obtenue avec la vérification de même nom dans `record`. Après adaptation, contrôler aussi la trajectoire du pointeur dans `timeline` et réécouter la narration.
