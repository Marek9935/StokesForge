# Catalogue français de l'interface de StokesForge (issue #49, chantier #39).
#
# Traduction du catalogue de référence `en` : mêmes clés, mêmes arguments, selon
# la colonne française de `docs/ui-texts.md` (infinitif pour les
# consignes, minuscule après la première lettre, « … » en un caractère,
# espace insécable avant « : », « ; », « ? » et dans les guillemets « »).
# Toute clé ajoutée à `en` s'ajoute ici dans le même commit : le test de
# complétude est bloquant.

## Fenêtre

window-title-untitled = Projet sans titre
window-title-project = { $name } — StokesForge
window-title-project-unsaved = { $name } • — StokesForge
window-title-project-manager = StokesForge — Gestionnaire de projet
window-title-detached = StokesForge — { $name }

## Boîtes de fichier du projet (#127)

project-open-title = Ouvrir un projet
project-save-title = Enregistrer le projet
project-file-filter = Projet StokesForge
project-open-filter = Projet, image avec données ou document

## Menus et actions (#42)

menu-file = Fichier
menu-edit = Édition
menu-workbook = Classeur
menu-graph = Graphique
menu-view = Affichage
menu-window = Fenêtre
menu-new = Nouveau
menu-import = Importer
menu-properties = Propriétés
menu-insert-object = Insérer un objet
menu-export = Exporter
menu-sheet = Feuille
menu-columns = Colonnes
menu-language = Langue

action-add-workbook = Ajouter un classeur
    .hint = Ajoute un classeur avec des colonnes X et Y
action-new-project = Nouveau projet
    .hint = Crée un projet vide dans cette fenêtre
action-add-graph = Ajouter un graphique
    .hint = Ajoute un graphique vide avec une zone de tracé
action-add-note = Ajouter une note
    .hint = Ajoute une note vide
action-add-folder = Ajouter un dossier
    .hint = Ajoute un dossier vide, puis permet de le nommer
action-sort-folder = Trier
    .hint = Remet ce dossier en tri automatique : dossiers d'abord, puis par nom
    .disabled = Déjà trié. Glisser une ligne entre deux autres la range à la main
    .hint = Ajouter un dossier, Coller et Trier, appliqués au niveau supérieur du projet
unsaved-title = Modifications non enregistrées
unsaved-new = Enregistrer les modifications de ce projet avant d'en créer un nouveau ?
unsaved-open = Enregistrer les modifications de ce projet avant d'en ouvrir un autre ?
unsaved-quit = Enregistrer les modifications de ce projet avant de quitter ?
unsaved-discard = Abandonner les modifications
    .hint = Perd les modifications depuis le dernier enregistrement ; cette action ne peut pas être annulée
unsaved-save = Enregistrer
    .hint = Enregistre le projet, puis continue (Entrée)
alert-save-failed-title = Projet non enregistré
alert-save-failed = Le projet n'a pas pu être enregistré. Ses modifications sont conservées.
alert-save-as = Enregistrer sous…
    .hint = Enregistre le projet dans un autre fichier
alert-open-failed-title = Projet non ouvert
alert-open-failed = Le projet n'a pas pu être ouvert. Le projet courant n'a pas changé.
alert-open-another = Ouvrir un autre…
    .hint = Choisit un autre fichier de projet
alert-session-lost-title = Session interrompue
alert-session-lost = Le moteur du projet s'est arrêté de façon inattendue. Les modifications faites depuis le dernier enregistrement sont perdues. StokesForge va se fermer.
alert-session-lost-recovered = Une copie de secours du dernier état affiché a été enregistrée dans { $path }. Elle peut ne pas contenir votre dernière modification.
alert-session-lost-no-recovery = Aucune copie de secours n'a pu être écrite : { $detail }

alert-low-r2-title = R² faible
alert-low-r2 = Des résultats suivent mal les données (R² inférieur à 0,6). Vérifiez le modèle et les valeurs de départ.
alert-no-x-prime-title = Pas de valeurs x'
alert-no-x-prime =
    { $count ->
        [one] { $sheets } n'a pas de valeurs x'. L'analyse utilise les numéros de colonne 1, 2, 3… comme x'.
       *[other] { $sheets } n'ont pas de valeurs x'. L'analyse utilise les numéros de colonne 1, 2, 3… comme x'.
    }
alert-no-x-prime-recalculated = { $source } n'a plus de valeurs x'. { $transposed } utilise maintenant les numéros de colonne 1, 2, 3… comme x'.
alert-no-x-prime-cancel = Annuler l'analyse
    .hint = Ferme l'analyse et supprime la feuille transposée
low-r2-summary-head = R² < 0,6 pour :
low-r2-summary-see-results = Les valeurs sont dans le volet Résultats.
low-r2-count-baseline =
    { $count ->
        [one] { $count } correction
       *[other] { $count } corrections
    }
low-r2-count-correct =
    { $count ->
        [one] { $count } correction par référence
       *[other] { $count } corrections par référence
    }
low-r2-count-integrate =
    { $count ->
        [one] { $count } intégration
       *[other] { $count } intégrations
    }
low-r2-count-fit =
    { $count ->
        [one] { $count } ajustement
       *[other] { $count } ajustements
    }
low-r2-count-peaks =
    { $count ->
        [one] { $count } décomposition en pics
       *[other] { $count } décompositions en pics
    }
low-r2-count-reconvolution =
    { $count ->
        [one] { $count } reconvolution
       *[other] { $count } reconvolutions
    }
low-r2-count-direct-deconvolution =
    { $count ->
        [one] { $count } déconvolution directe
       *[other] { $count } déconvolutions directes
    }
status-low-r2-badge =
    { $count ->
        [one] { $count } R² faible
       *[other] { $count } R² faibles
    }
status-low-r2-badge-hint = Des calculs suivent mal les données (R² inférieur à 0,6). Cliquer pour les lister par type.
overwrite-title = Remplacer le fichier
overwrite-confirm = « { $name } » existe déjà. Le remplacer ?
overwrite-replace = Remplacer
    .hint = Écrase le fichier existant ; cette action ne peut pas être annulée
discarded-save-title = Remplacer le fichier
discarded-save-confirm = « { $name } » a été lu sans { $what }. L'enregistrer le remplace sans eux : les données écartées seront perdues.
discarded-save-replace = Remplacer
    .hint = Enregistre le projet sur le fichier ; les données écartées ne pourront pas être récupérées
action-import = Importer…
    .hint = Lit des fichiers d'appareil dans des feuilles
action-reopen-last-import = Rouvrir le dernier import…
    .hint = Rouvre la fenêtre d'import avec les derniers fichiers et le dernier modèle
action-open = Ouvrir…
action-save = Enregistrer
action-save-as = Enregistrer sous…
action-quit = Quitter

menu-graph-properties = Propriétés du graphique…
    .hint = Modifie le titre et le fond
menu-graph-plot-area = Zone de tracé…
    .hint = Modifie le titre de la zone de tracé et le quadrillage
menu-graph-axes = Axes…
    .hint = Modifie les titres, les échelles et les plages des axes
menu-graph-series = Séries…
    .hint = Modifie le type de tracé, le trait et le symbole de chaque série
menu-graph-legend = Légende…
    .hint = Modifie le texte, la police, le cadre, le fond et la disposition de la légende
menu-graph-theme = Thème…
    .hint = Modifie les couleurs globales et applique des thèmes prédéfinis
menu-graph-png-resolution = Résolution PNG
    .hint = Facteur d'échelle des exports PNG
menu-graph-png-resolution-option = ×{ $scale } ({ $width } × { $height } px)
menu-graph-svg-text = Texte SVG
    .hint = Façon d'écrire le texte dans les exports SVG
menu-graph-svg-text-text = Texte
    .hint = Garde le texte modifiable dans le SVG ; la police doit être installée pour l'afficher
menu-graph-svg-text-outlines = Contours
    .hint = Dessine le texte en contours ; le fichier s'affiche partout pareil

action-reset-zoom = Réinitialiser le zoom
    .hint = Revient aux plages d'axes d'origine
action-add-text = Ajouter un texte
    .hint = Ajoute un texte dans la zone de tracé
    .disabled = Clic droit dans une zone de tracé
menu-new-layer = Nouveau calque d'axes
    .disabled = Quatre calques superposés au plus
    .hint = Ajoute un calque au-dessus du calque actif, avec ses propres axes
action-mirror-axis-top = Axe miroir du haut
    .hint = Répète l'échelle du bas le long du haut du calque actif, sans titre
action-mirror-axis-right = Axe miroir de droite
    .hint = Répète l'échelle de gauche le long de la droite du calque actif, sans titre
action-new-layer-top-x = X en haut (Y lié)
    .hint = Ajoute un calque avec son propre axe X en haut ; son échelle Y suit celle du calque actif
action-new-layer-right-y = Y à droite (X lié)
    .hint = Ajoute un calque avec son propre axe Y à droite ; son échelle X suit celle du calque actif
action-new-layer-top-x-right-y = X en haut, Y à droite
    .hint = Ajoute un calque avec son propre axe X en haut et son propre axe Y à droite
menu-new-layer-beside = Calque à côté
    .hint = Ajoute un calque vide à côté du calque actif, dans la grille du graphique
    .disabled = La grille de calques est pleine
action-new-layer-beside-left = À gauche
    .hint = Ajoute un calque à gauche du calque actif, dans la même ligne
action-new-layer-beside-right = À droite
    .hint = Ajoute un calque à droite du calque actif, dans la même ligne
action-new-layer-beside-above = Au-dessus
    .hint = Ajoute un calque au-dessus du calque actif, dans la même colonne
action-new-layer-beside-below = En dessous
    .hint = Ajoute un calque en dessous du calque actif, dans la même colonne
action-edit-text = Modifier le texte
action-reset-text-position = Réinitialiser la position
    .hint = Remet ce titre ou cette légende à sa place par défaut
action-reset-text-positions = Réinitialiser la position des textes
    .hint = Remet tous les titres et la légende à leur place par défaut
    .disabled = Aucun titre ni aucune légende n'a été déplacé
action-update-base = Mettre à jour la base
    .hint = Remplace les valeurs par défaut enregistrées avec ce graphe (tailles, graduations, légende, police, couleur) par celles de cette version du logiciel. Les valeurs que vous avez fixées sont conservées
    .disabled = Les valeurs par défaut de ce graphe sont déjà les valeurs actuelles
action-bring-to-front = Amener devant
    .hint = Place l'objet sélectionné au-dessus des autres objets
    .disabled = Sélectionnez d'abord un objet
action-send-to-back = Envoyer derrière
    .hint = Place l'objet sélectionné sous les autres objets
    .disabled = Sélectionnez d'abord un objet
action-layer-bring-to-front = Amener devant
    .hint = Dessine le calque par-dessus les autres calques
    .disabled = Le calque est déjà devant
action-layer-send-to-back = Envoyer derrière
    .hint = Dessine le calque derrière les autres calques
    .disabled = Le calque est déjà derrière
menu-layout = Disposition
menu-layer-placement = Placement des calques
    .hint = Dispose les calques sur une grille régulière, ou laisse chacun se placer librement sur la page
action-layer-placement-grid = Grille régulière
    .hint = Dispose les calques en colonnes et en lignes qui partagent leurs tailles
action-layer-placement-free = Libre
    .hint = Chaque calque a sa propre zone de tracé, placée où l'on veut sur la page
action-layout-align-bottom = Bas
    .hint = Aligne les calques sur le bord inférieur du calque actif
action-layout-align-top = Haut
    .hint = Aligne les calques sur le bord supérieur du calque actif
action-layout-align-vcenter = Centre vertical
    .hint = Aligne les calques sur la ligne médiane horizontale du calque actif
action-layout-align-left = Gauche
    .hint = Aligne les calques sur le bord gauche du calque actif
action-layout-align-right = Droite
    .hint = Aligne les calques sur le bord droit du calque actif
action-layout-align-hcenter = Centre horizontal
    .hint = Aligne les calques sur la ligne médiane verticale du calque actif
menu-layout-align = Aligner
    .hint = Déplace les calques sélectionnés, ou tous, sur un bord ou le centre du calque actif
    .disabled = Il faut au moins deux calques
action-layout-same-width = Même largeur
    .hint = Donne aux calques sélectionnés, ou à tous, la largeur de zone de tracé du calque actif
    .disabled = Il faut au moins deux calques
action-layout-same-height = Même hauteur
    .hint = Donne aux calques sélectionnés, ou à tous, la hauteur de zone de tracé du calque actif
    .disabled = Il faut au moins deux calques
action-layout-distribute-horizontally = Répartir horizontalement
    .hint = Répartit les calques de gauche à droite avec des écarts égaux ; les deux extrêmes restent en place
    .disabled = Il faut au moins trois calques
action-layout-distribute-vertically = Répartir verticalement
    .hint = Répartit les calques de haut en bas avec des écarts égaux ; les deux extrêmes restent en place
    .disabled = Il faut au moins trois calques
action-layout-fit-page = Ajuster la page à la disposition
    .hint = Redimensionne la page à l'espace qu'utilisent les calques, marges comprises. Les calques ne bougent pas
    .disabled = La page est déjà ajustée à la disposition
action-layout-fit-layout = Ajuster la disposition à la page
    .hint = Redimensionne les calques pour qu'ils remplissent la page. La page ne change pas
    .disabled = Les calques remplissent déjà la page
action-delete-layer = Supprimer le calque
    .hint = Supprime le calque actif
action-properties = Propriétés…
    .hint = Ouvre les propriétés du graphique sur cet élément
action-export-graph = Exporter le graphique…
    .hint = SVG, PDF ou PNG, au zoom courant
    .disabled = Mettez d'abord une fenêtre de graphique au premier plan
action-copy-graph = Copier le graphique
    .hint = Copie le graphique dans les formats cochés de Préférences › Export (SVG, PNG, PDF et, si coché, le graphique STF modifiable) pour le coller dans une autre application. Ctrl+C fait de même quand aucun objet n'est sélectionné
    .disabled = Mettez d'abord une fenêtre de graphique au premier plan
action-copy-graph-with-data = Copier le graphique avec les données
    .hint = Copie le graphique avec ses données : chaque classeur qu'il lit voyage dans le SVG, et LibreOffice reçoit un objet StokesForge qu'il peut rouvrir. Le PNG et le PDF restent des images simples
    .hint-object = Copie le graphique comme objet StokesForge avec ses données. Collé dans Word, PowerPoint, Excel ou LibreOffice, il se rouvre par un double-clic

menu-window-show-metadata-row = Afficher la ligne Métadonnées
    .hint = Affiche les métadonnées des fichiers importés dans les en-têtes de colonnes
menu-workbook-show-results-row = Afficher la ligne Résultats
    .hint = Affiche, sous la ligne Métadonnées, le calcul dont chaque colonne porte les résultats. La ligne n'existe que dans une feuille qui a des résultats
menu-workbook-show-x-prime-row = Afficher la ligne x'
    .hint = Affiche la ligne x' dans les en-têtes de colonnes de ce classeur
action-maximize-window = Agrandir la fenêtre
    .hint = Remplit l'espace de travail avec la fenêtre active
action-restore-window = Restaurer « { $title } »
    .hint = Réaffiche toutes les fenêtres
action-detach-project-manager = Détacher le gestionnaire de projet
    .hint = Place le gestionnaire de projet dans sa propre fenêtre
    .disabled = Indisponible pendant le choix d'une colonne
action-reattach-project-manager = Réattacher le gestionnaire de projet
    .hint = Replace le gestionnaire de projet dans la fenêtre principale
    .disabled = Indisponible pendant le choix d'une colonne

action-cut = Couper
action-copy = Copier
    .disabled = Les blocs sélectionnés ne partagent ni lignes ni colonnes : ils ne se copient pas ensemble
action-copy-with-header = Copier avec l'en-tête
    .hint = Copie les valeurs et l'en-tête de colonne
grid-drag-rows =
    { $count ->
        [one] { $count } ligne
       *[other] { $count } lignes
    }
graph-row-series = Ligne { $number }
graph-series-broken-reference = (référence rompue)
graph-series-broken-reference-named = { $name } — référence rompue
graph-series-empty-text = (vide) { $column }
graph-legend-more = { $count ->
    [one] … et { $count } autre
   *[other] … et { $count } autres
    }
status-row-no-x-prime = Aucune colonne de cette feuille n'a de valeur x' : rien à tracer
row-drop-title = Tracer les lignes
row-drop-confirm = Ce graphique a déjà un axe X. Tracer les lignes contre un nouvel axe X, ou contre l'axe présent ?
row-drop-new-axis = Créer un axe
    .hint = Ajoute un calque avec son propre axe X, gradué par les valeurs x'
row-drop-present-axis = Utiliser l'axe présent
    .hint = Trace les lignes contre l'axe X du calque actif
grid-drag-columns =
    { $count ->
        [one] { $count } colonne
       *[other] { $count } colonnes
    }
action-select-all = Tout sélectionner
    .hint = Sélectionne toutes les colonnes de la feuille, en-têtes compris
action-paste = Coller
    .disabled = Sélectionner un seul bloc de cellules ou des colonnes contiguës pour coller
action-paste-in-place = Coller à l'identique
    .hint = Colle à la position d'origine de la copie
    .disabled = Copier d'abord depuis la grille. Un texte venu d'ailleurs n'a pas de position d'origine
action-paste-transposed = Coller transposé
    .hint = Colle les cellules copiées en échangeant lignes et colonnes, en valeurs
    .disabled = Sélectionner un seul bloc de cellules ou des colonnes contiguës pour coller
action-clear = Effacer
    .hint = Vide les cellules sélectionnées
action-remove-formula-keep-data = Retirer la formule, garder les données
    .hint = Retire la formule et garde les valeurs calculées comme données ordinaires
    .disabled = Sélectionnez une colonne qui a une formule
column-move = Déplacer
action-move-columns-first = Déplacer au début
    .hint = Déplace les colonnes sélectionnées au début de la feuille, dans leur ordre
    .disabled = Les colonnes sélectionnées sont déjà en tête
action-move-columns-left = Déplacer vers la gauche
    .hint = Déplace chaque colonne sélectionnée d'une place vers la gauche
    .disabled = Une colonne sélectionnée est déjà la première
action-move-columns-right = Déplacer vers la droite
    .hint = Déplace chaque colonne sélectionnée d'une place vers la droite
    .disabled = Une colonne sélectionnée est déjà la dernière
action-move-columns-last = Déplacer à la fin
    .hint = Déplace les colonnes sélectionnées à la fin de la feuille, dans leur ordre
    .disabled = Les colonnes sélectionnées sont déjà en fin de feuille
action-reset-column-widths = Réinitialiser la largeur
    .hint = Remet les colonnes sélectionnées à la largeur par défaut
    .disabled = Les colonnes sont déjà à la largeur par défaut
action-delete-columns = Supprimer
    .hint = Retire les colonnes sélectionnées de la feuille. Annuler les rend avec leurs valeurs
action-delete-shift-up = Supprimer et remonter
    .hint = Supprime tout de suite et remonte les cellules. La touche Suppr efface d'abord, puis supprime

shortcut-backspace = Retour arrière
shortcut-delete = Suppr

tabs-previous-worksheets = Afficher les feuilles précédentes
tabs-next-worksheets = Afficher les feuilles suivantes



window-kind-workbook = Classeur
window-kind-graph = Graphique
window-kind-note = Note
window-deleted = { $kind } { $id } (élément supprimé)

status-ready = Prêt
status-history = Afficher les 50 derniers messages
status-history-title = Messages
status-history-empty = Aucun message pour l'instant. Les messages de vos actions apparaîtront ici
status-history-time = { $time } UTC
status-history-repeated = { $text } (×{ $count })
status-level-warning = Avertissement
status-level-error = Erreur
status-formula-now-reads = { $count ->
    [one] La formule de la colonne { $column } lit maintenant { $formula }
   *[other] { $count } formules lisent maintenant les colonnes ou les feuilles apparues
}
status-saved = Enregistré dans { $path }
status-saved-over-limit = Enregistré dans { $path }, mais le fichier ({ $size } Mo) dépasse la limite d'ouverture de { $limit } Mo. Relever la limite dans Fichier > Préférences > Général pour le rouvrir
status-loaded = Chargé depuis { $path }
status-load-discarded-calculations = { $count } { $count ->
        [one] calcul
       *[other] calculs
    }
status-load-discarded-corrections = { $count } { $count ->
        [one] trace de correction
       *[other] traces de correction
    }
status-load-discarded-and = { $first } et { $second }
status-load-discarded = { $what } { $total ->
        [one] a été écarté
       *[other] ont été écartés
    } du projet ({ $ids })
status-load-discarded-corrections-only = { $what } { $total ->
        [one] a été écartée
       *[other] ont été écartées
    } du projet ({ $ids })
status-nothing-to-undo = Rien à annuler
status-nothing-to-redo = Rien à rétablir
status-clipboard-unreadable = Presse-papiers vide ou illisible
status-paste-non-contiguous = Impossible de coller dans une sélection non contiguë
status-paste-transposed-nothing = Rien à coller transposé : parmi les champs d'en-tête copiés, seul x' peut être collé
status-paste-header-rows-dropped =
    { $count ->
        [one] Une ligne d'en-tête autre que x' n'a pas été collée
       *[other] { $count } lignes d'en-tête autres que x' n'ont pas été collées
    }
status-paste-columns-added =
    { $count ->
        [one] Une colonne a été ajoutée pour contenir le collage
       *[other] { $count } colonnes ont été ajoutées pour contenir le collage
    }
status-cell-decimal-comma = « { $text } » a été lu { $value } (virgule décimale)
status-paste-fields-dropped =
    { $count ->
        [one] Un champ d'en-tête ne tenait pas dans la feuille et n'a pas été collé
       *[other] { $count } champs d'en-tête ne tenaient pas dans la feuille et n'ont pas été collés
    }
status-formula-comma-rewritten = Lu comme la plage de { $from } à { $to } et réécrit { $rewritten }. Pour le nombre { $decimal }, l'écrire avec un point
status-graph-copy-refused-selection = Graphique non copié : un de ses éléments est sélectionné. Appuyez sur Échap pour désélectionner, puis copiez de nouveau
status-graph-copied = Graphique copié en { $formats }
status-graph-copied-partly = Graphique copié en { $formats } ; { $missing } n'a pas pu être préparé
status-graph-copied-data = Graphique copié en { $formats } et en objet LibreOffice qui porte ses données
status-graph-copied-data-partly = Graphique copié en { $formats } et en objet LibreOffice qui porte ses données ; { $missing } n'a pas pu être préparé
status-graph-copied-without-data = Graphique copié en { $formats } sans ses données : { $cause }
status-results-copied = Résultats copiés sous forme de tableau
status-graph-copied-object = Graphique copié avec ses données comme objet
status-language-not-saved = Impossible d'enregistrer le choix de la langue : { $detail }

## Fenêtre d'import (#44)
## Les noms de modèles et le contenu des fichiers sont des données : jamais traduits.

import-window-title = Importer
import-button-finish = Terminer
    .hint = Importe avec les réglages actuels (Entrée)


# Valeurs partagées par plusieurs listes.
common-auto = Auto
common-advanced = Avancé
common-auto-value = Auto ({ $value })
common-value-auto = { $value } (auto)
import-option-none = Aucun
import-option-comma = Virgule
import-option-dot = Point
import-option-space = Espace
import-option-apostrophe = Apostrophe
import-option-other = Autre

# Types de colonne, partagés par « Lu comme » et « Type ».
column-type = Type
column-type-numeric = Numérique
column-type-mixed = Mixte
column-type-datetime = Date et heure

# Étape 1 : fichiers et modèle.
import-template-untitled = Sans titre
import-files-export-title = Exporter le modèle
import-files-import-title = Importer un modèle
import-files-template-filter = Modèle d'import
import-files-add-title = Choisir les fichiers à importer
import-files-remove = Retirer

# Étape 2 : format.
import-delimiter-semicolon = Point-virgule
import-delimiter-tab = Tabulation
import-delimiter-whitespace = Espaces
import-delimiter-fixed = Largeur fixe

# Étape 3 : en-tête et fin des données.
import-column-names = Noms des colonnes

# Étape 4 : colonnes.
import-columns-values = Valeurs

# Étape 5 : métadonnées.

# Étape 6 : destination et modèle.
import-destination-mode = Dans le classeur actif
import-mode-new-sheet = Nouvelle feuille
import-mode-replace = Remplacer la feuille active
import-mode-add-columns = Ajouter des colonnes à la feuille active
import-mode-add-rows = Ajouter des lignes à la feuille active
import-destination-multiple = Plusieurs fichiers
import-layout-per-file = Une feuille par fichier
import-layout-side-by-side = Une feuille, côte à côte (X Y X Y…)
import-layout-shared-x = Une feuille, X du premier fichier partagé

# Volet d'aperçu.
import-preview-title = Aperçu
import-preview-empty = Choisir un fichier pour voir un aperçu
import-result-count = { $count } colonnes après import
import-role-data-start = Les données commencent ici
import-role-data-end = Les données finissent ici
import-role-clear = Effacer le rôle
import-role-note-select-first = Sélectionner d'abord une ligne dans l'aperçu.
import-role-note-one-line = { $role } prend une seule ligne : ligne { $line }
import-role-note-span = { $role } prend l'étendue des lignes { $from } à { $to }
import-role-note-end-after-start = Les données ne peuvent pas finir avant de commencer.

## Maquette F (#488) : configuration automatique de l'import
import-auto-pill = auto
import-auto-recipe-name = Auto · { $family }
import-auto-family-jasco = JASCO
import-auto-family-jcamp = Style JCAMP
import-auto-family-table = Tableau simple
import-auto-family-text = Tableau de texte
import-auto-sep-semicolon = des points-virgules
import-auto-sep-tab = des tabulations
import-auto-sep-comma = des virgules
import-auto-sep-space = des espaces
import-auto-sep-none = rien (une seule colonne)
import-auto-target-all = toutes les colonnes
import-auto-prop-long-name-y = Nom long de Y
import-auto-prop-units-x = Unités de X
import-auto-prop-units-y = Unités de Y
import-auto-prop-comment-y = Commentaire de Y
import-auto-prop-sheet-name = Nom de la feuille
import-auto-prop-nothing = Rien
import-auto-prop-suffix = → { $target } · { $field } : { $result }
import-mark-kind-tip = { $family } · { $sep } · décimale { $decimal } · { $columns } colonnes
import-mark-refused-binary = Pas un fichier texte
import-mark-refused-empty = Fichier vide
import-mark-refused-numbers = Aucun nombre trouvé
import-refused-binary = Ce fichier n'est pas du texte (format propre au logiciel de l'appareil). Exporte-le en CSV ou TXT depuis ce logiciel, puis importe ce fichier-là.
import-refused-empty = Ce fichier est vide.
import-refused-numbers = Aucune ligne de nombres dans ce fichier.
import-mark-refused-nmr = RMN non prise en charge
import-refused-nmr = Ce fichier contient des données RMN (JCAMP-DX). StokesForge ne lit pas les spectres RMN.
status-import-skipped =
    { $count ->
        [one] { $count } fichier laissé de côté (pas lisible comme tableau).
       *[other] { $count } fichiers laissés de côté (pas lisibles comme tableau).
    }
import-check-points-ok = { $count } points annoncés, { $count } lus
import-check-points-bad = Le fichier annonce { $declared } points, { $read } lus
import-why-encoding = Le fichier n'est pas en UTF-8 : il est lu en { $name }.
import-why-separator = Les nombres de la ligne { $line } sont séparés par { $sep } : { $columns } colonnes.
import-why-decimal-comma = La ligne { $line } écrit les décimales avec une virgule (comme 14,98).
import-why-decimal-dot = La ligne { $line } écrit les décimales avec un point (comme 14.98).
import-why-data-start = La ligne { $line } est la première ligne de nombres : { $rows } lignes de { $columns } colonnes.
import-why-marker = La ligne { $line } dit { $text } : l'en-tête s'arrête là, quelle que soit sa longueur.
import-why-xprime = La ligne { $line } n'a que des nombres, avec une case vide au début : ce sont les temps de chaque spectre (x').
import-why-name-xprime = La ligne { $line } commence par un mot, puis des nombres : le mot est le nom, les nombres sont les x'.
import-why-names = La ligne { $line } est du texte juste au-dessus des nombres : ce sont les noms des colonnes.
import-why-long-name = La ligne { $line } est du texte au-dessus des nombres : ce sont les noms longs.
import-why-units = La ligne { $line } est du texte sous les noms longs : ce sont les unités.
import-why-same-line = Les noms de la ligne { $line } portent leur unité entre parenthèses : Nom (unité).
import-why-end-blank = Les données s'arrêtent à la ligne vide { $line }.
import-why-end-section = La ligne { $line } ouvre une partie qui n'est plus de la mesure : les données s'arrêtent avant.
import-why-end-text = La ligne { $line } n'est plus un nombre : les données s'arrêtent avant.
import-why-footer = { $count } lignes « clé ; valeur » suivent les données : elles sont gardées en métadonnées.
import-why-sheet-name = La ligne { $line } dit { $key } : il nomme le nouveau classeur, ou la feuille quand les données vont dans un classeur existant.
# Feuille d'un nouveau classeur par fichier, tant qu'aucune valeur d'une colonne importée ne change (#488).
import-sheet-raw-data = Données brutes
# Début de son nom au premier changement : Feuille1, Feuille2…
import-sheet-modified-base = Feuille
import-why-prop-units = La ligne { $line } dit { $source } : l'unité de { $target } est { $result }.
import-why-prop-long-name = La ligne { $line } dit { $source } : le nom long de { $target } est { $result }.
import-why-prop-comment = La ligne { $line } dit { $source } : le commentaire de { $target } est { $result }.

## Entrées d'historique (#46)
## Une clé par variante de `HistoryLabel`. Une commande à l'infinitif ; un nom
## choisi par l'utilisateur est entre « » ; une colonne est sa lettre de grille.

history-set-cells = Modifier les cellules
history-set-cells-in-column = Modifier les cellules de la colonne { $column }
history-add-column = Ajouter une colonne
history-delete-column = Supprimer la colonne
history-delete-column-named = Supprimer la colonne { $column }
history-rename = Renommer « { $from } » en « { $to } »
history-rename-unnamed = Renommer en « { $to } »
history-move = Déplacer
history-move-named = Déplacer « { $name } »
history-set-column-type = Changer le type de la colonne
history-set-column-type-of = Changer le type de la colonne { $column }
history-insert-rows =
    Insérer { $count } { $count ->
        [one] ligne
       *[other] lignes
    }
history-delete-rows =
    Supprimer { $count } { $count ->
        [one] ligne
       *[other] lignes
    }
history-delete-cells =
    Supprimer des cellules et remonter ({ $count } { $count ->
        [one] ligne
       *[other] lignes
    })
history-add-folder = Ajouter le dossier « { $name } »
history-add-workbook = Ajouter un classeur
history-add-empty-workbook = Ajouter un classeur vide
history-add-worksheet = Ajouter une feuille
history-duplicate-worksheet = Dupliquer la feuille
history-duplicate-worksheet-named = Dupliquer la feuille « { $name } »
history-add-graph = Ajouter un graphique
history-add-note = Ajouter une note
history-add-script-settings = Ajouter des réglages de script
history-remove-node = Supprimer
history-remove-node-named = Supprimer « { $name } »
history-set-window-meta = Modifier les propriétés de la fenêtre
history-set-window-meta-named = Modifier les propriétés de « { $name } »
history-set-sheet-raw-mark = Marquer la feuille comme données brutes
history-set-sheet-raw-mark-named = Marquer la feuille « { $name } » comme données brutes
history-set-note-text = Modifier la note
history-set-note-text-named = Modifier la note « { $name } »
history-set-script-settings-text = Modifier les réglages de script
history-set-script-settings-text-named = Modifier les réglages de script « { $name } »
history-set-column-meta = Modifier les propriétés de la colonne
history-set-column-meta-of = Modifier les propriétés de la colonne { $column }
history-set-plot-spec = Modifier le graphique
history-set-plot-spec-named = Modifier le graphique « { $name } »
history-set-project-themes = Modifier les thèmes du projet
history-set-saved-colors = Modifier les couleurs enregistrées
history-sort-folder = Trier le dossier
history-sort-folder-named = Trier le dossier « { $name } »
# The label of an extension's write: the extension's own name (#616).
history-extension = { $name }
history-macro-paste-cells = Coller
history-macro-clear-selection = Effacer la sélection
history-macro-graph-properties = Modifier les propriétés du graphique
history-macro-import = Importer
history-macro-add-workbook = Ajouter un classeur
history-macro-add-worksheet = Ajouter une feuille
history-macro-script = Exécuter le script
history-macro-set-columns-type = Changer le type des colonnes
history-macro-set-columns-role = Changer le rôle des colonnes
history-macro-analysis-to-graph = Analyser et tracer
history-macro-analysis-to-workbook = Analyser dans un nouveau classeur
history-macro-show-data = Afficher les données
history-macro-remove-formula = Retirer la formule
history-macro-delete-columns = Supprimer des colonnes
history-macro-move-columns = Déplacer des colonnes
history-macro-analyze-rows = Analyser des lignes
history-macro-apply-theme = Appliquer un thème
history-macro-add-document-graphs = Ajouter des graphiques d'un document
history-transpose-rows = Transposer les lignes
history-recalculate-transpose = Recalculer la feuille transposée
history-transpose-auto-on = Cocher Recalculer automatiquement
history-transpose-auto-off = Décocher Recalculer automatiquement
history-transpose-follow-value = Suivre la valeur de X
history-transpose-follow-row = Suivre les numéros de ligne

## Annuler et rétablir

history-undo = Annuler
history-undo-entry = Annuler « { $label } »
history-redo = Rétablir
history-redo-entry = Rétablir « { $label } »
history-undone = Annulé : { $label }
history-undone-last = Dernière action annulée
history-redone = Rétabli : { $label }
history-redone-last = Dernière action rétablie

## Erreurs (#47)
## Le texte brut des crates du dessous reste en anglais ; chaque variante est
## associée à l'une de ces clés dans `src/errors.rs`. Ce qui s'est passé, puis
## quoi faire (seulement si utile). `{ $detail }` est la cause brute, non traduite.

# Modèle de projet
error-model-invalid-name = Nom invalide : { $detail }
error-model-duplicate-name = Nom déjà utilisé : { $detail }
error-model-invalid-path = Chemin invalide : { $detail }
error-model-invalid-structure = Opération non autorisée : { $detail }
error-model-unknown-object = Cet objet n'existe plus dans le projet
error-model-index-out-of-bounds = Position hors limites : { $detail }
error-model-incompatible-values = Valeurs incompatibles : { $detail }
error-model-ids-exhausted = Plus aucun objet ne peut être créé dans ce projet
error-model-concurrent-edit = La colonne a changé pendant sa modification. Réessayer
error-model-formula-column-read-only = Cette colonne est calculée par une formule. Modifier la formule pour changer ses valeurs

# Actions groupées et historique
error-command-no-group = Aucune action groupée en cours
error-command-busy = Indisponible pendant une autre action. La terminer d'abord
error-command-limit-not-empty = La limite de l'historique ne peut changer que lorsqu'il est vide
error-command-group-too-deep = Les actions groupées sont imbriquées trop profondément (limite : { $limit })
error-command-foreign-group = Une autre action est en cours. Attendre sa fin, puis réessayer

# Moteur
error-session-closed = Le projet n'est plus disponible. Redémarrer StokesForge

# Extensions (#616)
error-extension-stale-epoch = Le projet a été remplacé pendant l'exécution de l'extension
error-extension-stale-read = Une colonne lue par l'extension a changé pendant son exécution
error-extension-busy = Une autre modification est en cours. Réessayer dans un instant
error-extension-unseen = L'extension a voulu modifier une colonne qu'elle n'avait pas lue
error-extension-mixed-column = Une extension ne peut pas écrire dans une colonne qui mêle nombres et texte
error-extension-formula-column = Une extension ne peut pas écrire dans une colonne qui contient une formule
error-extension-analysis-column = Une extension ne peut pas écrire dans une colonne produite par une analyse
error-extension-not-a-column = L'extension visait un élément qui n'est pas une colonne
error-extension-not-a-sheet = L'extension visait un élément qui n'est pas une feuille
error-extension-shortening = Le résultat a { $new_len } lignes, moins que les { $len } de la colonne qu'il remplace
error-extension-non-finite = Un réglage conservé par l'extension n'est pas un nombre fini
error-extension-panicked = Le résultat de l'extension n'a pas pu être appliqué

# Extensions (#617)
extension-data-label = Données
extension-use-selection = Utiliser la sélection
    .hint = Prend les colonnes ou les lignes sélectionnées dans la feuille comme données
extension-use-selection-none = Sélectionner d'abord des colonnes ou des lignes dans une feuille
extension-row-not-taken = Cette extension ne lit pas les lignes. Transposez d'abord la ligne { $number }, puis choisissez sa nouvelle colonne
extension-row-x-prime-not-y = La colonne { $letter } ({ $name }) a un x' mais pas le rôle Y : la ligne transposée perdrait son point. Effacer son x' ou lui donner le rôle Y
extension-rows-numbered =
    { $count ->
        [one] { $sheets } n'a pas de valeurs x'. Sa feuille transposée utilise les numéros de colonne 1, 2, 3… comme x'.
       *[other] { $sheets } n'ont pas de valeurs x'. Leurs feuilles transposées utilisent les numéros de colonne 1, 2, 3… comme x'.
    }
extension-attach = Attacher au graphe
    .hint = Affiche ce panneau à droite du graphe actif
extension-detach = Détacher
    .hint = Remet ce panneau dans une fenêtre libre
extension-update = Actualiser
    .hint = Relance l'extension sur les données modifiées
extension-restart = Relancer
    .hint = Relance l'extension ; les données et les réglages restent
extension-stop = Arrêter
    .hint = Arrête l'extension maintenant ; rien de plus n'est écrit
extension-open-log = Ouvrir le journal
    .hint = Ouvre le fichier journal de cette extension
extension-status-ready = Prêt
extension-status-computing = Calcul…
extension-status-preparing = Préparation de Python…
extension-status-starting = Démarrage…
extension-status-stopped = Arrêtée
extension-status-crashed = L'extension s'est arrêtée
extension-status-data-changed = Données modifiées
extension-status-no-data = Choisir les données
extension-reason-starting = L'extension démarre
extension-reason-not-running = L'extension ne tourne pas. Utiliser Relancer
extension-reason-no-data = Choisir d'abord les données
extension-reason-no-change = Les données n'ont pas changé
extension-reason-no-extension = Cette extension est fermée
extension-attach-no-graph = Ouvrir d'abord un graphe
extension-menu-title = Extensions
extension-menu-open-file = Ouvrir un fichier…
    .hint = Ouvre une extension depuis n'importe quel dossier
extension-menu-open-folder = Ouvrir le dossier des extensions
    .hint = Ouvre le dossier d'où les extensions de ce menu sont lues
extension-menu-empty = Aucune extension
extension-menu-empty-reason = Placer des fichiers Python dans le dossier des extensions
extension-menu-folder-unavailable = Le dossier de configuration n'est pas disponible
extension-open-title = Ouvrir une extension
extension-file-filter = Extension (fichier Python)
extension-trust-title = Ouvrir une extension
extension-trust-message = « { $name } » est un fichier Python qui s'exécute sur cet ordinateur avec vos droits d'accès. Ne l'ouvrir que si sa source est de confiance
extension-trust-installs = Elle installe : { $packages }
extension-trust-open = Ouvrir
    .hint = Ouvre le fichier et l'exécute
extension-menu-python = Environnements Python…
    .hint = Affiche le Python de chaque extension et supprime ceux que rien n’utilise
preferences-python = Python
preferences-python-note = Chaque extension s’exécute dans un Python préparé d’après les paquets que son fichier déclare. Choisir… en exécute une dans un Python que vous avez installé (3.11 ou plus récent, avec numpy).
python-env-empty = Aucune extension n’a encore été ouverte
python-env-looking = Recherche…
python-env-column-extension = Extension
python-env-column-python = Python
python-env-column-packages = Paquets
python-env-column-size = Espace
python-env-python-default = Python de StokesForge { $version }
python-env-python-built = Python { $version }
python-env-python-pending = Python { $requires }, pas encore préparé
python-env-packages-own = Gérés par vous
python-env-size = { $size } Mo
python-env-missing = Fichier introuvable
python-env-checking = Vérification…
python-env-choose = Choisir…
    .hint = Exécute cette extension dans un Python que vous avez installé
python-env-reset = Réinitialiser
    .hint = Exécute cette extension dans le Python que StokesForge prépare
python-env-pick-title = Choisir un Python
python-env-unused =
    { $count ->
        [one] Inutilisé : { $count } environnement, { $size } Mo
       *[other] Inutilisés : { $count } environnements, { $size } Mo
    }
python-env-remove-unused = Supprimer les inutilisés
    .hint = Supprime les environnements qu’aucun fichier d’extension n’utilise. Ils sont préparés à nouveau au besoin
python-env-removing = Suppression…
python-env-sweeping = Nettoyage…
python-env-removed =
    { $count ->
        [one] { $count } environnement supprimé, { $size } Mo libérés
       *[other] { $count } environnements supprimés, { $size } Mo libérés
    }
error-python-env-remove = Certains environnements n’ont pas pu être supprimés. Voir le journal
disabled-python-env-busy = Attendez la fin de la tâche en cours
disabled-python-env-nothing-unused = Aucun environnement n’est inutilisé
extension-overwrite-title = Résultat modifié
extension-overwrite-message = La colonne « { $column } » écrite par « { $name } » a été modifiée depuis. La remplacer, ou écrire le résultat dans une nouvelle colonne ?
extension-overwrite-overwrite = Remplacer
    .hint = Écrit le résultat sur la colonne modifiée
extension-overwrite-new = Nouvelle colonne
    .hint = Garde la colonne modifiée et écrit le résultat dans une nouvelle
extension-overwrite-cancel = Annuler
status-extension-closed-mid-commit = « { $name } » a été fermée avant l'écriture de son résultat. Rien n'a été modifié
error-extension-no-tool = L'extension ne déclare aucun outil à exécuter
error-extension-unknown-input = Le résultat de l'extension désigne une courbe qu'elle n'a pas déclarée
error-extension-log = Le fichier journal de l'extension n'a pas pu être créé : { $cause }
error-extension-launch = L'extension n'a pas pu démarrer : { $cause }
error-extension-setup-packages = Les paquets Python n'ont pas pu être installés
error-extension-setup-interpreter = Ce Python ne peut pas exécuter d'extensions : il faut Python 3.11 ou plus récent avec numpy
error-extension-ui-newer = Cette extension demande une version plus récente de StokesForge pour afficher son panneau
error-extension-ui-unknown-widget = Le panneau de l'extension contient un contrôle que cette version ne connaît pas ({ $kind }, numéro { $position })
error-extension-ui-invalid = Le panneau de l'extension n'est pas valide : { $what }, { $reason }
error-extension-ui-malformed = { $detail }
error-extension-ui-duplicate-id = « { $id } » est utilisé deux fois
error-extension-ui-empty-id = un nom est vide
error-extension-ui-empty-label = un libellé est vide
error-extension-ui-empty-range = la plus petite valeur doit être inférieure à la plus grande
error-extension-ui-not-finite = un nombre n'est pas fini
error-extension-ui-bad-step = le pas doit être supérieur à zéro
error-extension-ui-default-out = la valeur initiale est hors des bornes
error-extension-ui-empty-options = une liste n'a aucune option
error-extension-ui-duplicate-option = l'option « { $option } » apparaît deux fois
error-extension-tool = L'extension a signalé une erreur. Son fichier journal en donne le détail
error-extension-tool-data = L'extension n'a pas reçu ses données
error-extension-tool-missing = L'extension n'a pas l'outil qu'on lui a demandé d'exécuter
error-extension-tool-panic = L'extension s'est arrêtée de façon inattendue. Son fichier journal en donne le détail
error-extension-unsupported = Cette version de StokesForge ne peut pas exécuter d'extensions
error-extension-protocol = L'extension a été écrite pour une autre version de StokesForge
error-extension-tool-other = L'extension a signalé une erreur ({ $kind }). Son fichier journal en donne le détail
error-extension-output-unknown = L'extension a renvoyé un résultat qu'elle n'a pas déclaré ({ $name })
error-extension-output-missing = L'extension n'a pas renvoyé le résultat « { $name } »
error-extension-note = Le réglage « { $setting } » ne peut pas être conservé avec le résultat

# Fichiers de projet
error-file-io = Impossible d'accéder à { $path } : { $detail }
error-file-not-stokesforge = { $path } n'est pas un fichier StokesForge
error-file-too-new = { $path } a été enregistré par une version plus récente de StokesForge (format de fichier { $found }, cette version lit jusqu'au format { $supported }) : mettez à jour StokesForge pour l'ouvrir
error-file-too-many-cells = { $path } déclare trop de cellules ({ $cells } millions, limite { $limit } millions). Relever la limite dans Fichier > Préférences > Général, puis rouvrir le fichier
error-file-too-large = { $path } est trop volumineux pour être ouvert ({ $size } Mo, limite { $limit } Mo). Relever la limite dans Fichier > Préférences > Général, puis rouvrir le fichier
error-file-corrupt = { $path } est endommagé : { $detail }
error-file-invalid-project = { $path } ne contient pas de projet valide : { $detail }
error-file-unknown-feature = { $path } utilise des fonctions d'une version plus récente de StokesForge ({ $detail })
error-graph-data-newer = Ces données viennent d'une version plus récente de StokesForge
error-graph-data-too-large = Les données dépassent { $limit } Mio
error-graph-data-damaged = Les données sont abîmées : { $detail }
error-figure-newer = { $path } contient des données d’une version plus récente de StokesForge : mettez StokesForge à jour pour l’ouvrir
error-figure-too-large = Les données de { $path } dépassent { $limit } Mio
error-figure-damaged = Les données de { $path } sont abîmées : { $detail }
error-figure-no-data = { $path } est une image sans données. Seul un SVG enregistré avec ses données peut être ouvert
error-figure-drop-several = Déposez seule une image avec données
error-figure-drop-busy = Terminez ce qui est ouvert ou en cours, puis déposez l’image à nouveau
status-figure-opened = Données de { $path } ouvertes dans un nouveau projet
status-figure-old-png = { $path } est un PNG avec des données d’une ancienne version. StokesForge 2 ne lira plus les données d’un PNG : exportez-le à nouveau en SVG pour les garder
error-file-changed = { $path } a été modifié ailleurs depuis son ouverture ou son enregistrement. Le recharger avant d'enregistrer
error-file-unreadable-target = Impossible d'enregistrer sur { $path } : c'est un fichier StokesForge illisible ({ $detail }). Utilisez Enregistrer sous avec un autre nom, ou déplacez d'abord ce fichier

# Import
error-import-binary = Le fichier n'est pas un texte lisible
error-import-empty = Le fichier est vide
error-import-no-data = Aucune donnée après l'en-tête. Vérifier le nombre de lignes d'en-tête
error-import-whitespace-thousands = L'espace ne peut pas à la fois séparer les colonnes et grouper les milliers. Choisir un autre séparateur de colonnes ou de milliers
error-import-file = { $path } : { $detail }
error-import-origin-not-origin = Le fichier n'est pas un projet Origin
error-import-origin-opju-unsupported = Ce fichier .opju utilise une partie du format que StokesForge ne sait pas encore lire. L'ouvrir dans Origin Viewer (gratuit) et l'enregistrer en .opj (Origin 2018 à 2022b sait aussi enregistrer en .opj)
error-import-origin-too-many-cells = Le fichier Origin semble endommagé : il annonce plus de données qu'il ne peut en contenir
error-import-origin-too-much-text = Le fichier Origin semble endommagé : il annonce plus de texte qu'il ne peut en contenir
error-import-origin-version = Ce fichier Origin a été enregistré par une version que StokesForge ne sait pas lire
error-import-origin-truncated = Le fichier Origin est incomplet. Il a peut-être été coupé pendant une copie ou un téléchargement
error-import-origin-bad-structure = Le fichier Origin est abîmé : sa structure n'est pas valide
error-import-origin-item-too-large = Le fichier Origin est abîmé : un élément est plus grand que le fichier
error-import-origin-too-deep = Le fichier Origin est trop complexe pour être lu
error-import-origin-short-item = Le fichier Origin est abîmé : un élément est incomplet

# Formules
error-formula-syntax = La formule est incomplète ou invalide. Vérifier les opérateurs et les parenthèses
error-formula-unknown-column = La colonne { $letter } n'existe pas dans cette feuille
error-formula-self-reference = Une formule ne peut pas faire référence à sa propre colonne ({ $letter })
error-formula-deleted-column = Colonne supprimée. Remplacer #REF par une lettre de colonne
error-formula-cycle = Des formules se renvoient l'une à l'autre en boucle. Retirer l'une des références
error-formula-reads-following-sheet = { $sheet } suit { $source } : { $source } ne peut donc rien calculer depuis elle. Décocher d'abord Recalculer automatiquement sur { $sheet }
error-formula-too-deep = La formule est trop imbriquée. La simplifier (moins de parenthèses imbriquées ou de termes enchaînés)
error-formula-unknown-function = Fonction { $name } inconnue. Vérifier son orthographe
error-formula-unknown-function-suggestion = Fonction { $name } inconnue. Vouliez-vous écrire { $suggestion } ?
# Nombres d'arguments acceptés par une fonction (#404) : `count` est le nombre
# de valeurs acceptées, `first` et `last` la plus petite et la plus grande,
# `second` celle qui suit la première (trois valeurs : « 1, 2 ou 3 »). Un terme
# Fluent n'accepte pas de variables : la phrase est écrite dans les deux messages.
error-formula-wrong-argument-count = La fonction { $name } attend { $count ->
        [1] { $first ->
            [0] aucun argument
            [1] 1 argument
           *[other] { $first } arguments
        }
        [2] { $first } ou { $last } arguments
       *[other] { $first }, { $second } ou { $last } arguments
    } (reçu : { $found })
error-formula-wrong-argument-count-suggestion = La fonction { $name } attend { $count ->
        [1] { $first ->
            [0] aucun argument
            [1] 1 argument
           *[other] { $first } arguments
        }
        [2] { $first } ou { $last } arguments
       *[other] { $first }, { $second } ou { $last } arguments
    } (reçu : { $found }). Écrire plutôt { $suggestion }
error-formula-not-a-function = { $letter } est une colonne, pas une fonction. Pour multiplier, écrire { $letter }*(...)
error-formula-pi-needs-parentheses = Pour le nombre π, écrire pi() (un pi seul serait la colonne PI)
error-formula-column-expected = La fonction { $name } lit une colonne entière. Lui donner une lettre de colonne, pas un calcul (B, pas B*2)
error-formula-no-paired-x = La colonne lue par cette formule n'a pas de colonne X. Placer à sa gauche une colonne de rôle X
error-formula-no-point = La formule n'a trouvé aucun point à calculer : la colonne ou la plage est vide, ou la valeur demandée est hors des X. Vérifier les bornes
error-number-too-large = Le nombre { $number } est trop grand. Le plus grand vaut environ 1,8e308
error-number-too-small = Le nombre { $number } est trop petit pour être stocké. Le plus petit vaut environ 4,9e-324 ; écrire 0 pour zéro
error-paste-number-too-large = Rien n'a été collé. Le nombre { $number } (ligne { $row }) est trop grand. Le plus grand vaut environ 1,8e308
error-paste-number-too-small = Rien n'a été collé. Le nombre { $number } (ligne { $row }) est trop petit pour être stocké. Le plus petit vaut environ 4,9e-324 ; écrire 0 pour zéro
error-formula-unknown-sheet = Il n'y a pas de feuille nommée { $name } dans ce classeur. Vérifier son orthographe
error-formula-unknown-workbook = Il n'y a pas de classeur nommé { $name }. Vérifier son orthographe
error-formula-workbook-without-sheet = Une référence à un autre classeur nomme sa feuille. Écrire [{ $name }]Sheet1!B
error-formula-ambiguous-workbook = Plusieurs classeurs s'appellent { $name }. Écrire le chemin depuis la racine du projet, par exemple [Dossier/{ $name }]Sheet1!B
error-formula-ambiguous-name = Plusieurs objets s'appellent { $name } à la casse près. Renommer l'un d'eux
error-formula-unknown-column-in = La colonne { $column } n'existe pas dans la feuille { $sheet }
error-formula-remote-x = La colonne X d'un at() sur une autre feuille se lit dans cette feuille. L'écrire sans préfixe (D, pas Sheet3!D)
error-paste-formula-kept = La formule de la colonne { $column } ne se calcule pas : { $reason }
error-paste-formulas-kept = Les formules des colonnes { $columns } ne se calculent pas. { $first } : { $reason }

# Affichage et export du graphique
error-render-unknown-graph = Ce graphique n'existe plus
error-render-not-a-graph = Cet objet n'est pas un graphique
error-export-drawing = Impossible de dessiner le graphique : { $detail }
error-export-write = Impossible d'écrire { $path } : { $detail }
error-export-fonts = Impossible de charger les polices : { $detail }
error-export-reread = Impossible de préparer la figure pour l'export : { $detail }
error-export-pdf = Impossible de créer le PDF : { $detail }
error-export-png-scale = Résolution PNG invalide ({ $scale }). Utiliser un nombre positif
error-export-png-size = La taille du PNG est invalide ({ $width }×{ $height } px). Augmenter la résolution
error-export-png-encode = Impossible d'encoder le PNG : { $detail }
error-export-emf-size = Le graphique n'a pas de taille utilisable pour l'image vectorielle
error-export-emf-too-large = L'image vectorielle du graphique est trop grande (plus de { $limit } octets)

# Scripts
error-script-thread = Impossible de démarrer le moteur de script : { $detail }
error-script-read-file = Impossible de lire le fichier de script { $path } : { $cause }
error-script-busy = Un script est déjà en cours
error-script-stopped = Le moteur de script s'est arrêté. Relancer le script
error-script-runner-files = Impossible d'écrire les fichiers dont le lanceur de scripts a besoin : { $cause }
error-script-log = Le fichier journal du Python des scripts n'a pas pu être créé : { $cause }
error-script-launch = Python n'a pas pu démarrer pour les scripts : { $cause }
error-script-startup = Python n'a pas démarré correctement pour les scripts : { $detail }
error-script-process-ended = Python s'est arrêté pendant le script, ses modifications sont annulées. Relancer le script pour démarrer un nouveau Python

## Propriétés du graphique et export (#43)
##
## Zone `plot-*` : fenêtre des propriétés du graphique (six onglets), cibles du
## clic droit, éditeur de texte sur le graphique. `dialog-*` : pied commun des
## dialogues modaux. `export-*` : dialogue d'export. Un attribut `.hint` est
## l'infobulle de son contrôle. Les noms saisis par l'utilisateur, les thèmes et
## les noms de colonnes sont des données, jamais traduits.

# Pied commun des dialogues modaux (`modal_dialog_with`)

dialog-ok =
    OK
    .hint = Conserve les modifications (Entrée)
dialog-cancel =
    Annuler
    .hint = Abandonne les modifications (Échap)
dialog-close =
    Fermer
    .hint = Ferme cette fenêtre (Entrée)

# Fenêtre et onglets

plot-window-title = Propriétés du graphique — { $name }
plot-tab-general = Graphique
plot-tab-plot-area = Zone de tracé
plot-tab-axes = Axes
plot-tab-series = Séries
plot-tab-legend = Légende
plot-tab-essentials = Essentiels
plot-essentials-more = Plus…
plot-tab-theme = Thème
plot-tab-size = Page
plot-tab-reference-lines = Lignes de référence
    .short = Lignes de réf.
plot-tab-color-bar = Barre de couleurs
plot-axis-tab-axis = Axe
plot-axis-tab-scale = Échelle
plot-axis-tab-ticks = Graduations
plot-axis-tab-labels = Étiquettes

# Les trois axes d'un calque

plot-axis-bottom = Bas
plot-axis-left = Gauche
plot-axis-right = Droite
plot-axis-top = Haut

# Ce que désigne un clic droit (tête du menu contextuel)

plot-target-graph = Graphique
plot-target-title = Titre
plot-target-plot-area = Zone de tracé
plot-target-axis = { $side ->
        [bottom] Axe du bas
        [left] Axe de gauche
        [right] Axe de droite
       *[top] Axe du haut
    }
plot-target-axis-title = { $side ->
        [bottom] Titre de l'axe du bas
        [left] Titre de l'axe de gauche
        [right] Titre de l'axe de droite
       *[top] Titre de l'axe du haut
    }
plot-target-text = Texte
plot-target-object = Objet
plot-target-legend = Légende
plot-target-color-bar = Barre de couleurs

# Valeurs automatiques des champs de couleur

plot-color-auto-contrast = Auto (contraste avec le fond)
plot-color-auto-graph = Auto (couleur du graphe)
plot-color-auto-axis = Auto (couleur de l'axe)
plot-color-auto-white = Auto (blanc)
plot-color-same-as-line = Comme le trait

# Onglet Général

plot-general-title =
    Titre
    .hint = Affiché au-dessus du graphique
plot-title-color = Couleur du titre
plot-title-size = Taille du titre
    .hint = Taille du titre, en points. Auto suit l'échelle du texte
plot-layer-title-size = Taille du titre du calque
    .hint = Taille du titre du calque, en points. Auto suit l'échelle du texte
plot-axes-title-size = Taille du titre de l'axe
    .hint = Taille du titre de l'axe, en points. Auto suit l'échelle du texte
plot-axes-tick-label-size = Taille des étiquettes de graduation
    .hint = Taille des nombres de cet axe, en points. Auto suit l'échelle du texte
plot-axes-tick-label-color = Couleur des étiquettes de graduation
    .hint = Couleur des nombres de cet axe ; le trait et les graduations gardent la couleur de l'axe
plot-general-background = Fond
    .hint = Sur fond sombre, les couleurs Auto passent au blanc
plot-general-text-color = Couleur du texte
plot-general-axes-color = Couleur des axes
plot-general-reset-parts = Réinitialiser les parties aux réglages du graphe
    .hint = Efface les couleurs, polices et tailles propres des titres, axes, légende et textes libres, qui suivent de nouveau le graphe. Les réglages du graphe et les courbes ne changent pas
plot-general-own-colors-note = { $count ->
    [one] { $count } partie a sa propre couleur
   *[other] { $count } parties ont leur propre couleur
}
plot-general-text-scale =
    Échelle du texte (%)
    .hint = Multiplie la taille de chaque texte laissé en Auto : titres, nombres des graduations, légende, barre de couleurs et nouveaux textes libres. Une taille réglée à la main garde sa valeur
plot-stale-warning = Avertir si des données ne sont pas à jour
    .hint = Grise les courbes des calculs pas à jour et les marque, à l'écran et dans les exports

plot-size = Taille
plot-size-width = Largeur de la zone de tracé ({ $unit })
plot-size-height = Hauteur de la zone de tracé ({ $unit })
plot-size-column-width = Largeur de la zone de tracé, colonne { $n } ({ $unit })
plot-size-row-height = Hauteur de la zone de tracé, ligne { $n } ({ $unit })
plot-size-layer-background = Fond du calque
plot-size-layer-background-auto = Auto (seulement sur un autre calque)
plot-size-total = Taille de la figure ({ $unit })
    .hint = Saisir une taille redimensionne les zones de tracé. Un axe ou un titre ajouté agrandit la figure, pas elles (sauf en mode Fixe, dans Avancé). À la souris : Mode mise en page
plot-size-total-by = ×
plot-size-total-raised = Les axes et le titre demandent au moins { $minimum } ({ $unit }) : la valeur a été remontée à ce minimum
plot-size-total-lowered = Une figure peut faire { $maximum } ({ $unit }) au plus ici : la valeur a été ramenée à ce maximum
plot-size-lock-closed = La largeur et la hauteur gardent leur rapport. Cliquer pour déverrouiller
plot-size-lock-open = La largeur et la hauteur sont indépendantes. Cliquer pour garder leur rapport
plot-size-left = Zone de tracé, depuis le bord gauche ({ $unit })
plot-size-top = Zone de tracé, depuis le bord haut ({ $unit })
plot-size-left-raised = Les axes demandent au moins { $minimum } ({ $unit }) à gauche : la valeur a été remontée à ce minimum
plot-size-top-raised = Les axes et le titre demandent au moins { $minimum } ({ $unit }) en haut : la valeur a été remontée à ce minimum
plot-size-placement = Placement des calques
plot-size-placement-grid = Grille régulière
plot-size-placement-free = Libre
plot-size-position-left = Position, gauche ({ $unit })
    .hint = Gauche et Haut : position sur la page, parfois négative. Une nouvelle taille de figure met les calques à l'échelle depuis le coin en haut à gauche
plot-size-position-top = Position, haut ({ $unit })

plot-figure-size = Quand on ajoute des axes
    .hint = Grandit avec les axes : un axe ou un titre ajouté agrandit l'image. Fixe : la place de quatre axes est gardée d'avance, donc ajouter un axe laisse l'image et la zone de tracé telles quelles
plot-figure-size-grows = Grandit avec les axes
plot-figure-size-fixed = Fixe

# Onglet Zone de tracé

plot-area-layer-title =
    Titre du calque
    .hint = Affiché au-dessus de la zone de tracé
plot-area-gridlines = Quadrillage
plot-area-gridlines-vertical = Verticales (graduations X)
plot-area-gridlines-horizontal = Horizontales (graduations Y)

# Onglet Axes

plot-axes-title =
    Titre de l'axe
    .hint = Texte libre, dessiné tel quel. Les variables lisent la colonne : #ln nom long, #sn nom court, #u unités. Un nouveau graphe commence par « Nom long / Unités ».
plot-axes-scale = Type
plot-axes-scale-linear = Linéaire
plot-axes-scale-log10 = Log10
    .hint = Logarithme en base 10 : graduations aux puissances de 10
plot-axes-scale-ln = Ln
    .hint = Logarithme népérien : graduations aux puissances de e. Les points sont placés comme en Log10
plot-axes-scale-log2 = Log2
    .hint = Logarithme en base 2 : graduations aux puissances de 2. Les points sont placés comme en Log10
plot-axes-scale-reciprocal = Inverse
    .hint = 1/x : spectres en nombre d'onde. Un seul côté de 0 à la fois ; Auto garde le côté positif
plot-axes-scale-offset-reciprocal = Inverse décalé
    .hint = 1/(x + Décalage) : température en °C lue en 1/T avec 273,15 par défaut. Un seul côté du pôle à la fois
plot-axes-scale-probability = Probabilité
    .hint = Probabilité normale : données en fractions entre 0 et 1, exclus. Une loi normale trace une droite
plot-axes-scale-probit = Probit
    .hint = Mêmes positions que Probabilité, graduée en probits (5 + le quantile normal : 3, 4, 5, 6, 7). Données en fractions entre 0 et 1, exclus
plot-axes-scale-logit = Logit
    .hint = ln(x / (1 - x)) : données en fractions entre 0 et 1, exclus
plot-axes-scale-offset = Décalage
    .hint = Ajouté à x avant de prendre 1/x : 273,15 convertit les °C en K
plot-axes-hidden-points-note =
    { $count ->
        [one] 1 point sur { $of } est hors de cette échelle : masqué
       *[other] { $count } points sur { $of } sont hors de cette échelle : masqués
    }
plot-axes-from = De
plot-axes-from-auto = Auto
    .hint = Calcule maintenant la plage à partir des données, avec les marges de Préférences > Affichage > Graphiques, et l'écrit dans De et à. Elle ne suit plus les données. L'axe garde son sens
plot-axes-decimal-comma = Virgule décimale sur les graduations
    .hint = Écrit 1,5 au lieu de 1.5 sur tous les axes de ce graphe, à l'écran et dans les exports
plot-axes-show-axis = Afficher l'axe
plot-axes-own-scale =
    Échelle propre
    .hint = Donne à ce calque sa propre échelle de ce côté. Décochée, il suit l'échelle du calque qu'il recouvre
plot-axes-show-gridlines = Afficher le quadrillage
plot-axes-show-tick-labels = Afficher les étiquettes de graduation
plot-axes-show-ticks = Afficher les graduations
plot-axes-show-minor-ticks = Afficher les sous-graduations
plot-axes-minor-tick-count = Sous-graduations
    .auto = Auto
    .hint = Nombre de petits tirets entre deux graduations principales. Vide = Auto.
plot-axes-reference-line = Ligne { $number }
plot-axes-reference-add =
    Ajouter une ligne
    .hint = Trace une ligne à travers le graphique à une valeur de cet axe, à 0 au départ
plot-axes-reference-remove =
    Retirer
    .hint = Retire cette ligne de la liste

plot-axes-tick-length = Grands tirets (px)
plot-axes-minor-tick-length = Petits tirets (px)
plot-axes-tick-width = Épaisseur des tirets (pt)
plot-axes-tick-mark-color = Couleur des tirets
    .auto = Auto (couleur de l'axe)
plot-axes-label-every = Un nombre sur
    .hint = N'écrit qu'un nombre sur ce nombre, en commençant par le premier. 1 les écrit tous
plot-axes-label-factor = Multiplier les étiquettes par
    .hint = Écrit chaque étiquette de graduation multipliée par ce nombre, par exemple 100 affiche 0,5 en 50. Les données et la plage ne changent pas. Valable sur les axes Linéaire, Inverse, Inverse décalé, Probabilité et Logit
plot-axes-label-notation = Notation
    .hint = Façon d'écrire les étiquettes de graduation. Seule l'écriture change : les données et la plage ne changent pas. Sans effet sur les axes Ln et Probit
plot-axes-notation-automatic = Automatique
    .hint = L'écriture de l'échelle, comme elle a toujours été
plot-axes-notation-decimal = Décimale
    .hint = Chaque nombre écrit en entier, par exemple 1500000
plot-axes-notation-scientific = Scientifique
    .hint = Un nombre et une puissance de dix, par exemple 1,5×10⁶
plot-axes-notation-engineering = Ingénieur
    .hint = Un nombre et un préfixe SI, par exemple 250k, 1,5M, 3,3µ
plot-axes-label-digits = Chiffres significatifs
    .hint = Nombre de chiffres significatifs d'une étiquette en notation scientifique et ingénieur, de 1 à 10. Les zéros sont gardés (1,0×10⁶) et le dernier chiffre est arrondi
plot-axes-top-unit = Unité
    .hint = Écrit les nombres du haut dans une unité calculée à partir de l'axe du bas, point par point : 500 nm se trouve sous 20000 cm⁻¹. Les graduations du haut tombent sur des valeurs rondes de cette unité, donc elles ne sont pas régulièrement espacées. Le sens suit l'axe du bas ; l'axe du haut ne porte aucune courbe
plot-axes-top-unit-same = Comme le bas
plot-axes-top-unit-nm-to-wavenumber = nm → cm⁻¹
    .hint = Nombre d'onde = 10⁷ / longueur d'onde (nm en bas, cm⁻¹ en haut)
plot-axes-top-unit-nm-to-ev = nm → eV
    .hint = Énergie = 1239,84 / longueur d'onde (nm en bas, eV en haut)
plot-axes-top-unit-wavenumber-to-nm = cm⁻¹ → nm
    .hint = Longueur d'onde = 10⁷ / nombre d'onde (cm⁻¹ en bas, nm en haut)
plot-axes-top-unit-wavenumber-to-ev = cm⁻¹ → eV
    .hint = Énergie = nombre d'onde × 1,23984 × 10⁻⁴ (cm⁻¹ en bas, eV en haut)
plot-axes-top-unit-ev-to-nm = eV → nm
    .hint = Longueur d'onde = 1239,84 / énergie (eV en bas, nm en haut)
plot-axes-top-title = Titre de l'axe du haut
    .hint = Écrit au-dessus des nombres du haut. Vide par défaut : écrivez vous-même la grandeur et l'unité, par exemple Nombre d'onde / cm⁻¹
plot-axes-tick-direction = Sens des graduations
plot-axes-tick-out = Vers l'extérieur
plot-axes-tick-in = Vers l'intérieur
plot-axes-tick-both = Des deux côtés
plot-axes-show-mirror = Afficher l'axe miroir
    .hint = Même échelle que l'axe opposé. Seul celui du haut peut avoir un titre, avec une unité
plot-axes-color = Couleur de l'axe
    .hint = Trait, graduations et nombres de l'axe (sauf réglage dans Étiquettes) ; le quadrillage la reprend, estompée

# Onglet Séries

plot-series-empty = Ce graphique n'a aucune série. Glisser des colonnes d'un classeur dessus
plot-series-name =
    Nom
    .hint = Vide : reprend tel quel le nom de la colonne tracée
plot-series-plot-type = Type de tracé
plot-series-type-unknown = Type inconnu (d'une version plus récente)
plot-series-bins = Classes
plot-series-axis = Axe Y
    .hint = L'axe vertical contre lequel cette série est tracée. Droite la place dans un calque d'axe Y droit, créé au besoin.
    .disabled = Ce calque a son propre axe X : ses courbes ne peuvent pas changer d'axe Y
plot-series-axis-full = Ce tracé a déjà quatre calques superposés : supprimez-en un pour ajouter un axe Y droit
plot-axis-right-layer = Droite (calque { $n })
plot-series-y-error = Erreur Y
    .hint = La colonne d'incertitudes tracée en barres d'erreur verticales, quel que soit le type de tracé. Aucun : pas de barres d'erreur. Par défaut, la colonne Erreur Y à droite de la colonne Y.
plot-series-x-error = Erreur X
    .hint = La colonne d'incertitudes tracée en barres d'erreur horizontales, quel que soit le type de tracé. Aucun : pas de barres d'erreur. Par défaut, la colonne Erreur X à droite de la colonne Y.
plot-series-error-none = Aucun
plot-series-bar-width = Largeur (unités X)
plot-series-show = Afficher la série
plot-series-show-in-legend = Afficher dans la légende
plot-series-line-section = Trait
plot-series-line-color = Couleur
plot-series-line-style = Style de trait
plot-series-line-width = Épaisseur (pt)
plot-series-symbol-section = Symbole
plot-series-symbol-shape = Forme
plot-series-symbol-size = Taille (pt)
plot-series-symbol-every = Un symbole sur
    .hint = Ne dessiner un symbole que sur un point sur ce nombre, en commençant par le premier. 1 les dessine tous
plot-series-symbol-color = Couleur du symbole

# Fenêtre des séries et groupes (#177–#179)

curve-window-title = Propriétés des séries — { $name }
curve-group-name = Groupe { $number }
curve-group-section = Groupe
curve-section = Courbe
curve-group-curves-section = Toutes les courbes
curve-colors-section = Couleurs
curve-group-field = Groupe
curve-group-none = Aucun
curve-group-new = Nouveau groupe
curve-group-entry = { $group } ({ $count })
curve-group-leave =
    Quitter le groupe
    .hint = Détache cette série de son groupe ; elle garde son style actuel
    .disabled = Cette série n'est dans aucun groupe
curve-group-name-field =
    Nom
    .hint = Nom du groupe dans l'Object Manager et la liste des séries. Laisser vide pour le nom automatique.
curve-group-ungroup =
    Dissoudre le groupe
    .hint = Chaque série du groupe devient une série simple ; elle garde son style
curve-group-delete =
    Supprimer le groupe
    .hint = Retire du graphique le groupe et toutes ses séries
curve-gradient-saved = { $name } ({ $target })
curve-gradient-delete =
    Supprimer
    .hint = Supprime ce nuancier enregistré
    .disabled = Seul un nuancier enregistré peut être supprimé
curve-gradient-name-field =
    Nom
    .hint = Nom du nuancier
curve-gradient-save =
    Enregistrer
    .hint = Enregistre le nuancier personnalisé dans le projet ou pour l'utilisateur
    .disabled = Donnez d'abord un nom au nuancier
curve-gradient-field = Nuancier
curve-gradient-custom = Personnalisé
curve-gradient-stop = Couleur { $number }
curve-gradient-add-stop = Ajouter une couleur
curve-gradient-remove-stop = Retirer une couleur
curve-gradient-blue-red = Bleu vers Rouge
curve-gradient-black-red = Noir vers Rouge
curve-gradient-black-blue = Noir vers Bleu
curve-gradient-blue-yellow = Bleu vers Jaune
curve-gradient-green-red = Vert vers Rouge
curve-gradient-blue-white-red = Bleu vers Blanc vers Rouge
curve-gradient-viridis = Viridis
curve-gradient-plasma = Plasma

plot-type-scatter = Points
plot-type-line = Ligne
plot-type-line-symbol = Ligne + symboles
plot-type-bar = Barres
plot-type-histogram = Histogramme
plot-type-error-bars = Ligne + barres d'erreur
plot-type-unknown = Type inconnu

plot-line-style-none = Aucun
plot-line-style-solid = Continu
plot-line-style-dashed = Tirets
plot-line-style-dotted = Pointillés
plot-line-style-dash-dot = Tiret-point

plot-symbol-none = Aucun
plot-symbol-circle = Cercle
plot-symbol-square = Carré
plot-symbol-triangle = Triangle
plot-symbol-diamond = Losange
plot-symbol-plus = Plus (+)
plot-symbol-cross = Croix (×)

# Onglet Légende

plot-legend-show = Afficher la légende
plot-legend-position = Position
plot-legend-top-left = Haut gauche
plot-legend-top-right = Haut droite
plot-legend-bottom-left = Bas gauche
plot-legend-bottom-right = Bas droite
plot-legend-text-from = Texte issu de
    .hint = La ligne d'en-tête de la feuille qui donne le texte de chaque entrée de la légende. Un nom de série que vous avez saisi reste prioritaire.
legend-text-from-long-name = Nom long
legend-text-from-comments = Commentaires
legend-text-from-x-prime = x'
legend-text-from-units = Unités
legend-text-from-short-name = Nom court
legend-text-from-long-name-units = Nom long (Unités)
legend-text-from-long-name-comments = Nom long, Commentaires
legend-text-from-custom = Personnalisé…
legend-text-from-unknown = Nom long (réglage d'une version plus récente)
plot-legend-template = Modèle
    .hint = Texte Typst de chaque entrée de légende.
plot-legend-template-empty = Le modèle est vide : les entrées de légende n'ont pas de texte.
plot-legend-row-text = Série de ligne
plot-legend-row-number = Numéro de ligne
plot-legend-row-column-value = Valeur de la colonne…
plot-legend-row-column = Colonne
plot-legend-position-dragged = Déplacée
plot-legend-text-section = Texte
plot-legend-frame-section = Cadre
plot-legend-frame-show = Afficher le cadre
plot-legend-frame-color = Couleur du cadre
    .auto = Auto (couleur du texte)
plot-legend-frame-width = Épaisseur du cadre (pt)
plot-legend-background-auto = Auto (fond du calque)
plot-legend-layout-section = Disposition
plot-legend-columns = Colonnes
plot-legend-row-gap = Espace entre les lignes (pt)
plot-legend-column-gap = Espace entre les colonnes (pt)
plot-legend-swatch-length = Longueur de l'échantillon de trait (pt)

# Section Barre de couleurs de l'onglet Légende (#499, #510)

plot-color-bar-show =
    Afficher la barre de couleurs
    .hint = Colore les courbes des groupes de la barre selon leur valeur, et remplace leurs entrées dans la légende. Masquée, la barre rend aux courbes leurs couleurs et leurs entrées de légende.
plot-color-bar-groups-section = Groupes
plot-color-bar-breaks-section = Ruptures
plot-color-bar-break-between = { $left } | { $right }
plot-color-bar-group-on =
    Sur la barre de couleurs
    .hint = Colore les courbes de ce groupe selon leur valeur sur la barre de couleurs de la couche, et retire leurs entrées de la légende. Un groupe sans nuancier reçoit le premier nuancier prédéfini.
plot-color-bar-group-break = Étiquette de rupture
    .hint = Texte Typst écrit sous la barre, à droite de la valeur de la rupture entre ce groupe et le suivant sur la barre. Laisser vide pour aucune. Conservé avec ce groupe.
plot-color-bar-no-series-groups = Cette couche n'a aucun groupe de séries. Groupez d'abord ses courbes, dans la fenêtre Séries.
plot-color-bar-chain =
    Enchaîner les segments
    .hint = Chaque segment commence où le précédent finit : des groupes de 0 à 57 et de 0 à 25 sont tracés de 0 à 57 et de 57 à 82. Les couleurs ne changent pas.
plot-color-bar-value-section = Valeur
plot-color-bar-value-from = Valeur depuis
    .hint = La ligne d'en-tête de la feuille qui donne la valeur de chaque courbe. Une valeur avec une unité ou du texte (« 57 min ») n'a pas de valeur.
plot-color-bar-row-none = Aucune valeur
plot-color-bar-scale = Échelle
plot-color-bar-scale-linear = Linéaire
plot-color-bar-scale-log = Log
    .hint = Une valeur nulle ou négative n'a pas de couleur sur une échelle log.
plot-color-bar-no-value =
    { $count ->
        [one] { $count } courbe n'a pas de valeur
       *[other] { $count } courbes n'ont pas de valeur
    }
plot-color-bar-look-section = Aspect
plot-color-bar-position = Position
plot-color-bar-position-dragged = Déplacée
plot-color-bar-position-below = Sous le cadre
plot-color-bar-position-right = À droite du cadre
plot-color-bar-orientation = Orientation
    .disabled = Sous le cadre, la barre est horizontale ; à droite du cadre, verticale
plot-color-bar-orientation-horizontal = Horizontale
plot-color-bar-orientation-vertical = Verticale
plot-color-bar-ticks = Graduations
plot-color-bar-ticks-breaks = Extrémités et ruptures
plot-color-bar-ticks-auto = Automatiques
plot-color-bar-title = Titre
    .hint = Texte Typst écrit sous la barre. Laisser vide pour aucun.
plot-color-bar-unknown = Par défaut (réglage d'une version plus récente)
disabled-color-bar-off = Activez d'abord « Afficher la barre de couleurs »
disabled-color-bar-group-off = Cochez d'abord le groupe : seul un groupe de la barre a une plage
curve-color-overrides-gradient = Remplace le nuancier du groupe
curve-color-by-bar = La couleur vient de la barre de couleurs de cette couche. Retirez le groupe de la barre pour la régler ici (Propriétés du graphique, Légende, Barre de couleurs).

# Onglet Thème

plot-theme-light = Clair
plot-theme-dark = Sombre
plot-theme-article = Article
plot-theme-presentation = Diapositives
plot-theme-presentation-dark = Diapositives sombres
plot-theme-work = Travail

# Mémo de la syntaxe Typst, sous chaque champ de titre

plot-variables-memo-header = Variables
plot-variables-col = Pareil, lu dans la colonne A de la feuille
plot-variables-note = Les titres d'axe lisent la colonne X ou Y de la première série, les autres textes sa colonne Y ; une entrée de légende lit sa propre série.
plot-math-memo-header = Syntaxe mathématique
plot-math-greek = Lettres grecques λ, Δ
plot-math-subscript = Indice
plot-math-superscript = Exposant
plot-math-full = Maths à plusieurs termes
plot-math-upright = Texte droit en mode mathématique
plot-math-format = Mise en forme du texte
plot-math-escape = Le caractère lui-même
plot-math-footer = Le texte entre $ … $ est en mode mathématique, le reste est du texte simple. C'est la syntaxe de Typst ; référence complète : { $url }

# Texte sur le graphique (éditeur en place) et vue du graphique

plot-text-size = Taille de police (pt)
plot-text-rotation = Rotation (°)
plot-text-align =
    Alignement
    .hint = Aligne le texte dans sa boîte (fixez la largeur avec les poignées)
plot-text-align-left = Gauche
plot-text-align-center = Centré
plot-text-align-right = Droite
plot-text-ok =
    OK
    .hint = Applique le texte (Entrée)
plot-text-placeholder = Texte, $maths$
menu-layout-page-mode = Mode mise en page
    .hint = Modifie la taille de la figure ainsi que la position et la taille de chaque graphique, avec des règles, une grille et des poignées (Échap quitte)
layout-mode-placement = Mode de grille :
    .hint = Régulier : les graphiques sont rangés en colonnes et en lignes qui partagent leurs tailles. Libre : chaque graphique a sa position et sa taille. Cliquer pour basculer (une étape d'annulation à part)
layout-mode-placement-regular = Régulier
layout-mode-placement-free = Libre
layout-mode-snap = Aimantation
    .hint = Aimante ce qu'on déplace à la grille (G). Maintenir Maj pendant le déplacement pour s'en passer
layout-mode-step =
    .hint = Pas de la grille. Large : 5 mm, 10 pt ou 1/4 po. Fin : 1 mm, 1 pt ou 1/16 po. Cliquer pour basculer
    .disabled = Le pas de la grille compte quand l'aimantation est active : activer l'aimantation pour le choisir
layout-mode-step-coarse = Large
layout-mode-step-fine = Fin
layout-mode-layer = Graphique {{ $n }}
layout-mode-left = X
    .disabled = La grille place les graphiques : passer le mode de grille en libre pour les déplacer
layout-mode-top = Y
    .disabled = La grille place les graphiques : passer le mode de grille en libre pour les déplacer
layout-mode-width = L
    .disabled = Il faut un voisin dans la ligne pour échanger de la largeur
layout-mode-height = H
    .disabled = Il faut un voisin dans la colonne pour échanger de la hauteur
layout-mode-plot-area = Zone de tracé {{ $width }} × {{ $height }} {{ $unit }}
layout-mode-same-size = Même taille
layout-mode-distribute = Répartir
layout-mode-arrange-regular = La grille place les graphiques : passer le mode de grille en libre pour les disposer
plot-layer-badge = { $n }
    .hint = Fait du calque { $n } la cible des ajouts à ce graphique

# Export

export-dialog-title = Exporter le graphique
export-format = Format
export-include-data = Inclure les données
    .hint = Le graphique et les classeurs qu’il lit voyagent avec le fichier : qui reçoit le fichier peut les ouvrir. Un PNG avec données d’une ancienne version s’ouvre encore
export-data-svg-only = Seul un SVG porte les données
disabled-export-include-data = Seul un SVG porte les données
export-choose-file = Exporter…
    .hint = Choisit où écrire le fichier

## Classeur, gestionnaire de projet, notes, couleurs, console (#45)

# Gestionnaire de projet
project-manager-title = Gestionnaire de projet
project-manager-open = Ouvrir
    .hint = Ouvre les fenêtres sélectionnées, ou les amène au premier plan si elles sont déjà ouvertes
project-manager-close = Fermer
    .hint = Ferme les fenêtres sélectionnées, comme la croix de leur barre de titre
project-folder-empty = (vide)

# Classeur : en-tête de colonne empilé (gouttière de gauche)
column-x-prime = x'
status-x-prime-invalid = x' doit être un nombre fini
column-long-name = Nom long
column-units = Unités
column-comments = Commentaires
workbook-header-formula = F(x)=
# Aide de la case F(x)= (#404) : les fonctions qu'une formule de colonne peut appeler
formula-help-title = Fonctions de formule
formula-help-icon = Fonctions de formule
    .hint = Ouvre la liste des fonctions utilisables dans une formule
formula-help-column-function = Fonction
formula-help-column-example = Exemple
formula-help-column-meaning = Ce qu'elle fait
formula-help-note = Les noms ne distinguent pas majuscules et minuscules. Une colonne s'écrit par sa lettre.
formula-help-family-operators = Opérateurs
formula-help-op-arithmetic = Additionner, soustraire, multiplier, diviser
formula-help-op-power = Puissance
formula-help-op-comparison = Comparaison : 1 si vrai, 0 si faux
formula-help-reference = Colonne d'une autre feuille, lue ligne par ligne comme une colonne de la feuille (Sheet3!B - 1) ou par les fonctions de colonne (at, max, min, mean, sum, std, integral). Autre classeur : [Book2]Sheet5!B. Un nom avec une espace se met entre apostrophes : 'Blanc 2'!B. Une feuille transposée Sheet1ᵀ peut s'écrire Sheet1T
formula-help-family-powers = Puissances et logarithmes
formula-help-family-trigonometry = Trigonométrie
formula-help-family-error = Fonction d'erreur
formula-help-family-rounding = Signe et arrondis
formula-help-family-choice = Choix et comparaison
formula-help-family-column = Valeurs d'une colonne
formula-help-family-constants = Constantes
formula-help-exp = e puissance x
formula-help-ln = Logarithme népérien
formula-help-log = Logarithme décimal
formula-help-log2 = Logarithme en base 2
formula-help-logx = Logarithme de x en base b
formula-help-sqrt = Racine carrée
formula-help-root = Racine n-ième de x
formula-help-pow = x puissance y
formula-help-abs = Valeur absolue
formula-help-sign = Signe : -1, 0 ou 1
formula-help-floor = Plus grand entier non supérieur à x
formula-help-ceil = Plus petit entier non inférieur à x
formula-help-round = x arrondi à n décimales, moitié loin de zéro (round(1.005, 2) vaut 1,01)
formula-help-mod = Reste de la division de x par y, du signe de y (mod(-1e-20, 3) vaut 3)
formula-help-sin = Sinus, x en radians
formula-help-cos = Cosinus, x en radians
formula-help-tan = Tangente, x en radians
formula-help-asin = Arc sinus, en radians
formula-help-acos = Arc cosinus, en radians
formula-help-atan = Arc tangente, en radians
formula-help-atan2 = Angle du point (x, y), en radians
formula-help-sinh = Sinus hyperbolique
formula-help-cosh = Cosinus hyperbolique
formula-help-tanh = Tangente hyperbolique
formula-help-erf = Fonction d'erreur
formula-help-erfc = Fonction d'erreur complémentaire
formula-help-min = Le plus petit de x et y
formula-help-max = Le plus grand de x et y
formula-help-if = a si la condition c est vraie, sinon b
formula-help-pi = Le nombre π
formula-help-at = Valeur de la colonne B pour X = x, par interpolation linéaire entre les deux points voisins. Vide hors des X. x peut être une colonne ; at(B, x, D) lit les X dans la colonne D.
formula-help-max-column = Plus grande valeur de la colonne B. Ajouter deux valeurs de X pour ne garder que les points entre elles : max(B, x1, x2). Une borne 1/0 signifie « jusqu'au bout ».
formula-help-min-column = Plus petite valeur de la colonne B. Ajouter deux valeurs de X pour ne garder que les points entre elles : min(B, x1, x2). Une borne 1/0 signifie « jusqu'au bout ».
formula-help-mean = Moyenne de la colonne B. Ajouter deux valeurs de X pour ne garder que les points entre elles : mean(B, x1, x2). Une borne 1/0 signifie « jusqu'au bout ».
formula-help-sum = Somme de la colonne B. Ajouter deux valeurs de X pour ne garder que les points entre elles : sum(B, x1, x2). Une borne 1/0 signifie « jusqu'au bout ».
formula-help-std = Écart-type d'échantillon (divisé par n − 1) de la colonne B, qui demande deux valeurs. Ajouter deux valeurs de X pour ne garder que les points entre elles : std(B, x1, x2). Une borne 1/0 signifie « jusqu'au bout ».
formula-help-integral = Aire sous la colonne B par la méthode des trapèzes, même résultat que l'outil Intégration sans ligne de base. Ajouter deux valeurs de X pour intégrer entre elles : integral(B, x1, x2). Une borne 1/0 signifie « jusqu'au bout ».
common-metadata = Métadonnées
workbook-metadata-hide = Masquer la ligne Métadonnées
common-results = Résultats
workbook-results-hide = Masquer la ligne Résultats
column-results-summary = { $name } +{ $others }
    .hint = Affiche les résultats de cette colonne
column-results-title = Résultats
column-results-title-named = Résultats de { $name }
column-results-none = Cette colonne ne porte aucun résultat
workbook-metadata-summary =
    { $count ->
        [one] { $count } clé
       *[other] { $count } clés
    }
    .hint = Affiche les métadonnées du fichier
workbook-metadata-use-as-x-prime = Utiliser comme x'
    .hint = Écrit cette valeur dans la ligne x' de la colonne
workbook-metadata-title = Note
workbook-metadata-title-named = Note — { $name }
workbook-metadata-copy = Copier
    .hint = Copie les métadonnées sous forme de texte
workbook-metadata-none = Aucune métadonnée
workbook-original-column-names = Noms des colonnes
workbook-note-label = Note
column-show-metadata = Afficher les métadonnées
    .hint = Ouvre la fenêtre Note de cette colonne : ses métadonnées et votre note
    .disabled = Sélectionnez une seule colonne pour afficher ses métadonnées

# Classeur : menu de colonne (type, rôle, tracé)
column-role = Rôle
workbook-role-x = X
workbook-role-y = Y
workbook-role-x2 = X2
workbook-role-y2 = Y2
workbook-role-x3 = X3
workbook-role-y3 = Y3
workbook-role-x4 = X4
workbook-role-y4 = Y4
workbook-role-z = Z
column-role-x-error = Erreur X
column-role-y-error = Erreur Y
workbook-role-label = Étiquette
workbook-role-none = Aucun
workbook-plot-menu = Tracer
workbook-send-to-graph = Envoyer vers { $graph }
    .hint = Ajoute les colonnes sélectionnées à un graphique ouvert
workbook-send-to-graph-menu = Envoyer vers un graphique
    .hint = Ajoute les colonnes sélectionnées à un graphique ouvert

# Classeur : grille, onglets de feuilles, états vides
workbook-column-add = Ajouter une colonne
workbook-grid-no-columns = Aucune colonne dans cette feuille. Clic droit ici, puis Ajouter une colonne
grid-entry-row-marker = *
grid-entry-row-hint = Saisir ici pour ajouter une ligne
workbook-no-worksheets = Ce classeur n'a aucune feuille. Utiliser Ajouter une feuille dans les onglets
workbook-worksheet-add = Ajouter une feuille
action-rename-sheet = Renommer
    .hint = Modifier le nom de la feuille
action-duplicate-sheet = Dupliquer
    .hint = Ajouter une copie de cette feuille, colonnes comprises
action-reset-sheet-column-widths = Réinitialiser les largeurs
    .hint = Remet toutes les colonnes de cette feuille à la largeur par défaut
    .disabled = Les colonnes sont déjà à la largeur par défaut
action-delete-sheet = Supprimer
    .hint = Retire cette feuille et ses colonnes ; Annuler les rétablit
    .disabled = Un classeur garde au moins une feuille
sheet-copy-name = { $name } copie { $number }
sheet-invalid = { $id } n'est pas une feuille de ce projet
sheet-rename-empty = Le nom d'une feuille ne peut pas être vide ; « { $name } » conservé
sheet-rename-taken = Une feuille nommée « { $name } » existe déjà dans ce classeur ; « { $old } » conservé
sheet-delete-last = Un classeur garde au moins une feuille
sheet-delete-used = Feuille supprimée ; elle était tracée par { $graphs }. Annuler la rétablit
note-deleted = Cette note a été supprimée

# Console de script
script-title = Script Python
script-run = Exécuter
script-stop = Arrêter
script-running = Exécution…
script-not-run = Pas encore exécuté. Écrire un script, puis cliquer sur Exécuter
script-stdout = Sortie standard
script-stderr = Sortie d'erreur
script-traceback = Trace d'appels
script-no-output = (aucune sortie)

# Sélecteur de couleur
color-none = Aucune couleur (transparent)
color-none-swatch = Aucune couleur (transparent, sans fond dans les exports)
color-custom = Couleur personnalisée
    .hint = Choisit n'importe quelle couleur et son opacité, et l'enregistre
color-shades-dark = Nuances plus foncées
color-shades-light = Nuances plus claires
color-section-text = Couleurs de texte
color-section-light-backgrounds = Aucune couleur (par défaut) et fonds clairs
color-section-dark-backgrounds = Fonds sombres (le texte auto est blanc)
color-saved-project = Enregistrées dans le projet
color-saved-user = Mes couleurs (tous les projets)
color-saved-remove-hint = Clic droit pour retirer
color-save = Enregistrer la couleur
    .hint = Ajoute la couleur actuelle aux couleurs enregistrées
color-target-project = Dans le projet
color-target-user = Dans mes couleurs
color-shape-square = Carré
color-shape-wheel = Roue
color-opacity = Opacité (%)
color-rgb = RVB
color-hsl = TSL
color-hex = Hexa
    .hint = #RRGGBB, ou #RRGGBBAA avec l'opacité
color-channel-red = R
color-channel-green = V
color-channel-blue = B
color-channel-hue = T (°)
color-channel-saturation = S (%)
color-channel-lightness = L (%)
color-palette-stokesforge = StokesForge (par défaut)
color-palette-tableau = Tableau 10
color-palette-okabe-ito = Okabe-Ito (adaptée au daltonisme)
color-palette-brewer-set1 = ColorBrewer Set1
color-palette-brewer-dark2 = ColorBrewer Dark2
color-palette-brewer-paired = ColorBrewer Paired
color-palette-viridis = Viridis (dégradé)
color-palette-plasma = Plasma (dégradé)
color-palette-grayscale = Niveaux de gris (dégradé)

## Toolbars (#60)

toolbar-file = Fichier
    .hint = Affiche ou masque la barre Fichier
status-toolbars-not-saved = Impossible d'enregistrer la disposition des barres d'outils : { $detail }

toolbar-tools = Outils
    .hint = Affiche ou masque la barre d'outils de la fenêtre active
    .disabled = Mettez d'abord une fenêtre de graphique au premier plan
tool-pointer = Pointeur
    .hint = Glisser pour déplacer et redimensionner textes et objets ; Ctrl + glisser ou clic milieu + glisser pour déplacer la vue ; Ctrl + molette pour zoomer
tool-zoom = Zoom
    .hint = Tracer un rectangle pour zoomer dessus ; Ctrl + glisser ou clic milieu + glisser pour déplacer la vue
tool-text = Texte
    .hint = Cliquer dans la zone de tracé pour ajouter un texte
tool-rectangle = Rectangle
    .hint = Glisser dans la zone de tracé pour tracer un rectangle
tool-ellipse = Ellipse
    .hint = Glisser dans la zone de tracé pour tracer une ellipse
tool-line = Ligne
    .hint = Glisser dans la zone de tracé pour tracer une ligne
tool-arrow = Flèche
    .hint = Glisser dans la zone de tracé pour tracer une flèche ; la pointe est là où l'on relâche
toolbar-plot-selection = Tracer la sélection
    .hint = Trace les colonnes sélectionnées dans un nouveau graphique
    .disabled = Sélectionnez d'abord des colonnes dans la feuille
toolbar-text = Format du texte
    .hint = Affiche ou masque la barre de format du texte du graphique actif
toolbar-edit = Édition
    .hint = Affiche ou masque la barre d'édition
format-object-disabled = Sélectionnez un objet du graphique pour le mettre en forme
format-object-line-color = Couleur du trait
    .hint = Règle la couleur du trait de l'objet sélectionné
format-object-fill-color = Couleur de remplissage
    .hint = Règle le remplissage du rectangle ou de l'ellipse sélectionné{NB}; l'opacité se règle dans le sélecteur de couleur
format-object-no-fill = Aucun remplissage
format-object-line-width = Épaisseur du trait (pt)
    .hint = Règle l'épaisseur, en points, du trait de l'objet sélectionné
format-disabled = Sélectionnez un texte du graphique, ou modifiez-en un, pour le mettre en forme. Les titres et la légende n'acceptent que la police et la taille
format-bold = Gras
    .hint = Entoure le texte sélectionné de balises de gras ; un second appui les retire
format-italic = Italique
    .hint = Entoure le texte sélectionné de balises d'italique ; un second appui les retire
format-subscript = Indice
    .hint = Abaisse le texte sélectionné
format-superscript = Exposant
    .hint = Élève le texte sélectionné
format-math = Maths
    .hint = Écrit le texte sélectionné en mode mathématique
format-font = Police
    .hint = Règle la police de toute la zone de texte, maths comprises. Une police du système change la figure sur un ordinateur qui ne l'a pas
format-font-default = Police du graphe
format-font-embedded = Fournies avec StokesForge
format-font-system = Installées sur cet ordinateur
font-list-no-match = Aucun nom de police ne contient « { $text } ». Effacez le texte pour voir toutes les polices.
format-size = Taille
    .hint = Règle la taille, en points, du texte sélectionné
format-color = Couleur du texte

action-object-manager = Gestionnaire d'objets
    .hint = Afficher ou masquer les objets du graphique actif.
object-manager-no-graph = Aucun graphique actif. Cliquer un graphique pour voir ses objets
object-manager-visibility = Afficher ou masquer ce contenu. Les séries masquées sont exclues de la légende et des bornes automatiques des axes.
object-manager-layer = Calque { $index }
object-manager-group = Séries
object-manager-axes = Axes
object-manager-show-axes = Afficher les axes
    .hint = Liste les axes de chaque calque dans le gestionnaire d'objets. Ne modifie pas leur visibilité sur le graphique. Non listés par défaut.

object-manager-show-titles = Afficher les titres et la légende
    .hint = Liste le titre du graphique et, sous chaque calque, ses titres, sa légende et sa barre de couleurs dans le gestionnaire d'objets. Ne modifie pas leur visibilité sur le graphique. Listés par défaut.

object-manager-show-objects = Afficher les objets
    .hint = Liste les objets libres de chaque calque (textes libres, formes) dans le gestionnaire d'objets. Ne modifie pas leur visibilité sur le graphique. Listés par défaut.

menu-selected-content = Sélection
    .disabled = Sélectionnez d'abord une courbe, un texte ou un objet
action-rename-series = Renommer
action-rename-group = Renommer
action-group-series =
    Grouper
    .hint = Réunit les séries sélectionnées en un groupe de séries
action-ungroup-series =
    Dissoudre le groupe
    .hint = Chaque série de ce groupe devient une série simple ; elle garde son style
action-select-group-series =
    Sélectionner les membres
    .hint = Sélectionne le groupe et affiche les poignées de toutes ses séries
action-move-series-up = Déplacer vers le haut
action-move-series-down = Déplacer vers le bas
action-show-content = Afficher
action-hide-content = Masquer
action-hide-legend = Masquer la légende
action-show-in-legend = Afficher dans la légende
    .hint = Liste la courbe dans la légende ; décochée, la courbe reste sur le graphique
    .color-bar = La barre de couleurs de ce calque remplace la ligne de cette courbe dans la légende
action-delete-content = Supprimer
object-properties-title = Propriétés de l'objet
object-coordinate = { $coordinate }
history-plot-visibility = Modifier la visibilité
history-plot-rename-series = Renommer la série
history-plot-reorder-series = Réordonner les séries
history-plot-remove-series = Supprimer la série
history-plot-remove-text = Supprimer le texte
history-plot-remove-object = Supprimer l'objet
history-plot-reorder-object = Réordonner les objets
history-plot-rename-group = Renommer le groupe
history-plot-dissolve-group = Dissoudre le groupe
history-plot-group-series = Grouper les séries
history-plot-remove-group = Supprimer le groupe
history-plot-reorder-group = Réordonner le groupe
history-plot-closed-frame = Modifier le cadre fermé
history-plot-add-cell = Ajouter un calque à côté
history-plot-remove-cell = Supprimer le calque
history-plot-resize-cell = Redimensionner la zone de tracé
history-plot-bring-layer-to-front = Mettre le calque au premier plan
history-plot-send-layer-to-back = Mettre le calque à l'arrière-plan
history-plot-layer-background = Modifier le fond du calque
history-plot-move-layer = Déplacer le calque
history-plot-resize-layer = Redimensionner le calque
history-plot-resize-figure = Redimensionner la figure
history-plot-align-layers = Aligner les calques
history-plot-match-layer-size = Uniformiser la taille des calques
history-plot-distribute-layers = Répartir les calques
history-plot-layer-placement = Changer le placement des calques
history-plot-legend-text = Changer le texte de la légende
history-plot-color-bar = Changer la barre de couleurs
history-plot-fit-page = Ajuster la page à la disposition
history-plot-fit-layout = Ajuster la disposition à la page
history-plot-widen-ranges = Élargir les plages des axes
history-plot-update-base = Mettre à jour la base

# Panneaux fixes et fenêtres détachées (#100)
panel-expand = Déployer le panneau
panel-collapse = Replier le panneau
panel-detach = Détacher dans une fenêtre séparée
    .disabled = Indisponible pendant le choix d'une colonne
panel-reattach = Rattacher à la fenêtre principale
    .disabled = Indisponible pendant le choix d'une colonne
window-header-show-workbook = Afficher le contenu du classeur
window-header-hide-workbook = Masquer le contenu du classeur
window-header-show-graph = Afficher le contenu du graphe
window-header-hide-graph = Masquer le contenu du graphe
window-header-close = Fermer la fenêtre
window-header-detach = Détacher dans une fenêtre séparée
    .disabled = Indisponible pendant le choix d'une colonne
window-header-reattach = Réattacher à la fenêtre principale
    .disabled = Indisponible pendant le choix d'une colonne
window-header-maximize = Maximiser la fenêtre

history-macro-paste-objects = Coller des objets
history-macro-duplicate-objects = Dupliquer des objets
history-macro-delete-objects = Supprimer des objets
history-macro-move-objects = Déplacer des objets

object-rename-empty = Le nom est vide, le nom précédent a été conservé
object-clipboard-invalid = Le presse-papiers ne contient aucun objet StokesForge valide
error-move-into-itself = Un dossier ne peut pas être déplacé dans lui-même ni dans un de ses sous-dossiers. Choisissez une autre destination
error-move-name-taken = Rien n'a été déplacé : « { $name } » existe déjà dans le dossier de destination. Renommez l'un des deux d'abord
object-delete-used = Supprimé ; données utilisées par { $graphs }. Annuler les rétablit

action-rename-project-object = Renommer
action-duplicate-project-object = Dupliquer
action-delete-project-object = Supprimer

history-macro-rename-objects = Renommer des objets

object-clipboard-use-manager = Sélectionner un dossier ou un objet dans le gestionnaire de projet pour coller ces objets

action-show-graph-data = Afficher les données

## Copie du graphe vers une autre application (#149)

error-clipboard-empty = Il n'y a rien à copier
error-clipboard-unsupported = Cet affichage ne peut pas recevoir un graphique copié ({ $display })
error-clipboard-backend = Impossible de copier le graphique : { $detail }

# Réglages de vue de l'Object Manager (#139).
object-manager-default-expansion = Déplier par défaut
    .hint = Définit seulement l'état initial des nouveaux groupes ; les groupes déjà dépliés ou repliés gardent leur état
object-manager-expand-layers = Calques
object-manager-expand-plots = Groupes de tracés
object-manager-titles = Titres et légende
object-manager-graph-title = Titre du graphique
object-manager-layer-title = Titre du calque
object-manager-objects = Objets
object-manager-reset = Réinitialiser les réglages
    .hint = Rétablit les réglages par défaut du gestionnaire d'objets sans changer le repli courant des groupes

project-manager-selection-needed = Sélectionnez d'abord au moins un objet

history-add-calculation = Ajouter un calcul : { $kind }
history-edit-calculation = Modifier le calcul : { $kind }
history-delete-calculation = Supprimer le calcul : { $kind }
history-detach-calculation = Détacher le calcul : { $kind }
history-delete-calculation-any = Supprimer le calcul
history-detach-calculation-any = Détacher le calcul
analysis-kind-baseline = Correction
analysis-kind-correct = Référence
analysis-kind-integrate = Intégration
analysis-kind-fit = Ajustement
analysis-kind-peaks = Décomposition en pics
analysis-kind-reconvolution = Reconvolution
analysis-kind-direct-deconvolution = Déconvolution directe
error-model-calculated-column-read-only = Cette colonne est produite par un calcul. La détacher du calcul pour modifier ses valeurs
error-model-transpose-no-x-prime = La colonne { $letter } ({ $name }) n'a pas de x'. Lui en donner un pour transposer une ligne
error-model-transpose-value-not-found = { $value } est introuvable dans la colonne { $letter } ({ $name })
error-model-transpose-no-x-column = La colonne { $letter } ({ $name }) n'a pas de colonne X où trouver { $value }
error-model-transpose-no-x-value = { $source } ne donne aucune valeur de X à suivre : une colonne Y n'a pas de colonne X, ou ces lignes n'y contiennent pas de nombre
error-model-transpose-value-duplicated = { $value } est sur plusieurs lignes de la colonne { $letter } ({ $name })
error-model-transpose-x-disagrees = À la ligne { $row }, la colonne { $letter } ({ $name }) contient { $value } et la colonne { $other_letter } ({ $other_name }) contient { $other_value }
error-model-transpose-source-reads-it = La colonne { $letter } de { $source } calcule depuis { $sheet }. Retirer cette formule pour suivre
error-model-calculation-reads-following-sheet = { $sheet } suit { $source } : { $source } ne peut donc rien calculer depuis elle. Décocher d'abord Recalculer automatiquement sur { $sheet }
error-model-transpose-not-numeric = La colonne { $letter } ({ $name }) contient du texte, la ligne ne peut donc pas être transposée

## Analysis — names of the columns an operation produces (#181)
analysis-output-baseline-corrected = { $name } ({ $column }-corr.)
analysis-output-corrected = { $name } (corrigé)
analysis-output-baseline = Ligne de base de { $column }
analysis-output-cumulative = Intégrale cumulée de { $column }
analysis-output-normalized = Intégrale normalisée de { $column }
analysis-output-fit = { $name } (ajusté)
analysis-output-residuals = { $name } (résid.)
analysis-output-peak = Pic { $index } de { $column }
analysis-output-background = Fond de { $column }
analysis-output-peaks-sum = Somme des pics de { $column }
analysis-output-component = Exponentielle { $index } de { $column }
analysis-output-reference = Référence { $index } de { $column }
analysis-output-deconvolved = { $name } (déconvolué)

## Analysis — errors of a calculation (#181)
error-analysis-not-enough-points = Seulement { $found } points utilisables, au moins { $needed } sont nécessaires. Vérifiez la plage et les données
error-analysis-duplicate-x = Deux points ont la même valeur de X. Supprimez ou moyennez d'abord les doublons
error-analysis-bad-expression = L'expression du modèle est invalide : { $detail }
error-analysis-no-free-parameter = Tous les paramètres sont fixés. Libérez au moins un paramètre
error-analysis-empty-bounds = Les bornes de { $name } sont inversées (le minimum { $min } dépasse le maximum { $max }). Corrigez les bornes
error-analysis-non-finite-model = Le modèle ne donne aucune valeur valide avec les valeurs de départ. Changez les valeurs de départ
error-analysis-model-not-evaluable = Le modèle n'est pas évaluable autour des valeurs actuelles : sa pente n'est pas un nombre. Vérifiez l'expression, les bornes et les valeurs de départ
error-analysis-singular-system = Les données ne déterminent pas les paramètres. Fixez un paramètre ou élargissez la plage
error-analysis-not-converged = L'ajustement n'a pas convergé après { $iterations } itérations. Changez les valeurs de départ ou le modèle
error-analysis-not-enough-anchors = La ligne de base demande au moins { $needed } points d'ancrage, { $found } posés
error-analysis-zones-too-small = Les zones de fond contiennent { $found } points, { $needed } sont nécessaires pour le degré { $degree }. Élargissez les zones ou baissez le degré
error-analysis-duplicate-anchor = Deux points d'ancrage ont la même valeur de X. Déplacez l'un d'eux
error-analysis-spline-out-of-range = La spline ne peut pas être calculée : les écarts entre points d'ancrage sont trop inégaux. Déplacez ou supprimez un point d'ancrage
error-analysis-empty-reference = La colonne de référence n'a aucune valeur utilisable. Choisissez une autre colonne
error-analysis-empty-response = La réponse instrumentale n'a aucun signal utilisable. Choisissez une autre colonne
error-analysis-empty-range = La plage ne contient aucun point. Élargissez-la
error-analysis-invalid-parameter = La valeur de { $name } est invalide
error-analysis-length-mismatch = Une série et sa colonne X n'ont pas le même nombre de lignes
error-analysis-custom-model-y-too-large = Valeurs de Y trop grandes pour un modèle libre. Divisez d'abord Y
error-analysis-baseline-out-of-range = La pente ou l'ordonnée à l'origine de la ligne de base dépasse la plage des nombres. Rapprochez les deux points des données ou changez d'abord l'échelle de X ou Y
error-analysis-model-x-out-of-range = Valeurs de X trop grandes ou trop petites pour ce modèle. Changez d'abord l'échelle de X
error-analysis-fitted-value-out-of-range = Une valeur ajustée sort de la plage des nombres. Changez d'abord l'échelle de X ou de Y
error-analysis-output-unwritable = Une colonne de résultat n'accepte plus le résultat. Supprimez cette colonne ou détachez le calcul
error-analysis-no-peak = Aucun pic à ajuster. Posez un pic sur l'aperçu ou baissez la proéminence minimale
error-analysis-bad-sigma = La colonne d'erreurs contient une valeur manquante, nulle ou négative. Corrigez-la ou désactivez la pondération
error-analysis-bad-signal = Ce signal ne peut pas être déconvolué : sa moyenne n'est pas positive ou ses pas en X sont trop irréguliers. Vérifiez les données
error-analysis-bad-components = Le nombre de composantes doit être compris entre 1 et 4
error-analysis-bad-degree = Le degré doit être compris entre 1 et 9
error-analysis-bad-iterations = Le nombre d'itérations doit être compris entre 1 et 5000
error-analysis-bad-noise = Le rapport de bruit doit être un nombre positif
error-analysis-bad-max-peaks = Le nombre maximal de pics est 100
error-analysis-expr-empty = L'expression est vide
error-analysis-expr-unexpected-char = Caractère inattendu « { $symbol } » en position { $position }
error-analysis-expr-unexpected-end = L'expression se termine trop tôt (position { $position })
error-analysis-expr-unexpected-token = Symbole inattendu en position { $position }
error-analysis-expr-unbalanced = Parenthèses non appariées (position { $position })
error-analysis-expr-bad-number = Nombre mal formé en position { $position }
error-analysis-expr-too-deep = Expression trop imbriquée (position { $position })
error-analysis-expr-unknown-function = Fonction inconnue { $name } en position { $position }
error-analysis-expr-wrong-arguments = { $name } prend { $expected } argument(s), { $found } donné(s) (position { $position })

## Analysis — status messages and what is missing (#181)
status-analysis-no-series = Sélectionnez au moins une colonne Y à analyser
status-analysis-gone = Ce calcul n'existe plus
status-analysis-recalculated = Calculs recalculés
analysis-title = { $kind } de { $column }
analysis-issue-no-series = Sélectionnez au moins une colonne Y
analysis-issue-needs-reference = Choisissez une colonne de référence
analysis-issue-needs-response = Choisissez la colonne de la réponse instrumentale
analysis-issue-needs-points =
    { $needed ->
        [one] Placez au moins { $needed } point ({ $have } placé)
       *[other] Placez au moins { $needed } points ({ $have } placés)
    }
analysis-issue-needs-zone = Tracez au moins une zone de fond
analysis-issue-no-parameter = Le modèle n'a aucun paramètre
analysis-issue-bad-model = Le modèle est invalide : { $detail }
analysis-issue-missing-column = Une colonne de ce calcul n'existe plus

## Analysis — menu (#181)
menu-analysis = Analyse
analysis-block-type = Type d'analyse
action-analysis-open-data-manipulation = Manipulation de données…
    .hint = Ouvre la fenêtre Manipulation de données : corrections de ligne de base, mathématiques ou par une référence, qui peuvent remplacer les données originales
action-analysis-open-fitting = Ajustement…
    .hint = Ouvre la fenêtre Ajustement : ajuste un modèle aux données
action-analysis-open-peaks = Pics et déconvolution…
    .hint = Ouvre la fenêtre Pics et déconvolution : décomposition en pics, reconvolution et déconvolution directe
action-analysis-open-integrate = Intégrer…
    .hint = Ouvre la fenêtre Intégrer : aires sur des plages et intégrale cumulée
analysis-category-data-manipulation = Manipulation de données
analysis-category-fitting = Ajustement
analysis-category-peaks = Pics et déconvolution
analysis-category-integrate = Intégrer
analysis-needs-y = Sélectionnez d'abord au moins une colonne Y
analysis-baseline-linear = Droite…
    .hint = Soustrait ou divise par une droite passant par deux points
analysis-baseline-polynomial = Polynôme…
    .hint = Ajuste un polynôme sur des zones de fond, puis le soustrait ou divise
analysis-baseline-anchors = Points d'ancrage…
    .hint = Soustrait ou divise par une courbe passant par les points d'ancrage posés
action-analysis-correct = Correction par référence…
    .hint = Divise, multiplie ou soustrait une colonne de référence, interpolée sur les données
action-analysis-integrate = Intégrer…
    .hint = Calcule des aires sur une ou plusieurs plages, et l'intégrale cumulée
analysis-fit-linear = Linéaire…
    .hint = Ajuste une droite
analysis-fit-polynomial = Polynôme…
    .hint = Ajuste un polynôme
analysis-fit-exponential = Exponentielle…
    .hint = Ajuste une exponentielle décroissante
analysis-fit-exponential-offset = Exponentielle avec palier…
    .hint = Ajuste une exponentielle décroissante qui se stabilise sur un palier constant
analysis-fit-exponential2 = Deux exponentielles…
    .hint = Ajuste la somme de deux exponentielles décroissantes et d'un palier constant
analysis-fit-logarithm = Logarithme…
    .hint = Ajuste un logarithme
analysis-fit-power = Puissance…
    .hint = Ajuste une loi de puissance
analysis-fit-gaussian = Gaussienne…
    .hint = Ajuste un pic gaussien
analysis-fit-lorentzian = Lorentzienne…
    .hint = Ajuste un pic lorentzien
analysis-fit-custom = Modèle libre…
    .hint = Ajuste une expression de modèle que vous écrivez, avec ses propres paramètres
action-analysis-peaks = Décomposer en pics…
    .hint = Ajuste plusieurs pics à la fois, trouvés automatiquement ou posés à la main
action-analysis-reconvolution = Reconvolution…
    .hint = Ajuste des exponentielles convoluées avec la réponse instrumentale
action-analysis-direct = Déconvolution directe…
    .hint = Retrouve le signal avant la réponse instrumentale, sans modèle
action-analysis-recalculate-stale = Recalculer les calculs périmés
    .hint = Recalcule chaque calcul dont les données ont changé
    .disabled = Tout est à jour

## Analyse — analyses récentes (#249)
analysis-recent-entry = { $rank } { $label }…
analysis-recent-hint = Ouvre la fenêtre avec les mêmes réglages. Ctrl+clic la lance sur la sélection courante
analysis-recent-hint-replace = Ouvre la fenêtre avec les mêmes réglages. Ctrl+clic remplace les données originales de la sélection courante ; Ctrl+Z l'annule
analysis-recent-baseline-constant = Ligne de base constante
analysis-recent-baseline-linear = Ligne de base droite
analysis-recent-baseline-polynomial = Ligne de base polynomiale
analysis-recent-baseline-anchors = Ligne de base par points d'ancrage
analysis-recent-correct = Correction par référence
analysis-recent-integrate = Intégrer
analysis-recent-fit = Ajustement { $model }
analysis-recent-peaks = Décomposer en pics
analysis-recent-reconvolution = Reconvolution
analysis-recent-direct = Déconvolution directe
analysis-recent-subtract = Soustraire
analysis-recent-divide = Diviser
analysis-recent-multiply = Multiplier
analysis-recent-degree = degré { $degree }, { $op }
analysis-recent-degree-only = degré { $degree }
analysis-recent-detail = { $name } ({ $detail })
status-analysis-replaced = Données originales remplacées par { $label } · Ctrl+Z pour annuler
action-calculation-edit = Modifier le calcul…
    .hint = Rouvre le calcul qui a produit cette colonne
action-calculation-recalculate = Recalculer
    .hint = Rafraîchit les colonnes de sortie depuis les données actuelles
    .disabled = Ce calcul est à jour
action-calculation-detach = Détacher du calcul
    .hint = Garde les colonnes comme colonnes ordinaires et retire le calcul
action-calculation-delete = Supprimer le calcul…
    .hint = Supprime le calcul, avec ou sans ses colonnes

## Analysis — names of calculated values (#181)
analysis-value-area = Aire { $index }
analysis-value-area-from = Aire { $index } : de
analysis-value-area-to = Aire { $index } : à
analysis-value-area-total = Aire totale
analysis-value-out-of-reference = Points hors de la référence
analysis-value-points = Points utilisés
analysis-value-r-squared = R²
analysis-value-reduced-chi2 = χ² réduit
analysis-value-dof = Degrés de liberté
analysis-value-tau-amplitude = τ (pondéré par l'amplitude)
analysis-value-tau-intensity = τ (pondéré par l'intensité)
analysis-value-noise-ratio = Rapport de bruit
analysis-value-baseline-points = Points de la ligne de base
analysis-value-baseline-slope = Pente de la ligne de base
analysis-value-baseline-intercept = Ordonnée à l'origine de la ligne de base
analysis-value-peak-height = Pic { $index } : hauteur
analysis-value-peak-center = Pic { $index } : centre
analysis-value-peak-fwhm = Pic { $index } : largeur à mi-hauteur
analysis-value-peak-fwhm-gauss = Pic { $index } : largeur gaussienne
analysis-value-peak-fwhm-lorentz = Pic { $index } : largeur lorentzienne
analysis-value-peak-area = Pic { $index } : aire
analysis-value-peak-area-percent = Pic { $index } : aire (%)
analysis-value-background-y0 = Fond : décalage
analysis-value-background-slope = Fond : pente

## Analysis — preview (#181)
analysis-preview-residuals = Résidus
analysis-preview-average = Moyenne sur { $count } points

## Analysis — window (#181)
analysis-window-new = Nouvelle analyse : { $kind }
analysis-window-edit = Modifier le calcul : { $kind }
analysis-apply-create = Créer
    .hint = Lance le calcul et écrit ses colonnes
analysis-apply-update = Mettre à jour
    .hint = Applique les nouveaux réglages et réécrit les colonnes
analysis-block-input = Entrée
analysis-block-output = Sortie
analysis-series-previous = Série précédente
analysis-series-next = Série suivante
analysis-series-position = Série { $current } sur { $total }
analysis-field-reference = Colonne de référence
analysis-field-response = Réponse instrumentale
analysis-field-no-candidate = Aucune autre colonne Y dans ce classeur
analysis-pick-refused-not-found = Aucune colonne de ce nom dans le projet
analysis-pick-refused-not-column = Ce n'est pas une colonne
analysis-pick-refused-not-y = Seule une colonne Y convient, pas une colonne X ni un autre rôle
analysis-pick-refused-text = Cette colonne contient du texte, pas des nombres
analysis-pick-refused-empty = Cette colonne est vide
analysis-pick-refused-series = Cette colonne fait partie des séries analysées
analysis-pick-refused-own-output = Cette colonne est un résultat de ce calcul : elle se lirait elle-même
analysis-pick-refused-analysis-data = Cette colonne est une copie conservée des données d'analyse
analysis-field-path-hint = Saisir un chemin de colonne, par exemple [Book2]Sheet1!B
analysis-pick-button = Choisir dans un classeur
    .hint = Masque cette fenêtre pour que vous cliquiez sur une colonne de n'importe quel classeur
analysis-pick-prompt-reference = Colonne de référence : sélectionnez une colonne dans un classeur
analysis-pick-prompt-response = Réponse instrumentale : sélectionnez une colonne dans un classeur
analysis-pick-selected = Sélection : { $name }
analysis-pick-use = Utiliser cette colonne
    .disabled = Sélectionnez d'abord une colonne
analysis-pick-escape = Échap pour annuler
analysis-field-auto = auto
analysis-field-to = à
analysis-field-range = Plage
analysis-field-remove = Retirer
analysis-field-clear-range = Effacer la plage (utiliser toutes les données)
analysis-field-add-range = Ajouter une plage
    .hint = Ajoute une plage à saisir ; vous pouvez aussi glisser sur l'aperçu avec l'outil Zone
analysis-baseline-shape-line = Droite passant par deux points
analysis-baseline-shape-zones = Polynôme sur des zones de fond
analysis-baseline-shape-anchors = Courbe passant par des points d'ancrage
analysis-baseline-hint-line = Cliquez deux points sur l'aperçu
analysis-baseline-hint-anchors = Cliquez des points d'ancrage sur l'aperçu ; le clic droit en retire un. Maintenez Maj pour aimanter sur la courbe
analysis-baseline-hint-zones = Glissez sur l'aperçu pour marquer les zones où il n'y a que du fond
analysis-baseline-segments = Segments
analysis-baseline-spline = Spline
analysis-baseline-degree = Degré
analysis-baseline-subtract = Soustraire
analysis-baseline-divide = Diviser
analysis-correct-hint = La référence est interpolée sur les X des données ; les points hors de la référence restent vides
analysis-correct-divide = Diviser
analysis-correct-multiply = Multiplier
analysis-correct-subtract = Soustraire
analysis-integrate-hint = Sans plage, toute la courbe est intégrée. Glissez sur l'aperçu pour ajouter des plages
analysis-integrate-zero = Aire jusqu'à zéro
analysis-integrate-line = Aire au-dessus de la droite entre les bornes
analysis-model-linear = Linéaire
analysis-model-polynomial = Polynôme
analysis-model-exponential = Exponentielle
analysis-model-exponential-offset = Exponentielle avec palier
analysis-model-exponential2 = Deux exponentielles
analysis-model-logarithm = Logarithme
analysis-model-power = Puissance
analysis-model-gaussian = Gaussienne
analysis-model-lorentzian = Lorentzienne
analysis-model-custom = Modèle libre
analysis-fit-auto = Auto
    .hint = Remplit les valeurs de départ par une estimation d'après les données montrées
analysis-fit-model = Modèle
analysis-fit-degree = Degré
analysis-fit-custom-hint = Écrivez y en fonction de x ; tout autre nom devient un paramètre
analysis-fit-weighted = Pondérer par la colonne d'erreur
    .hint = Utilise la colonne d'erreur de chaque série comme écart-type de ses points
analysis-param-initial = Départ
analysis-param-fixed = Fixé
analysis-param-min = Min
analysis-param-max = Max
analysis-param-shared = Partagé
    .hint = Un paramètre partagé a une seule valeur pour toutes les séries (ajustement global)
analysis-peaks-shape = Forme des pics
analysis-peaks-voigt = Voigt
analysis-peaks-background = Fond
analysis-peaks-bg-none = Aucun
analysis-peaks-bg-constant = Constant
analysis-peaks-bg-linear = Linéaire
analysis-peaks-link-widths = Même largeur pour tous les pics
analysis-peaks-center-window = Garder les positions à ±
    .hint = Le centre de chaque pic reste à cette distance de la position posée ou détectée
analysis-peaks-hint = Cliquez sur l'aperçu pour placer les pics vous-même ; sans aucun, ils sont détectés
analysis-peaks-seed = Pic { $index } en
analysis-peaks-prominence = Proéminence minimale (%)
    .hint = Part de l'étendue des données dont un pic doit ressortir pour être détecté
analysis-peaks-max = Nombre maximal de pics
analysis-reconv-hint = Ajuste une somme d'exponentielles convoluées avec la réponse instrumentale
analysis-reconv-components = Exponentielles
analysis-reconv-shift = Décalage de la réponse
analysis-reconv-fit-shift = Ajuster le décalage
analysis-reconv-background = Fond
analysis-reconv-bg-none = Aucun
analysis-reconv-bg-before-rise = Avant la montée
analysis-reconv-bg-fitted = Ajusté
analysis-reconv-rise-limit = Montée à
    .hint = Là où le signal commence à monter. Laissez vide pour la trouver à partir de la réponse : en remontant depuis son pic, le point où elle quitte son plancher de 1 % de sa hauteur, déplacé du décalage. Le fond est la moyenne du signal avant ce point.
analysis-reconv-subtract-floor = Soustraire le plancher de la réponse
    .hint = Retire le niveau constant sous la réponse instrumentale (coups d'obscurité, lumière parasite) avant de la normaliser : la moyenne de ses points avant sa propre montée. Les valeurs qui passent sous 0 sont gardées, sauf en Richardson-Lucy. Sans cela, ce niveau est lu comme une décroissance lente.
analysis-reconv-response-rise-limit = Montée de la réponse à
    .hint = Là où la réponse commence à monter, dans son propre X. Laissez vide pour la trouver : en remontant depuis son pic, le point où elle quitte son plancher de 1 % de sa hauteur. Le plancher est la moyenne de la réponse avant ce point.
analysis-reconv-bkg-locked = Le choix du fond fixe cette valeur. Choisissez Ajusté pour la modifier.
analysis-direct-hint = Retrouve le signal avant la réponse instrumentale, sans modèle
analysis-direct-richardson-lucy = Richardson-Lucy
analysis-direct-wiener = Wiener
analysis-direct-iterations = Itérations
analysis-direct-noise = Rapport de bruit
analysis-output-to-graph = Ajouter au graphique
    .hint = Trace les nouvelles colonnes sur le graphique qui montre cette courbe, dans la même étape d'annulation
analysis-output-auto = Recalculer automatiquement
    .hint = Recalcule dès que les données sources changent ; sinon les colonnes sont marquées comme périmées
analysis-output-low-r2 = Avertir quand R² est faible
    .hint = Ouvre une boîte de dialogue après un calcul quand le R² d'un ajustement est très faible
analysis-r2-low-hint = R² faible : le modèle décrit peut-être mal les données
analysis-output-heavy = Un gros lot : recalculer à chaque modification peut être lent
analysis-tool-points = Point
    .hint = Cliquez pour poser un point ; Maj aimante sur la courbe, Maj + molette règle la moyenne
analysis-tool-zone = Zone
    .hint = Glissez pour marquer une zone ou une plage
analysis-preview-navigation = Ctrl + molette zoome, Ctrl + glisser déplace la vue, double-clic réinitialise
analysis-warning-step-not-uniform = Le pas de X n'est pas constant : le résultat peut être imprécis
analysis-warning-irf-step = La réponse a un autre pas de X que les données
analysis-warning-negative-clipped = { $count } points négatifs ont été ramenés à zéro
analysis-warning-not-converged = L'ajustement n'a pas convergé : le modèle n'atteint pas les données, vérifier les valeurs de départ
analysis-warning-undetermined = { $count } paramètre(s) ne sont pas déterminés par les données : aucune incertitude n'est donnée
analysis-warning-irf-truncated = La réponse est coupée au-dessus de 1 % de son pic : la queue manquante est prise pour nulle, les durées de vie peuvent être biaisées
analysis-warning-bridged-reference-gap = { $count } point(s) ont été interpolés à travers une cellule vide de la colonne de référence
analysis-warning-division-by-zero = { $count } division(s) par zéro ont été laissées vides
analysis-warning-signal-rescaled = Valeurs de Y très grandes : calcul fait à une autre échelle, résultat exact
analysis-warning-reduced-chi2-too-large = χ² réduit trop grand pour être enregistré : case laissée vide
analysis-warning-no-response-point-before-rise = Aucun point de la réponse avant sa montée : aucun plancher n'a été soustrait
analysis-warning-no-point-before-rise = Aucun point du signal avant la montée de la réponse : le fond vaut 0
analysis-warning-shifted-x = Le polynôme contraint a été ajusté sur des X loin de 0 : la précision peut être faible. Soustrayez d'abord la moyenne de X
stale-series-hint = Pas à jour : son calcul doit être refait
stale-export-title = Données pas à jour
stale-export-message = Ce graphique montre { $count } calcul(s) pas à jour.
stale-export-anyway = Exporter quand même
    .hint = Exporte le graphique tel qu'il s'affiche, courbes grisées et marqueur d'avertissement
stale-export-without-warning = Exporter sans avertissement
    .hint = Exporte le graphique avec ses couleurs normales, sans marqueur
stale-export-recalculate = Recalculer puis exporter
    .hint = Remet d'abord les calculs à jour, puis exporte
analysis-calculating = Calcul en cours…
analysis-skipped-rows = { $count } lignes sans X, Y ou erreur valide ont été ignorées
analysis-delete-title = Supprimer le calcul
analysis-delete-confirm = Supprimer le calcul « { $name } » ?
analysis-delete-columns = Ses colonnes peuvent rester comme colonnes ordinaires ({ $count } actuellement).
analysis-delete-accept = Supprimer
    .hint = Supprime le calcul ; ses colonnes restent comme colonnes ordinaires
analysis-delete-with-columns = Supprimer avec les colonnes
    .hint = Supprime le calcul et les colonnes qu'il a écrites
analysis-field-x = X
analysis-field-y = Y
analysis-fit-custom-example = a*exp(-x/b)+c

## Results pane (#181)
results-title = Résultats ({ $count })
results-expand = Afficher les résultats
results-collapse = Masquer les résultats
results-scope-sheet = Cette feuille
results-scope-book = Classeur
results-empty = Aucun résultat ici. Lancer un calcul depuis le menu Analyse
results-no-values = Ce calcul ne contient pas encore de valeurs. Utiliser Recalculer pour les remplir.
results-stale-suffix = { $title } (pas à jour)
results-replace-hint = La correction écrase les données originales.
results-row = { $kind } · { $place }

## Analysis — out-of-date columns (#181)
analysis-stale-manual = Pas à jour : les données sources ont changé. Recalculez pour mettre cette colonne à jour
analysis-stale-input-missing = Pas à jour : une colonne source a été supprimée. Modifiez le calcul ou détachez cette colonne
analysis-stale-failed = Pas à jour : le dernier recalcul a échoué ({ $detail })

## Erreurs du système de fichiers (#216)

error-io-not-found = Fichier ou dossier introuvable
error-io-permission-denied = Accès refusé
error-io-already-exists = Il existe déjà
error-io-storage-full = Le disque est plein
error-io-read-only = L'emplacement est en lecture seule
error-io-invalid-data = Le contenu est invalide
error-io-invalid-input = Emplacement ou nom invalide
error-io-interrupted = L'opération a été interrompue
error-io-unexpected-eof = Le fichier se termine de façon inattendue
error-io-is-directory = C'est un dossier, pas un fichier
error-io-not-directory = C'est un fichier, pas un dossier
error-io-timed-out = L'opération a expiré
error-io-other = { $detail }

## Messages de la barre d'état (#216)

error-window-geometry = Impossible de mettre à jour la position de la fenêtre : { $cause }
error-column-width = Impossible d'enregistrer la largeur de la colonne : { $cause }
error-plot-settings-cancel = Impossible d'annuler les propriétés du graphe : { $cause }
error-plot-settings-undo-group = Les modifications des propriétés du graphe ne pourront pas être annulées en une fois : { $cause }
error-preferences-not-saved = Impossible d'enregistrer les préférences : { $cause }
error-folder-not-utf8 = Ce dossier ne peut pas servir de dossier par défaut : son nom n'est pas du texte valide. Choisir un autre dossier
error-folder-open = Impossible d'ouvrir le dossier : { $cause }
error-colors-session-only = Les couleurs enregistrées ne seront gardées que pour cette session : { $cause }
error-script-vanished = Le moteur de script s'est arrêté. Relancer le script
error-save-script-running = Attendre la fin du script avant d'enregistrer
error-drop-plot-settings-open = Valider ou annuler les propriétés du graphe avant de déposer des fichiers
error-import-running = Un import est déjà en cours
status-import-progress = Import en cours… { $done } sur { $total } { $total ->
    [one] fichier
   *[other] fichiers
    }
error-import-start = Impossible de lancer l'import : { $cause }
error-import-stopped = L'import s'est arrêté avant la fin
error-import-nothing-to-reopen = Il n'y a aucun import à rouvrir
status-import-reopened-undone = Dernier import annulé. Régler ses paramètres, puis le relancer
status-import-reopened-kept = Régler les paramètres du dernier import, puis le relancer. L'import précédent reste en place
status-template-exported = Modèle exporté dans { $path }
error-template-export = Impossible d'exporter le modèle : { $cause }
status-template-imported = Modèle « { $name } » importé
error-template-import-not-saved = Modèle importé mais non enregistré : { $cause }
error-template-name-required = Donner un nom au modèle pour l'enregistrer
error-template-save = Impossible d'enregistrer le modèle : { $cause }
status-template-saved = Modèle « { $name } » enregistré
status-template-deleted = Modèle « { $name } » supprimé
error-import-choose-file-first = Choisir un fichier avant de détecter l'en-tête
error-export-unknown-format = Format d'export inconnu pour { $path }. Choisir .svg, .pdf ou .png
status-graph-exported = Graphique exporté dans { $path }
status-graph-exported-data = Graphique et ses données exportés vers { $path }
status-graph-exported-without-data = Graphique exporté vers { $path } sans ses données : { $cause }
error-sheet-gone = Cette feuille n'est plus dans le projet
error-sheet-no-workbook = Cette feuille n'est dans aucun classeur
error-column-gone = Cette colonne n'est plus dans le projet
error-workbook-no-folder = Ce classeur n'est dans aucun dossier
error-graph-gone = Ce graphique n'est plus dans le projet
error-layers-full = Ce graphique a déjà quatre calques superposés
error-layer-gone = Ce calque n'est plus dans le graphique
error-layer-grid-full = La grille de calques de ce graphique est pleine
error-last-layer = Un graphique garde au moins un calque
error-clear-group = Impossible d'effacer la sélection
error-paste-group = Impossible de coller
error-columns-group = Impossible de modifier les colonnes
error-create-group = Impossible de créer les objets
error-import-group = Impossible d'importer les fichiers
error-group-close = Impossible de terminer l'opération en une seule étape d'annulation : { $cause }
error-theme-undo-group = Le thème n'a pas pu être appliqué en une seule étape d'annulation : { $cause }
error-paste-no-cell = Sélectionner une cellule où coller
status-paste-absolute-empty = Rien à coller en absolu : copier d'abord depuis la grille
status-import-done = { $imported ->
    [one] { $imported } fichier importé
   *[other] { $imported } fichiers importés
} sur { $total }
error-import-partial = { $imported ->
    [one] { $imported } fichier importé
   *[other] { $imported } fichiers importés
} sur { $total } : { $failures }
error-import-close-group = l'entrée d'historique de l'import n'a pas pu être fermée
error-import-create-book = { $name } : le classeur n'a pas pu être créé
error-import-create-sheet = { $name } : la feuille n'a pas pu être créée
error-plot-no-y = Aucune colonne Y sélectionnée. Sélectionner une colonne Y à tracer
error-add-no-y = Aucune colonne Y sélectionnée. Sélectionner une colonne Y à ajouter
error-script-running = Un script est déjà en cours d'exécution
error-script-no-python = Les paquets Python n'ont pas pu être installés. Le journal donne le détail : { $log }
status-script-preparing = Préparation de Python…
status-script-running = Exécution du script…
error-script-start = Impossible de démarrer le script : { $cause }
status-script-interrupted = Script interrompu
status-script-exception = Le script a échoué. Voir la console
status-script-done = Script terminé
status-script-interrupt-requested = Interruption demandée
status-script-none-running = Aucun script en cours
error-import-not-open = La fenêtre d'import est fermée
error-template-import-read = Impossible de lire le modèle { $path } : { $cause }
error-template-import-invalid = Le modèle { $path } n'est pas valide : { $detail }
status-import-origin-done = Import terminé : { $sheets ->
    [one] { $sheets } feuille
   *[other] { $sheets } feuilles
} dans { $books ->
    [one] { $books } classeur
   *[other] { $books } classeurs
    }
status-import-origin-partial = { $books ->
    [one] { $books } classeur importé
   *[other] { $books } classeurs importés
} ; une partie du fichier n'a pas pu être lue
status-import-origin-left-wizard = { $count ->
    [one] Le fichier Origin a été déplacé
   *[other] { $count } fichiers Origin ont été déplacés
} de la fenêtre d'import vers la fenêtre « Importer depuis Origin »
status-import-origin-after-window = { $count ->
    [one] Le fichier Origin s'ouvrira
   *[other] Les { $count } fichiers Origin s'ouvriront
} après la fenêtre Import
status-origin-drop-refused = Seuls les fichiers Origin peuvent être ajoutés ici. Les autres fichiers déposés n'ont pas été importés
origin-import-title = Importer depuis Origin
origin-import-summary = À créer : { $sheets ->
    [one] { $sheets } feuille
   *[other] { $sheets } feuilles
} dans { $books ->
    [one] { $books } classeur
   *[other] { $books } classeurs
    }
origin-import-partial = Une partie de ce fichier n'a pas pu être lue : certains classeurs gardent leurs données mais perdent noms longs, unités et rôles X/Y, et certains graphiques peuvent manquer
origin-import-own-x = Ces feuilles gardent un X propre, ses valeurs diffèrent du premier X : { $names }
status-import-own-x = Ces fichiers gardent un X propre, ses valeurs diffèrent du premier X : { $names }
status-import-folder-gone = Le dossier choisi pour l'import n'existe plus : les classeurs ont été créés à la racine du projet
import-folder-root = Projet
origin-import-accept =
    Importer
    .hint = Crée les classeurs et les feuilles que demandent les colonnes cochées (Entrée)
origin-import-check-all =
    Tout cocher
    .hint = Coche toutes les colonnes de toutes les feuilles et tous les graphiques
origin-import-check-none =
    Ne rien cocher
    .hint = Décoche toutes les colonnes de toutes les feuilles et tous les graphiques
origin-import-reads-unchecked = { $column } lit { $inputs }, non coché
origin-import-reads-warning = { $count ->
    [one] { $count } formule lit une colonne non cochée et gardera les valeurs : { $names }
   *[other] { $count } formules lisent des colonnes non cochées et garderont les valeurs : { $names }
}
origin-import-reads-names-more = { $names } et { $more } de plus
status-import-origin-formulas = { $done } ; { $set ->
    [one] { $set } formule posée
   *[other] { $set } formules posées
}, { $kept ->
    [one] { $kept } gardée en valeurs
   *[other] { $kept } gardées en valeurs
}
origin-formulas-title = Formules aux valeurs différentes
origin-formulas-intro = Ces formules donnent d'autres valeurs que celles d'Origin. Cochez les colonnes qui doivent prendre la formule. Les autres gardent les valeurs d'Origin
origin-formulas-row = { $book } · { $sheet } · { $column } = { $formula }
origin-formulas-example = ligne { $row } : Origin { $origin }, formule { $formula }
origin-formulas-empty = vide
origin-formulas-accept =
    Importer
    .hint = Importe en posant les formules cochées (Entrée)
origin-formulas-check-all =
    Tout cocher
    .hint = Coche toutes les formules
origin-formulas-check-none =
    Ne rien cocher
    .hint = Décoche toutes les formules
origin-import-book-hint = Coche ou décoche toutes les colonnes de ce classeur
origin-import-sheet-size = { $columns ->
    [one] { $columns } colonne
   *[other] { $columns } colonnes
}, { $rows ->
    [one] { $rows } ligne
   *[other] { $rows } lignes
}
status-import-dropped = { $count ->
    [one] { $count } fichier importé avec le modèle « { $models } »
   *[other] { $count } fichiers importés avec le modèle « { $models } »
    }

# Champs : valeur ramenée à une borne fixe (#219).
field-clamped-min = Ramené au minimum, { $limit }
field-clamped-max = Ramené au maximum, { $limit }
field-refused-number = Saisissez un nombre
field-refused-domain-positive = Sur un axe log, saisissez un nombre supérieur à 0
field-refused-domain-nonzero = Sur un axe inverse, saisissez un nombre différent de 0
field-refused-domain-fraction = Sur cet axe, saisissez un nombre entre 0 et 1, bornes exclues
field-refused-domain-fraction-scaled = Sur cet axe, saisissez un nombre entre 0 et { $top }, bornes exclues
field-refused-above-zero = Saisissez un nombre supérieur à 0
field-refused-out-of-range = Saisissez un nombre entre { $min } et { $max }
field-refused-offset-pole = Saisissez un nombre différent de { $pole }
field-refused-range-pole = La plage traverse 0 : gardez les deux bornes du même côté
field-refused-range-offset-pole = La plage traverse { $pole } : gardez les deux bornes du même côté
field-refused-integer = Saisissez un nombre entier
field-refused-use-auto = Tapez Auto pour suivre les données
field-refused-name-empty = Le nom ne peut pas être vide
field-refused-name-taken = Ce nom est déjà utilisé

# Champ numérique : bulle du ▼ (#220).
number-presets = Valeurs courantes

## Raisons de grisage (#226) : un élément grisé dit pourquoi et quoi faire

disabled-object-gone = Cet élément n'existe plus
disabled-reset-parts = Aucune partie n'a sa propre couleur, police ou taille
disabled-move-first = Déjà en premier
disabled-move-last = Déjà en dernier
disabled-visibility-empty = Rien à afficher ou masquer
disabled-axis-blocked = Un calque au-dessus dessine déjà cet axe
disabled-axis-on-overlay = Indisponible sur un calque superposé
disabled-axis-own-scale-off = Cochez Échelle propre pour donner à ce calque sa propre échelle
disabled-reference-line-off-scale = Cette valeur n'est pas sur l'échelle de l'axe
disabled-symbol-every-no-shape = Choisissez d'abord une forme : sans forme, aucun symbole n'est dessiné
disabled-axis-side-base-x = L'axe X du calque { $layer } est tracé ici. L'axe X de ce calque est dans l'onglet { $tab }
disabled-axis-side-base-y = L'axe Y du calque { $layer } est tracé ici. L'axe Y de ce calque est dans l'onglet { $tab }
disabled-axis-side-mirror = Le calque { $layer } affiche son axe miroir ici. Décochez Afficher l'axe miroir dans son onglet { $tab } pour libérer ce côté
disabled-axis-side-overlay-x = Le calque { $layer } trace son axe X ici. Décochez Afficher l'axe dans son onglet { $tab } pour libérer ce côté
disabled-axis-side-overlay-y = Le calque { $layer } trace son axe Y ici. Décochez Afficher l'axe dans son onglet { $tab } pour libérer ce côté
disabled-text-not-moved = Ce texte n'a pas été déplacé
disabled-no-graph-data = Ce graphique n'a aucune donnée à montrer
disabled-nothing-to-undo = Rien à annuler
disabled-copy-last-format = Au moins un format doit être offert
disabled-office-module-no-office = LibreOffice est introuvable sur cet ordinateur
disabled-office-module-busy = Attendez la fin de la tâche en cours
disabled-nothing-to-redo = Rien à rétablir
disabled-new-project-busy = Terminez ou annulez d'abord le script, l'import ou la modification en cours
disabled-origin-import-nothing-ticked = Cochez d'abord au moins une colonne
disabled-origin-sheet-empty = Cette feuille n'a aucune colonne à importer
disabled-import-folder-name-empty = Saisissez d'abord un nom pour le nouveau dossier
disabled-import-folder-name-taken = Le dossier choisi contient déjà un élément portant ce nom
disabled-no-last-import = Aucun import terminé à rouvrir
disabled-needs-sheet = Mettez d'abord une feuille de classeur au premier plan
disabled-no-window = Aucune fenêtre à agrandir
disabled-add-file-first = Ajoutez d'abord un fichier
disabled-no-readable-file = Aucun de ces fichiers ne peut être lu
disabled-import-no-active-book = Mettez d'abord un classeur au premier plan
disabled-script-running = Attendez la fin du script
disabled-script-not-running = Aucun script en cours
disabled-color-invalid = Saisissez d'abord une couleur valide
disabled-gradient-min-colors = Un dégradé a besoin d'au moins deux couleurs
disabled-mirror-off = Cochez d'abord Afficher l'axe miroir dans l'onglet Axe
disabled-ticks-off = Affichez d'abord les graduations
disabled-legend-frame-off = Affichez d'abord le cadre
disabled-minor-ticks-off = Affichez d'abord les sous-graduations
disabled-tick-labels-off = Affichez d'abord les étiquettes de graduation
disabled-label-factor-scale = Les étiquettes de cette échelle sont des puissances ou des probits
disabled-label-notation-scale = Les étiquettes de cette échelle sont des puissances de e ou des probits
disabled-label-digits-notation = Choisir d'abord la notation scientifique ou ingénieur
disabled-top-title-no-unit = Choisissez d'abord une unité : le titre n'est écrit qu'avec une unité
disabled-top-unit-scale = Demande un axe du bas Linéaire ou Log10
disabled-analysis-issues = Corrigez d'abord le problème signalé dans le formulaire

## Aide › Raccourcis clavier (#231, S-K5). Les listes sont générées du registre
## des touches (`keys.rs` ; la table `HELP` est dans `app/shortcuts.rs`).

menu-help = Aide
action-keyboard-shortcuts = Raccourcis clavier…
    .hint = Liste les touches et les gestes de l'application
keyboard-shortcuts-title = Raccourcis clavier
keyboard-shortcuts-scope = Dans une fenêtre détachée, seuls Annuler, Rétablir et Enregistrer fonctionnent. Les autres raccourcis agissent dans la fenêtre principale.
action-about = À propos de StokesForge
    .hint = Affiche la version, la licence et la page du projet
about-title = À propos de StokesForge
about-version = Version { $version }
about-license = Licence : { $license }
about-repository = Page du projet
action-copy-version = Copier
    .hint = Copie la version et le système, à citer dans un rapport de bogue
status-version-copied = Version copiée
action-preferences = Préférences…
    .hint = Règle l'application, pas le projet
preferences-title = Préférences
preferences-general = Général
preferences-export = Export
preferences-display = Affichage
preferences-display-interface = Interface
preferences-display-object-manager = Gestionnaire d'objets
preferences-display-new = Nouveaux
preferences-display-graphs = Graphiques
preferences-graphs-auto-range = Plage automatique des axes
preferences-graphs-auto-range-note = Espace laissé autour des données quand un axe est automatique, en % de l'étendue des données. Un nouveau graphique écrit ses plages une fois avec ces valeurs ; les graphiques existants gardent les leurs. Les axes logarithmiques ne sont pas concernés.
preferences-graphs-margin-left = Gauche (%)
    .hint = Espace au bord gauche de la zone de tracé, en % de l'étendue des données. Un nouveau graphique écrit ses plages une fois. Par défaut 0.
preferences-graphs-margin-right = Droite (%)
    .hint = Espace au bord droit de la zone de tracé, en % de l'étendue des données. Un nouveau graphique écrit ses plages une fois. Par défaut 0.
preferences-graphs-margin-bottom = Bas (%)
    .hint = Espace au bord bas de la zone de tracé, en % de l'étendue des données, même sur un axe inversé. Un nouveau graphique écrit ses plages une fois. Par défaut 1.
preferences-graphs-margin-top = Haut (%)
    .hint = Espace au bord haut de la zone de tracé, en % de l'étendue des données, même sur un axe inversé. Un nouveau graphique écrit ses plages une fois. Par défaut 5.
preferences-show-help-icons = Afficher les icônes d'aide
    .hint = Affiche les icônes « ? » des formules : l'aide de syntaxe des formules et l'aide de F(x)=. Décochée, les deux sont masquées, quelle que soit leur propre case.
disabled-help-icons-off = Cochez d'abord Afficher les icônes d'aide
preferences-show-formula-help = Afficher l'aide de syntaxe des formules
    .hint = Affiche l'icône « ? » à côté des champs de texte qui acceptent une formule (titres, étiquettes, unités). Masquée, les champs gardent leur propre rappel.
preferences-show-column-formula-help = Afficher l'aide de F(x)=
    .hint = Affiche l'icône « ? », qui liste les fonctions, pendant la saisie de la case F(x)= d'une colonne.
preferences-om-listed = Listés dans le panneau
preferences-new-graphs = Nouveaux graphiques
preferences-new-graphs-note = Point de départ des graphiques que vous créez. Chaque graphique garde ensuite son propre réglage, dans ses Propriétés du graphique ; les graphiques existants ne changent pas.
preferences-new-graph-decimal-comma = Virgule décimale sur les graduations
    .hint = Les nouveaux graphiques écrivent 1,5 au lieu de 1.5 sur tous les axes, à l'écran et dans les exports. Les graphiques existants et ceux créés par des scripts gardent leur réglage.
preferences-new-graph-legend-text = Texte de légende issu de
    .hint = La ligne d'en-tête que les nouveaux graphiques lisent pour les entrées de leur légende, ou, avec Personnalisé, votre propre modèle. Chaque graphique garde ensuite son réglage, dans Propriétés du graphique > Légende. Les graphiques existants et ceux créés par des scripts ne changent pas.
preferences-new-graph-theme = Thème par défaut
    .hint = Le thème avec lequel démarrent les nouveaux graphiques : toutes les parties sauf les textes et les plages d'axes. Les graphiques existants et ceux créés par des scripts ne changent pas. Le même réglage que Utiliser pour les nouveaux graphiques dans Propriétés du graphique > Thème
preferences-export-graph = Exporter le graphique
preferences-export-graph-note = Réglable aussi depuis Graphique › Exporter. Copier le graphique utilise la même résolution PNG.
preferences-png-scale-option = ×{ $scale }
preferences-folders = Dossiers
preferences-folders-config = Dossier de configuration
preferences-folders-config-note = Là où StokesForge garde vos réglages, vos couleurs enregistrées et vos modèles d'import. Vos projets n'y sont pas rangés.
preferences-folders-location = Emplacement
preferences-folders-open = Ouvrir le dossier
    .hint = Ouvre le dossier de configuration dans le gestionnaire de fichiers, et le crée s'il n'existe pas encore
preferences-folders-files = Fichiers
preferences-folders-file-preferences = Préférences
preferences-folders-file-colors = Couleurs enregistrées
preferences-folders-file-templates = Modèles d'import
preferences-folders-file-recent = Fichiers importés récemment
preferences-folders-file-demo = Projet de démonstration
preferences-folders-empty = Aucun fichier pour l'instant
preferences-folders-recovery = Copies de secours
preferences-folders-recovery-note = Rangées hors du dossier de configuration.
preferences-folders-unavailable = Indisponible
preferences-folders-default = Dossiers par défaut
preferences-folders-default-note = Une fenêtre de choix de fichier s'ouvre dans le dossier réglé ici la première fois que vous l'utilisez pendant une session, puis dans le dernier dossier utilisé. Laisser un champ vide pour toujours reprendre le dernier dossier utilisé.
preferences-folders-projects = Ouvrir et enregistrer
preferences-folders-import = Importer des fichiers
preferences-folders-export = Exporter des graphiques
preferences-folders-browse = Parcourir…
    .hint = Choisit le dossier dans une fenêtre de choix de fichier
preferences-folders-not-found = Dossier introuvable
preferences-folders-pick-title = Choisir le dossier par défaut
preferences-length-unit = Unité de longueur
preferences-length-unit-cm = Centimètres (cm)
preferences-length-unit-mm = Millimètres (mm)
preferences-length-unit-pt = Points (pt)
preferences-length-unit-in = Pouces (in)
preferences-length-unit-note = Sert à la taille des graphiques. Le fichier garde des points (1 in = 72 pt).
preferences-files = Fichiers
preferences-max-file-size = Taille maximale d'un fichier (Mo)
preferences-max-cells = Nombre maximal de cellules (millions)
preferences-max-cells-note = Plus grand nombre de cellules qu'un fichier StokesForge peut déclarer. Un fichier qui en déclare davantage est refusé avant le chargement de ses données, ce qui protège l'ordinateur d'un fichier reçu d'un tiers.
preferences-max-file-size-note = Plus gros fichier StokesForge ouvert. Un fichier plus gros est refusé avant d'être lu, ce qui protège l'ordinateur d'un fichier reçu d'un tiers.
preferences-analysis = Analyse
preferences-low-r2-dialog = Avertir quand R² est faible
    .hint = Ouvre une boîte de dialogue après un calcul quand R² est inférieur à 0,6. Chaque calcul peut aussi la couper dans ses réglages de sortie.
preferences-new-workbooks = Nouveaux classeurs
preferences-new-workbooks-note = Lignes de l'en-tête de colonnes affichées à l'ouverture d'un classeur. Chaque classeur règle ensuite les siennes depuis son menu Classeur ou sa case #.
preferences-show-metadata-row = Afficher la ligne Métadonnées
preferences-show-results-row = Afficher la ligne Résultats
preferences-show-x-prime-row = Afficher la ligne x'
preferences-copy-graph = Copier le graphique
preferences-copy-graph-note = Formats offerts ensemble aux autres applications, dans cet ordre ; l'application qui reçoit choisit parmi eux. Glissez une ligne pour la déplacer.
preferences-copy-move = Déplacer { $format }
preferences-copy-svg = SVG
preferences-copy-png = PNG
preferences-copy-pdf = PDF
preferences-copy-object = Graphique STF modifiable
    .hint = Offre aussi le graphique comme un objet que Word, PowerPoint et LibreOffice collent à la place d'une image : un double-clic le rouvre dans StokesForge, avec ses données. Les classeurs entiers partent avec lui.
preferences-copy-object-note = Sous Windows, cocher cette case désactive la copie des autres formats (SVG, PNG, PDF).
preferences-copy-drag = Glisser pour changer l'ordre.
preferences-office-module = Module LibreOffice
preferences-office-module-note = Installe le module de StokesForge dans LibreOffice : un double-clic sur un graphique qui y est collé le rouvre dans StokesForge.
office-module-checking = Vérification…
office-module-no-office = LibreOffice introuvable
office-module-not-installed = Non installé
office-module-installed = Installé
office-module-other-version = Version { $version } installée
office-module-installing = Installation…
office-module-removing = Suppression…
office-module-close-office = Fermez LibreOffice, puis réessayez.
office-module-unknown-open = État inconnu : fermez LibreOffice, puis réessayez.
office-module-install = Installer
office-module-update = Mettre à jour
office-module-remove = Supprimer
preferences-autosave = Enregistrer une copie de secours automatiquement
    .hint = Écrit une copie du projet ouvert dans un dossier de secours, jamais sur votre fichier
preferences-autosave-minutes = Copie toutes les (min)
preferences-autosave-note = Si StokesForge ne se ferme pas correctement, la copie est proposée au prochain démarrage. Elle est supprimée quand vous enregistrez ou quittez.
disabled-autosave-off = Activez d'abord les copies de secours automatiques
disabled-column-type-formula = Cette colonne est calculée par une formule. Retirer la formule pour changer son type
disabled-column-type-calculated = Cette colonne est produite par un calcul. La détacher du calcul pour changer son type
status-autosave-failed = Impossible d'écrire la copie de secours : { $cause }
status-quit-waiting-autosave = Écriture de la copie de secours avant la fermeture…
status-server-stopped = Les tâches de fond se sont arrêtées après une erreur interne ; la fenêtre principale les exécute désormais.
status-recovery-opened = Copie de secours de { $name } ouverte. Enregistrez le projet pour la conserver
recovery-title = Récupérer des projets
recovery-message = StokesForge ne s'est pas fermé correctement. Ces copies de secours sont plus récentes que les fichiers enregistrés.
recovery-row = { $name } · { $date } UTC
recovery-untitled = Sans titre
recovery-open = Ouvrir
    .hint = Ouvre la copie de secours ; la liste reste ouverte pour les autres
recovery-ignore = Ignorer
    .hint = Garde la copie ; elle est reproposée au prochain démarrage de StokesForge
recovery-delete = Supprimer
    .hint = Supprime la copie de secours ; cette action ne peut pas être annulée
recovery-delete-title = Supprimer la copie de secours
recovery-delete-confirm = Supprimer la copie de secours de « { $name } » ? Cette action ne peut pas être annulée.
document-graphs-title = Ouvrir depuis un document
document-graphs-message = { $file } contient { $count } graphiques. Sélectionnez ceux à ajouter au projet.
document-graphs-slide = Diapositive { $number }
document-graphs-copies = { $count } exemplaires
document-graphs-damaged = Graphique illisible
document-graphs-open = Ouvrir
    .hint = Ajoute les graphiques sélectionnés, avec leurs classeurs, au projet courant ; le document n'est pas modifié (Entrée)
document-graphs-none-selectable = Aucun de ces graphiques n'est lisible
document-graphs-none-selected = Sélectionnez au moins un graphique
document-graphs-select-all =
    Tout sélectionner
    .hint = Sélectionne tous les graphiques lisibles (Ctrl+clic et Maj+clic fonctionnent aussi ; un double-clic ajoute un seul graphique)
document-graphs-select-none =
    Ne rien sélectionner
    .hint = Désélectionne tous les graphiques
status-document-opened = « { $name } » de { $path } ajouté au projet
status-document-opened-slide = « { $name } » de la diapositive { $slide } de { $path } ajouté au projet
status-document-opened-several = { $count } graphiques de { $path } ajoutés au projet
status-document-old-png = { $path } contient une image PNG avec des données d’une ancienne version. StokesForge 2 ne lira plus les données d’un PNG : collez à nouveau le graphique avec Copier le graphique avec les données pour les garder
error-document-no-graph = { $path } ne contient aucun graphique enregistré par StokesForge
error-document-unreadable-parts = { $count ->
    [one] 1 partie du document n'a pas pu être lue
   *[other] { $count } parties du document n'ont pas pu être lues
}
error-document-drop-several = Déposez seul un document
error-document-drop-busy = Terminez ce qui est ouvert ou en cours, puis déposez à nouveau le document
help-area-general = Général
help-area-workbook = Classeur
help-area-graph = Graphique
help-area-managers = Gestionnaire de projet et gestionnaire d'objets
help-area-fields = Champs et dialogues
help-keys-either = { $first } ou { $second }
help-keys-ctrl-wheel = Ctrl+Molette
help-keys-enter = Entrée
help-keys-escape = Échap
help-keys-tab = Tab
help-keys-arrows = Haut / Bas
help-keys-shift-arrows = Maj+Haut / Maj+Bas
help-keys-four-arrows = Flèches
help-keys-shift-four-arrows = Maj+Flèches
help-keys-left-right = Gauche / Droite
help-undo = Annuler
help-redo = Rétablir
help-new-project = Nouveau projet
help-open = Ouvrir un projet
help-save = Enregistrer
help-save-as = Enregistrer sous
help-import = Importer des fichiers
help-export-graph = Exporter le graphique
help-run-script = Exécuter le script
help-edit-cell = Modifier la cellule ou le champ d'en-tête
help-select-all = Tout sélectionner
help-copy = Copier
help-copy-full-columns = Copier les colonnes entières
help-cut = Couper
help-paste = Coller
help-paste-absolute = Coller au même endroit
help-paste-transposed = Coller en échangeant lignes et colonnes
help-clear-cells = Vider les cellules sélectionnées, puis les supprimer
help-duplicate-sheet = Dupliquer la feuille
help-copy-graph = Copier le graphique (rien de sélectionné)
help-copy-graph-with-data = Copier le graphique avec ses données
help-delete-object = Supprimer l'objet sélectionné (un titre, une légende ou une barre de couleurs est masqué)
help-move-series-up = Monter la série sélectionnée
help-move-series-down = Descendre la série sélectionnée
help-zoom = Zoomer
help-layout-snap = Activer ou désactiver l'aimantation (mode mise en page)
help-layout-nudge = Décaler les graphiques sélectionnés ou, sur une grille régulière, déplacer le graphique sélectionné d'une cellule (mode mise en page)
help-layout-nudge-ten = Décaler de dix pas (mode mise en page)
help-deselect = Désélectionner
help-layout-leave = Quitter le mode mise en page
help-rename = Renommer
help-delete-selection = Supprimer la sélection
help-duplicate = Dupliquer
help-select-neighbour = Sélectionner la ligne précédente ou suivante
help-open-entry = Ouvrir la fenêtre, déplier ou replier le dossier
help-extend-selection = Étendre la sélection depuis l'ancre
help-fold-with-arrows = Déplier ou replier le dossier, aller à son premier enfant ou à son parent
help-validate = Valider
help-cancel = Annuler
help-next-field = Valider et passer au champ suivant
help-step-value = Changer le nombre d'un pas
help-step-value-ten = Changer le nombre de dix pas
help-open-list = Ouvrir la liste des valeurs

## Travail en cours (#232)
busy-stop = Arrêter
    .hint = Arrête le travail en cours
status-import-stopped = Import arrêté. Rien n'a été importé
status-figure-grew = L'image a dépassé la place gardée par la taille de figure Fixe. La zone de tracé a gardé sa taille
status-font-face-missing =
    { $family } n'existe pas en { $face ->
        [bold] gras
        [italic] italique
       *[bold-italic] gras italique
    } : affiché { $shown ->
        [regular] en romain
        [bold] en gras
       *[italic] en italique
    }.
status-ranges-written =
    { $count ->
        [one] La plage des axes de { $count } graphique a été écrite d'après les données. Enregistrez pour la conserver
       *[other] Les plages des axes de { $count } graphiques ont été écrites d'après les données. Enregistrez pour les conserver
    }
status-recalculating = Recalcul en cours…
status-axes-widened =
    { $count ->
        [one] Axe { $axes } élargi pour montrer la nouvelle série. Ctrl+Z annule la nouvelle plage
       *[other] Axes { $axes } élargis pour montrer la nouvelle série. Ctrl+Z annule les nouvelles plages
    }
status-points-hidden =
    { $count ->
        [one] 1 point est masqué : hors du domaine de l'échelle { $scale } (axe { $axis })
       *[other] { $count } points sont masqués : hors du domaine de l'échelle { $scale } (axe { $axis })
    }
status-points-hidden-axes =
    { $count ->
        [one] 1 point est masqué : hors du domaine des échelles des axes { $axes }
       *[other] { $count } points sont masqués : hors du domaine des échelles des axes { $axes }
    }
widen-axis-x = X
widen-axis-y = Y
widen-axis-top-x = X du haut
widen-axis-right-y = Y de droite
status-recalc-stopped = Recalcul arrêté. La modification a été annulée

analysis-baseline-constant = Constante…
    .hint = Retirer un fond plat à partir d'un point ou de la moyenne d'une zone
analysis-baseline-shape-constant = Constante (point)
analysis-baseline-shape-constant-zone = Constante (moyenne de zone)
analysis-baseline-hint-constant = Cliquez un point. Maj l'aimante sur la courbe avec la moyenne locale. Modifiez X et Y ci-dessous.
analysis-baseline-hint-constant-zone = Glissez une plage de X. Sa moyenne Y définit un fond plat ; une nouvelle plage remplace la précédente.

history-replace-analysis-data = Remplacer les données originales ({ $kind })
history-restore-original-data = Restaurer les données originales ({ $kind })
history-restore-original-data-any = Restaurer les données originales

analysis-output-new-column = Nouvelle colonne
analysis-output-replace-original = Remplacer les données originales
action-restore-original-data = Restaurer les données originales
    .hint = Remet les valeurs d'avant la correction et écrase ce qui a été saisi depuis. Ctrl+Z l'annule
    .disabled = Cette correction n'a gardé aucune valeur originale
analysis-reference-copy = copie de { $name }
analysis-reference-line = Référence : { $reference }
analysis-output-replace-hint = La correction remplace les valeurs sources. Ses réglages restent dans Résultats. Annuler restaure les données originales.
disabled-analysis-replace-operation = Seule une nouvelle correction ou référence peut remplacer les données originales.
disabled-analysis-replace-readonly = Les colonnes calculées et les colonnes à formule ne peuvent pas être remplacées.
analysis-replace-title = Remplacer les données originales
analysis-replace-confirm = Plusieurs courbes utilisent ces données. Elles afficheront toutes les valeurs corrigées.
analysis-replace-accept = Remplacer
analysis-correction-trace = Données modifiées : { $kind }

# Repère discret des corrections définitives (#212).
grid-column-modified = Données originales remplacées par une correction. Voir Résultats pour les réglages de la correction


# Glisser-déposer des séries, des groupes et des objets libres.
object-drag-end = Fin de la liste
# La pastille de la ligne saisie avec d'autres lignes sélectionnées, par ex. « +3 » (#705).
object-drag-badge = +{ $count }

# Colonne utilisée par un calcul (#306)
column-use-title = Colonne utilisée
column-use-message = Cette suppression touche { $count } calcul(s) :
column-use-formula = { $name } (formule)
column-use-calculation = { $kind } → { $output }
column-use-calculation-bare = { $kind }
row-shift-title = Feuille transposée touchée
row-shift-message = Cette suppression change les données lues par :
row-shift-line = { $sheet } : { $rows }
row-shift-note = Une feuille transposée suit un numéro de ligne, pas son contenu.
dialog-undo =
    Annuler
    .hint = Annule la suppression

# Copier avec l'en-tête sur des colonnes à formule (#306)
full-copy-title = Copier avec l'en-tête
full-copy-message = Les colonnes copiées contiennent des formules. Copier leurs valeurs ou leurs formules ?
full-copy-values = Valeurs
    .hint = Copie les valeurs ; la ligne Formule reste vide
full-copy-formulas = Formules
    .hint = Copie aussi les formules

## Feuilles transposées (#253)
analysis-needs-same-curves = L'analyse demande des courbes de même nature : toutes tracées depuis des colonnes, ou toutes depuis des lignes
status-analysis-mixed-curves = Sélectionnez des courbes toutes tracées depuis des colonnes, ou toutes depuis des lignes
status-transpose-not-linked = Cette feuille n'est pas une feuille transposée
transpose-banner = Transposée de { $source }
transpose-state-stale = Pas à jour
transpose-state-modified = Valeurs modifiées
transpose-recalculate = Recalculer
transpose-recalculate-hint = Réécrit les colonnes liées depuis { $source }
transpose-relink = Relier de nouveau
transpose-relink-hint = Réécrit les colonnes liées depuis { $source } et efface les valeurs qui y ont été modifiées
transpose-follow = Suit :
    .hint = Ce que chaque colonne lit dans la source : la même valeur de X où qu'elle se déplace, ou le même numéro de ligne
transpose-follow-value = Valeur de X
transpose-follow-row = Numéro de ligne
transpose-follow-rows = Suivre les numéros de ligne à la place
    .hint = Chaque colonne lit le même numéro de ligne de la source, quelle que soit sa valeur de X
    .hint-existing =
        { $count ->
            [one] { $sheet } change en entier : toutes ses colonnes sont alors lues par numéro de ligne, ce qui peut remplacer les nombres conservés
           *[other] { $sheet } changent en entier : toutes leurs colonnes sont alors lues par numéro de ligne, ce qui peut remplacer les nombres conservés
        }
transpose-refused-title = Lignes non transposées
transpose-relink-title = Relier de nouveau la feuille transposée
transpose-relink-confirm = Les valeurs modifiées dans les colonnes liées de { $sheet } seront effacées. Annuler les rétablit
transpose-auto = Recalculer automatiquement
    .hint = Met { $sheet } à jour dès que { $source } change. Une valeur saisie dedans arrête les mises à jour jusqu'à Relier de nouveau
    .disabled = La colonne { $letter } de { $source } calcule depuis { $sheet }. Retirer cette formule pour cocher cette case
transpose-state-stuck = Pas à jour : { $reason }
transpose-stuck-lost-x-prime = { $source } n'a plus de valeurs x'. Recalculer pour utiliser les numéros de colonne 1, 2, 3… comme x'
row-plot-needs-x-prime = Donner des valeurs x' pour tracer une ligne

# Lissage (#324)
analysis-kind-smooth = Lissage
# Ajustement par combinaison linéaire (#644)
analysis-kind-combination = Ajustement par combinaison linéaire
low-r2-count-combination =
    { $count ->
        [one] { $count } ajustement par combinaison linéaire
       *[other] { $count } ajustements par combinaison linéaire
    }
analysis-output-smoothed = { $name } (lissé)
analysis-recent-smooth-adjacent = Moyenne adjacente
analysis-recent-smooth-savitzky-golay = Savitzky-Golay
analysis-recent-smooth-median = Médiane glissante
analysis-recent-window-points = { $points } points
analysis-recent-window-x = { $width } unités de X
low-r2-count-smooth =
    { $count ->
        [one] { $count } lissage
       *[other] { $count } lissages
    }
analysis-value-window = Largeur utilisée (points)
analysis-value-background-points = Points lus pour le fond
analysis-value-response-floor = Plancher de la réponse soustrait
analysis-value-response-floor-points = Points de la réponse lus pour le plancher
analysis-smooth-adjacent = Moyenne adjacente…
    .hint = Remplace chaque point par la moyenne de ses voisins
analysis-smooth-savitzky-golay = Savitzky-Golay…
    .hint = Ajuste un polynôme sur une fenêtre glissante ; garde mieux la hauteur des pics qu'une moyenne
analysis-smooth-median = Médiane glissante…
    .hint = Remplace chaque point par la médiane de ses voisins ; supprime les pointes isolées
analysis-smooth-hint = Chaque point est reconstruit depuis ses voisins dans l'ordre des X ; les extrémités de la courbe sont reflétées
analysis-smooth-choice-adjacent = Moyenne adjacente
analysis-smooth-choice-savitzky-golay = Savitzky-Golay
analysis-smooth-choice-median = Médiane glissante
analysis-smooth-unit-points = Largeur en points
analysis-smooth-unit-x = Largeur en unités de X
analysis-smooth-window-points = Largeur (points)
analysis-smooth-window-x = Largeur (unités de X)
analysis-smooth-order = Ordre du polynôme

# Accessibilité des calques et des poignées de fenêtre (#170)
plot-layer-badge-accessible = Calque { $n }
window-resize-top = Redimensionner par le bord supérieur
window-resize-bottom = Redimensionner par le bord inférieur
window-resize-left = Redimensionner par le bord gauche
window-resize-right = Redimensionner par le bord droit
window-resize-top-left = Redimensionner par le coin supérieur gauche
window-resize-top-right = Redimensionner par le coin supérieur droit
window-resize-bottom-left = Redimensionner par le coin inférieur gauche
window-resize-bottom-right = Redimensionner par le coin inférieur droit

# Groupes de réglages du format d'import (#170)

# Pourquoi un geste fait hors de la fenêtre principale est refusé (#471).
dialog-name-graph-properties = Propriétés du graphe
dialog-name-analysis = Analyse
refused-dialog-editing = La fenêtre « { $name } » est ouverte dans la fenêtre principale. La valider ou l'annuler d'abord
refused-dialog-close = La fenêtre « { $name } » est ouverte dans la fenêtre principale. La fermer d'abord
refused-dialog-question = Une question attend dans la fenêtre principale. Y répondre d'abord
# Ctrl+Q dans une fenêtre détachée : rien ne se ferme (#459).
refused-quit-in-main = Quitter se fait dans la fenêtre principale

# Dit dans la fenêtre du geste qui a ouvert une fenêtre de dialogue, toujours
# ouverte dans la fenêtre principale (#472).
opened-dialog-in-main = La fenêtre « { $name } » est ouverte dans la fenêtre principale
opened-question-in-main = Une question attend dans la fenêtre principale

# Maquette E (#488) : le fichier découpé en grille qu'on marque directement.
import-grid-view-file = Fichier
import-grid-view-result = Résultat
import-grid-fold = Replier
import-grid-unfold = Déplier
import-grid-fold-row = ⋯ { $count } lignes de données ⋯  (clic : tout afficher)
import-grid-fold-row-lines = ⋯ { $count } lignes ⋯  (clic : tout afficher)
import-grid-zone-info = Infos du fichier
import-grid-zone-marker = Repère
import-grid-zone-data = Données
import-grid-zone-footer = Fin du fichier
import-grid-zone-ignored = Ignoré
import-grid-sel-line = Ligne { $line } :
import-grid-sel-lines = { $count } lignes ({ $from } – { $to }) :
import-grid-sel-col = Colonne { $col } :
import-grid-sel-cols = Colonnes { $from } – { $to } :
import-grid-sel-value = { $key } = « { $value } » :
import-grid-units-line = Unités (ligne { $line })
import-grid-xprime-line = x' (ligne { $line })
import-grid-btn-text = Texte
import-grid-btn-ignore = Ignorer
import-grid-handle-tip = Données : lignes { $from } – { $to }
import-grid-sheet-tag = → nom de la feuille
import-grid-strip-error = La feuille ne peut pas être faite avec ce découpage
import-grid-import = Importer
import-grid-exclude = Ne pas garder cette info
import-grid-include = Garder cette info
import-grid-cell-number = Nombre : { $value }
import-grid-cell-text = Texte, pas un nombre : « { $text } »
import-grid-mini-lines = { $count } lignes
import-grid-other-char = Autre caractère
import-grid-no-file = Aucun fichier. Utilise + pour en ajouter.
import-grid-ignore-todo = Pas encore : le moteur ne sait pas ignorer une seule ligne (seulement un préfixe de commentaire ou un nombre de lignes à sauter)

# Maquette H (#488) : fais confiance à ce qui est sûr, vérifie les doutes, retiens l'instrument.
import-check-encoding = Texte lu en { $c0 }
import-check-separator = Les colonnes sont séparées par { $c0 }
import-check-separator-irregular = Les lignes n'ont pas toutes le même nombre de colonnes.
import-check-decimal = Les nombres s'écrivent avec une { $c0 }, comme { $sample }
import-check-decimal-plain = Les nombres s'écrivent avec une { $c0 }
import-check-decimal-comma = virgule
import-check-decimal-point = point
import-sepname-semicolon = ; point-virgule
import-sepname-tab = tabulation
import-sepname-comma = , virgule
import-sepname-space = · espaces
import-sepname-none = aucun séparateur
import-check-data = Données : lignes { $c0 } à { $c1 }
import-check-data-detail = { $rows } lignes, { $columns } colonnes
import-check-names = La ligne { $line } donne les noms des colonnes
import-check-xprime = La ligne { $line } est x′ (les temps)
import-check-xprime-detail = { $count } valeurs : { $first } – { $last }
import-check-namexp = La ligne { $line } donne les noms et x′
import-check-support-grow = Les valeurs croissent : { $first } – { $last }
import-check-support-count = Les notes disent « { $key } » = { $value } : le même nombre
import-check-support-last = Dernière ligne de données lue : { $line }
import-check-npoints = { $count } points, comme le dit le fichier (ligne { $line })
import-check-npoints-kept = { $read } lignes gardées (le fichier dit { $declared })
import-check-npoints-bad = Le fichier annonce { $declared } points, j'en lis { $read }
import-check-yname = Nom de la courbe : { $c0 }, lu dans { $key } (ligne { $line })
import-check-yname-many = Les { $count } courbes s'appellent toutes { $c0 }
import-check-yname-detail = Lu dans { $key } (ligne { $line })
import-check-yname-line = Noms des courbes : ligne { $line }
import-check-sheetname-key = Feuille nommée { $c0 }, d'après { $key }
import-check-sheetname-file = Feuille nommée d'après le fichier
import-check-xunit = Unité de X : { $c0 }, lue dans { $key } (ligne { $line })
import-check-yunit = Unité de Y : { $c0 }, lue dans { $key } (ligne { $line })
import-check-xunit-line = Unité de X : { $c0 }, ligne { $line }
import-check-yunit-line = Unité de Y : { $c0 }, ligne { $line }
import-check-unit-unused = Unité de { $axis } : le fichier donne { $text } ({ $key }, ligne { $line }), mais ce modèle ne l'utilise pas
import-check-missing-xunit = Unité de X : pas dans le fichier
import-check-missing-yunit = Unité de Y : pas dans le fichier
import-check-missing-xpunit = Unité de x′ : pas dans le fichier
import-check-footer-kept = { $count } lignes de notes à la fin, gardées
import-check-footer-dropped = { $count } lignes de notes à la fin, laissées de côté
import-check-note-template-xprime = Ton modèle dit que ce sont les temps, mais cette ligne ressemble à des données.
import-datatype-uv = spectre UV
import-datatype-fluo = fluorescence
import-datatype-ir = IR
import-kinetic = cinétique ({ $count } courbes)
import-template-name-kinetic = cinétique
import-fingerprint-columns = { $count } colonnes
import-shape-plain = tableau simple, { $count } colonnes, sans en-tête
import-shape-named = colonnes nommées, { $count } colonnes
import-shape-matrix = matrice, { $count } courbes
import-receipt =
    Tu obtiens : { $sheets ->
        [one] 1 feuille
       *[other] { $sheets } feuilles
    } · { $columns } colonnes · { $rows } lignes
import-check-q-xprime-title = Ligne { $line } : temps ou données ?
import-check-q-xprime-explain = La première cellule est vide et les { $count } suivantes sont des nombres. Ça ressemble aux temps de { $count } courbes.
import-check-q-xprime-a1 = La ligne { $line } est le temps (x′)
import-check-q-xprime-a2 = La ligne { $line } est une donnée
import-check-q-xprime-a3 = Choisir une autre ligne
import-check-q-namexp-title = Ligne { $line } : noms ou données ?
import-check-q-namexp-explain = Un mot, puis { $count } nombres. Ce peut être des noms et des temps, ou juste une ligne de données.
import-check-q-namexp-a1 = La ligne { $line } donne les noms et x′
import-check-q-namexp-a2 = Les noms seulement
import-check-q-namexp-a3 = La ligne { $line } est une donnée
import-check-q-yname-title = Un seul nom pour toutes les courbes ?
import-check-q-yname-explain = { $key } dit « { $name } ». Il y a { $count } courbes : elles ne peuvent pas toutes porter le même nom.
import-check-q-yname-a1 = Les { $count } courbes s'appellent { $name }
import-check-q-yname-a2 = Seulement la feuille
import-check-q-yname-a3 = Pas de nom
import-check-q-points-title = Le fichier annonce { $declared } points, j'en lis { $read }
import-check-q-points-explain = L'en-tête annonce { $declared } points mais les données s'arrêtent après { $read } lignes. La fin des données est-elle au bon endroit ?
import-check-q-points-a1 = Garder les { $read } lignes lues
import-check-q-points-a2 = Choisir la dernière ligne de données
import-check-q-decimal-title = { $sample } vaut-il 12,5 ou 12500 ?
import-check-q-decimal-explain = Chaque nombre à virgule a trois chiffres après elle, comme { $sample }. Une virgule peut aussi séparer les milliers.
import-check-q-decimal-a1 = La virgule est la décimale : { $sample } est une fraction
import-check-q-decimal-a2 = La virgule sépare les milliers
import-template-rule-xprime = Après { $marker } : 1 ligne de temps (x′), puis les données
import-template-rule-xprime-plain = 1 ligne de temps (x′), puis les données
import-template-rule-data-after = Les données commencent après { $marker }
import-template-rule-units = Unité de X lue dans { $x }, unité de Y lue dans { $y }
import-template-rule-name-sheet = Nom lu dans { $key }, pour la feuille seulement
import-template-rule-name-all = Nom lu dans { $key }, pour chaque courbe
import-template-rule-numbers = Décimale : { $decimal }, séparateur : { $sep }
import-template-rule-marker = L'en-tête peut être plus long ou plus court : je cherche { $marker }.
import-recognised = Reconnu :
import-check-not-recognised = Non reconnu :
import-template-note-badge = ton modèle « { $name } »
import-check-missing-tip = Tu peux marquer une ligne du fichier pour le renseigner.
import-fingerprint-title = Comment je l'ai reconnu
import-check-review-of = { $n } sur { $total }
import-check-key-enter = Entrée
import-check-skip = Passer
import-check-stop = Arrêter
import-check-back = Précédent
import-check-keys-hint = Entrée : conseillé · 1 2 3 : réponse · Retour arrière : précédent · Échap : quitter
import-check-support-title = CE QUE J'AI TROUVÉ DANS LE FICHIER
import-check-done-title = Tout est vérifié
import-check-done-left = { $count } encore à vérifier
import-check-done-close = Fermer
import-template-offer-note-tip = Ce que je garde :
import-check-loupe = Ligne { $line } : les premières cellules
import-check-loupe-empty = vide
import-check-pick-times = Clique la ligne des temps — Échap : annuler
import-check-pick-last = Clique la dernière ligne de données — Échap : annuler
import-check-log-xprime = La ligne { $line } est le temps (x′)
import-check-log-last = Les données finissent à la ligne { $line }
import-chip-keys = Prendre la valeur dans
import-chip-nothing = Rien
import-chip-line = ligne { $line }
import-check-data-first = Première ligne de données
import-check-data-last = Dernière ligne de données
# Import screen: templates, conditions, file strip (#488)
import-condition-auto-origin = viennent de { $name } (ORIGIN, SPECTROMETER/DATA SYSTEM)
import-condition-auto-type = sont de type { $name } (DATA TYPE)
import-condition-auto-marker = ont leurs données après la ligne { $marker }
import-condition-auto-numbers-comma = utilisent { $sep } et la virgule décimale
import-condition-auto-numbers-point = utilisent { $sep } et le point décimal
import-sepsymbol-space = espace
import-sepsymbol-tab = tabulation
import-found-label-data = Données
import-found-value-lines = Lignes { $first } à { $last }
import-found-label-names = Noms des colonnes
import-found-value-line = Ligne { $line }
import-found-label-xprime = x'
import-found-label-points = Points
import-found-source-points-ok = de { $key }, ligne { $line } · comme les données lues
import-found-source-points-bad = de { $key }, ligne { $line } · le fichier dit { $declared }
import-found-label-longname = Nom long
import-found-source-key-all = de { $key }, ligne { $line } · le même pour { $count } courbes
import-found-source-key = de { $key }, ligne { $line }
import-found-source-line-names = de la ligne des noms
import-found-label-sheet = Nom de la feuille
import-found-value-filename = Le nom du fichier
import-found-source-filename-setting = réglé dans les réglages avancés
import-found-source-filename-no-title = le fichier n'a pas de titre
import-found-label-xunits = Unités de X
import-found-label-yunits = Unités de Y
import-found-source-key-differs = de { $key }, ligne { $line } · { $other } dit { $text }
import-found-source-key-agrees = de { $key }, ligne { $line } · { $other } est d'accord
import-found-source-line = de la ligne { $line }
import-check-q-units-title = Unités de { $axis } : deux réponses différentes
import-check-q-units-explain = { $key } dit « { $text } » mais { $other } dit « { $other_text } ». Elles devraient être les mêmes.
import-check-support-key = { $key } dit « { $value } »
import-check-q-units-a1 = Utiliser { $text } (de { $key })
import-check-q-units-a2 = Utiliser { $text } (de { $key })
import-found-label-comments = Commentaires
import-found-label-footer = Pied de page
import-found-value-n-lines = { $count } lignes
import-found-source-footer-kept = gardées comme infos du fichier
import-found-source-footer-dropped = non gardées
import-files-add-files = Ajouter des fichiers…
    .hint = Ajoute des fichiers à cet import
import-destination-new = Nouveau classeur
import-destination-each = Un classeur par fichier
import-destination-active = Classeur actif
import-format-title = Format du fichier
import-format-delimiter = Séparateur
import-format-decimal = Séparateur décimal
import-format-thousands = Séparateur de milliers
import-format-encoding = Encodage
import-format-short-delimiter = Séparateur
import-format-short-decimal = Décimale
import-format-short-thousands = Milliers
import-format-short-encoding = Encodage
import-footer-to = Vers : { $value }
import-footer-folder = Dossier : { $value }
import-folder-new = Nouveau dossier…
import-folder-name-hint = Nom du dossier
origin-import-where-per-book = Un classeur par classeur Origin
origin-import-sheets = Feuilles Origin
origin-import-layout-per-sheet = Une feuille par feuille Origin
origin-import-layout-side-by-side = Une feuille, côte à côte (X Y X Y…)
origin-import-layout-shared-x = Une feuille, X de la première feuille Origin partagé
origin-import-column-hint = Clic pour cocher ou décocher, Maj+clic pour une plage, clic droit pour toutes les feuilles
origin-import-column-check-in-all = Cocher « { $name } » dans toutes les feuilles
origin-import-column-uncheck-in-all = Décocher « { $name } » dans toutes les feuilles
origin-import-sheet-hint = Coche ou décoche toutes les colonnes de cette feuille
origin-import-graphs-heading = Graphiques
origin-import-graph-hint = Coche ou décoche les colonnes que ce graphique trace (et les colonnes d'erreur à leur suite)
origin-import-graph-curves = { $count ->
    [one] { $count } courbe
   *[other] { $count } courbes
}
origin-import-curve = { $y } en fonction de { $x } · { $book } / { $sheet }
origin-import-curve-no-x = { $y } · { $book } / { $sheet }
origin-import-show = Afficher :
origin-import-show-all = Tout
origin-import-show-workbooks = Classeurs
origin-import-show-graphs = Graphiques
origin-import-include-reads =
    Inclure les colonnes lues par les formules
    .hint = Importe aussi les colonnes que lisent les formules des colonnes cochées, pour que ces formules restent actives
disabled-origin-include-reads-no-formula = Aucune colonne de ces fichiers n'a de formule qui lise d'autres colonnes
disabled-origin-column-read-by-formula = Lue par la formule de { $column }
disabled-origin-all-read-by-formulas = Toutes les colonnes d'ici sont importées parce qu'une formule les lit
origin-import-no-graph = Aucun graphique dans ce fichier
origin-import-no-graph-in = Aucun graphique dans { $file }
origin-import-no-workbook = Aucun classeur dans ce fichier
origin-import-no-workbook-in = Aucun classeur dans { $file }
disabled-origin-graph-no-curve = Ce graphique ne trace aucune courbe
disabled-origin-graph-unresolved = Aucune courbe de ce graphique n'a pu être rattachée à une colonne d'un classeur
disabled-import-folder-active-book = Le dossier n'est pas utilisé quand on importe dans le classeur actif
import-footer-template = Modèle : { $value }
import-footer-template-auto = Auto · { $name }
import-footer-template-yours = { $name }
import-footer-unchecked = 
    { $count ->
        [one] 1 point non vérifié
       *[other] { $count } points non vérifiés
    }
import-template-forget-title = Oublier le modèle
import-template-forget-button = Oublier le modèle…
    .hint = Retire ce modèle de la liste, après confirmation
import-template-forget-yes = Oublier le modèle
    .hint = Retire le modèle. Cette action est irréversible
import-template-forget-confirm = Oublier le modèle « { $name } » ? Les fichiers qu'il reconnaissait repassent en Auto. Cette action est irréversible.
import-found-group-data = Données
import-found-group-columns = Colonnes
import-found-group-sheet = Feuille
import-guide-1 = Cliquer sur un numéro de ligne pour dire ce qu'est la ligne : nom long, unités, x', début des données.
import-guide-2 = Cliquer sur une valeur pour l'utiliser, par exemple NANOMETERS comme unités de X.
import-guide-3 = Survoler une phrase à gauche pour voir d'où elle vient.
import-guide-done = Terminé
import-guide-next = Suivant
import-guide-dont = Ne plus afficher
import-guide-step = { $n } / { $total }
import-help-title = Comment chacun a été trouvé
import-help-sep = { $sep } découpe les { $rows } lignes de données en { $cols } cellules
import-help-decimal = Décimal : { $sample }. « { $sep } » est le séparateur, donc la virgule ne peut être que décimale.
import-help-decimal-point = Décimal : { $sample }
import-help-encoding = « { $ch } » à la ligne { $line } n'est pas de l'UTF-8, le texte est donc lu en { $name }.
import-help-encoding-plain = Texte simple : lu en { $name }.
import-template-manage-danger = Retirer
import-template-manage-empty = Aucun modèle pour l'instant. Enregistrer un modèle depuis le bouton Modèle de l'import.
import-template-manage-title = Modèles d'import
import-template-menu-manage = Gérer les modèles…
import-template-menu-save = Enregistrer comme modèle…
import-template-offer-later = Pas maintenant
import-template-offer-manage = Gérer les modèles…
import-template-offer-name = Nom : { $name }
import-template-offer-save = Enregistrer comme modèle…
import-template-offer-title = Enregistrer ces réglages pour les fichiers { $name } ?
import-template-save-button = Enregistrer
    .hint = Enregistre le modèle (Entrée)
import-template-save-name = Nom
import-template-save-note = Le nombre de lignes d'en-tête n'a pas d'importance.
import-template-save-reason-name = Saisir un nom
import-template-save-reason-trigger = Garder au moins une condition
import-template-save-replaces = Remplace le modèle du même nom
import-template-save-unchecked =
    { $count ->
        [one] 1 point reste à vérifier. Il sera enregistré tel qu'il est maintenant.
       *[other] { $count } points restent à vérifier. Ils seront enregistrés tels qu'ils sont maintenant.
    }
import-template-save-sets = Ce qu'il règle
import-template-save-title = Enregistrer comme modèle
import-template-warn-data-count =
    { $count ->
        [one] Données : seule la première ligne est lue. Un fichier plus long sera coupé.
       *[other] Données : seules les { $count } premières lignes sont lues. Un fichier plus long sera coupé.
    }
import-template-warn-data-tail =
    { $count ->
        [one] Données : la dernière ligne de chaque fichier est ignorée. Dans un fichier à la fin plus longue, une partie sera lue comme des données.
       *[other] Données : les { $count } dernières lignes de chaque fichier sont ignorées. Dans un fichier à la fin plus longue, une partie sera lue comme des données.
    }
import-template-warn-header =
    { $count ->
        [one] En-tête : toujours 1 ligne. Un fichier à l'en-tête plus long sera mal lu.
       *[other] En-tête : toujours { $count } lignes. Un fichier à l'en-tête plus long sera mal lu.
    }
import-template-warn-skip-rows =
    { $count ->
        [one] Données : la première ligne est toujours ignorée. Si les données commencent ailleurs dans un autre fichier, il sera mal lu.
       *[other] Données : les { $count } premières lignes sont toujours ignorées. Si les données commencent ailleurs dans un autre fichier, il sera mal lu.
    }
import-template-warn-footer =
    { $count ->
        [one] Fin de fichier : la dernière ligne de chaque fichier est ignorée. Dans un fichier à la fin plus longue, une partie sera lue comme des données.
       *[other] Fin de fichier : les { $count } dernières lignes de chaque fichier sont ignorées. Dans un fichier à la fin plus longue, une partie sera lue comme des données.
    }
import-template-warn-role-line = { $role } : ligne { $line } du fichier. Si l'en-tête change de longueur, cette ligne se déplace.
import-template-not-automatic = Pas automatique
import-template-not-automatic-note = Conservé d'une version précédente. Ce modèle n'est jamais appliqué de lui-même ; ses conditions ci-dessous ne sont pas actives. Vous pouvez toujours le choisir dans le menu Modèle.
import-template-use-automatically = Utiliser automatiquement
    .hint = Active les conditions ci-dessous : un fichier qui les remplit est lu avec ce modèle
import-template-save-used = Utilisé pour les fichiers qui
import-status-check = 
    { $count ->
        [one] 1 point à vérifier
       *[other] { $count } points à vérifier
    }
import-status-ready = Prêt
import-status-refused = Refusé
import-check-tag-check = À vérifier
import-check-warn-check-now = Vérifier maintenant
import-check-warn-title = 
    { $count ->
        [one] 1 point à vérifier
       *[other] { $count } points à vérifier
    }

# Import screen: added conditions, Mark as Checked, the reason of an automatic choice, many files (#488)
import-condition-auto-kinetic = ont une ligne de temps avant les données : plusieurs spectres (cinétique)
import-condition-columns-eq = ont exactement { $n } colonnes
import-condition-columns-min = ont au moins { $n } colonnes
import-condition-key-eq = ont la ligne { $key } égale à { $value }
import-condition-key-has = ont la ligne { $key } contenant { $value }
import-condition-name = ont un nom de fichier contenant { $text }
import-condition-ext = ont l'extension .{ $ext }
import-condition-add = Ajouter une condition
import-condition-add-columns = Nombre de colonnes
import-condition-add-name = Nom de fichier contient
import-condition-add-ext = Extension
import-condition-pick-key = Choisir une ligne d'en-tête
import-condition-equals = égal à
import-condition-atleast = au moins
import-condition-contains = contient
import-condition-columns-unit = colonnes
import-condition-key-is = Ligne
import-condition-name-is = Nom de fichier contient
import-condition-ext-is = Extension
import-condition-remove = Retirer cette condition
import-condition-yours = Vos conditions
import-answers-title = Réponses mémorisées
import-answers-note = Quand vous avez répondu à un point à vérifier, StokesForge garde la réponse pour ce type de fichier et ne la redemande plus.
import-answers-empty = Aucune réponse mémorisée pour l'instant.
import-answers-forget = Oublier
    .hint = Reposer cette question au prochain fichier de ce type
import-check-mark-checked = Marquer comme vérifié
    .hint = Régler celui-ci sans la vérification
import-check-tag-check-go = Montrer d'où ça vient dans le fichier
import-tie-use = Utiliser { $name }
    .hint = Lire ce fichier avec ce modèle à la place
import-auto-pick-why-title = Choisi automatiquement
import-auto-pick-keep = Garder
import-auto-pick-change = Modifier…
import-auto-pick-drop = Ne pas utiliser
import-files-more = + { $count } autres
    .hint = Tous les fichiers, avec leur état
import-files-prev = Fichier précédent
import-files-next = Fichier suivant
import-files-filter = Filtrer par nom
import-files-same = Même type que le fichier affiché
import-files-other = Type différent
import-files-refused = Refusés
import-files-none = Aucun fichier ne correspond.

# --- L'écran d'import : à vérifier, modèles, réglages avancés, guide (#488) ---
import-condition-start = commencent par le texte { $text }
import-guide-show = Afficher le guide
    .hint = Affiche de nouveau le court guide de cette fenêtre
import-advanced-title = Avancé
    .hint = Les réglages rares : ordre des dates, caractères à retirer, blocs, valeurs manquantes, lignes de commentaire, lignes ignorées, nom de la feuille
import-advanced-set-title = Réglages avancés utilisés
import-advanced-date-order = Ordre des dates
import-advanced-date-day-first = Jour, puis mois
import-advanced-date-month-first = Mois, puis jour
import-advanced-skip-chars = Retirer les premiers caractères
    .hint = Retirés au début de chaque ligne de données
import-advanced-blocks = Blocs
    .hint = Comment découper un fichier qui contient plusieurs blocs de données
import-advanced-blocks-single = Un seul bloc
import-advanced-blocks-line-start = Ligne commençant par
import-advanced-blocks-blank = Lignes vides
import-advanced-missing = Valeurs manquantes
    .hint = Séparées par des virgules. Lues comme des cellules vides : --, n/a, *, NaN…
import-advanced-comment-prefix = Préfixe de commentaire
    .hint = Les lignes de données qui commencent par ce texte sont ignorées (#, ;, //…)
import-advanced-skip-lines = Ignorer des lignes de données
    .hint = Ignorées au début des données
import-advanced-sheet-name = Nom de la feuille
    .hint = Ce qui nomme le nouveau classeur (ou la feuille, dans un classeur existant) : le titre du fichier s'il en a un, ou toujours le nom du fichier
import-advanced-sheet-name-title = Titre du fichier
import-advanced-sheet-name-file = Nom du fichier
import-advanced-sentence-sheet-name = Le nouveau classeur (ou la feuille, dans un classeur existant) porte le nom du fichier, même quand le fichier a un titre.
import-advanced-sentence-date-month-first = Les dates sont lues mois en premier : 03/04 est le 4 mars.
import-advanced-sentence-skip-chars = { $count } caractères sont retirés au début de chaque ligne de données.
import-advanced-sentence-blocks-line = Un nouveau bloc commence à chaque ligne qui débute par { $text }.
import-advanced-sentence-blocks-blank = Les blocs sont séparés par des lignes vides.
import-advanced-sentence-missing = { $tokens } sont lus comme des cellules vides.
import-advanced-sentence-comment = Les lignes qui commencent par { $prefix } sont ignorées.
import-advanced-sentence-skip-lines = Les { $count } premières lignes de données sont ignorées.
import-kind-summary = Fichiers { $what } · { $sep } · décimale { $decimal }
import-kind-other = Autres fichiers
import-instrument-jasco = JASCO
import-instrument-jcamp = JCAMP-DX
import-instrument-jcamp-ocean = JCAMP-DX (Ocean Optics)
import-instrument-ocean-optics = Ocean Optics
import-instrument-avantes = Avantes
import-instrument-netzsch = Netzsch
import-instrument-perkinelmer-pyris = PerkinElmer Pyris
import-instrument-ta-instruments = TA Instruments
import-instrument-specs = SPECS
import-instrument-craic = CRAIC
import-instrument-plate-reader = Lecteur de plaques
import-doubt-text-rows-in-data = { $count } lignes de texte sont au milieu des données, à partir de la ligne { $first }. Elles sont ignorées et le reste est lu comme un seul tableau.
import-doubt-several-blocks = Le fichier contient { $count } blocs de nombres ({ $rows } lignes). Seul le plus long est lu.
import-doubt-several-blocks-split = Le fichier contient { $count } blocs de nombres ({ $rows } lignes). Chacun devient son propre tableau.
import-doubt-decimal-or-separator = La ligne { $line } écrit peut-être ses décimales avec une virgule, mais la virgule sépare aussi les colonnes. Vérifier les nombres.
import-doubt-jcamp-npoints = Bloc { $block } : le fichier annonce { $declared } points, { $decoded } ont été lus.
import-doubt-jcamp-ntuples-not-read = Bloc { $block } : ce tableau NTUPLES n'est pas lu.
import-doubt-jcamp-unreadable-table = Bloc { $block } : le tableau de données a une forme qui n'est pas lue.
import-doubt-jcamp-bad-lines = Bloc { $block } : { $count } lignes de données n'ont pas pu être lues et sont ignorées.
import-doubt-jcamp-dup-capped = Bloc { $block } : un nombre de répétitions était trop grand et a été coupé.
import-doubt-jcamp-points-capped = Bloc { $block } : le fichier a plus de points que ce qui est lu ; le reste est laissé de côté.
import-doubt-jcamp-nmr-left-out = { $count } blocs RMN de ce fichier sont laissés de côté (la RMN n'est pas prise en charge).
import-doubt-template-tie = { $chosen } est utilisé, mais { $others } conviennent aussi à ce fichier.
import-doubt-name-check-separator = Le délimiteur
import-doubt-name-check-decimal = Le séparateur décimal
import-doubt-name-check-encoding = L'encodage du texte
import-doubt-name-check-data = Les lignes de données
import-doubt-name-check-points = Le nombre de points
import-doubt-name-check-x-prime = La ligne des temps (x′)
import-doubt-name-check-names = Les noms de colonnes
import-doubt-name-check-names-x-prime = Les noms et les temps sur une ligne
import-doubt-name-check-x-unit = Les unités de X
import-doubt-name-check-y-unit = Les unités de Y
import-doubt-name-check-x-prime-unit = Les unités de x′
import-doubt-name-check-y-name = Le nom des courbes
import-doubt-name-check-sheet-name = Le nom de la feuille
import-doubt-name-check-footer = Les lignes après les données
import-doubt-name-check-comment = Les commentaires
import-doubt-name-text-rows-in-data = Des lignes de texte dans les données
import-doubt-name-several-blocks = Plusieurs blocs de nombres
import-doubt-name-several-blocks-split = Plusieurs blocs, lus comme des tableaux séparés
import-doubt-name-decimal-or-separator = Une virgule qui est peut-être décimale
import-doubt-name-jcamp-npoints = Un nombre de points différent de celui du fichier
import-doubt-name-jcamp-ntuples-not-read = Un tableau NTUPLES qui n'est pas lu
import-doubt-name-jcamp-unreadable-table = Un tableau dans une forme qui n'est pas lue
import-doubt-name-jcamp-bad-lines = Des lignes de données illisibles
import-doubt-name-jcamp-dup-capped = Un nombre de répétitions coupé
import-doubt-name-jcamp-points-capped = Des points laissés de côté
import-doubt-name-jcamp-nmr-left-out = Des blocs RMN laissés de côté
import-doubt-name-template-tie = Deux modèles conviennent : { $names }
import-doubt-name-template-pick = Deux modèles conviennent : { $names }. Vous avez choisi { $chosen }
error-choose-unknown-template = Il n'y a pas de modèle nommé « { $name } »
error-choose-unreadable = Le fichier n'a pas pu être lu : { $detail }
error-choose-no-numbers = Aucune ligne de nombres n'a été trouvée dans le fichier
error-choose-nmr = Ce fichier contient des données RMN, que StokesForge ne lit pas
error-template-save-no-condition = Garder au moins une condition : un modèle sans condition ne serait jamais choisi

## Thèmes de graphique : clic droit, menu Graphique et fenêtre Appliquer un thème (#541)
action-copy-theme = Copier le thème
    .hint = Copie le style de ce graphique pour que Coller le thème et Appliquer un thème puissent l'utiliser
action-paste-theme = Coller le thème
    .hint = Donne le style et les tailles du thème copié aux graphiques sélectionnés, en gardant leurs textes et leurs plages d'axes
action-apply-theme = Appliquer un thème…
    .hint = Choisit un thème et ce qu'il faut en prendre, avec un aperçu
action-save-theme-as = Enregistrer le thème sous…
    .hint = Garde le style de ce graphique sous un nom, pour vous ou pour ce projet
theme-needs-a-graph = Sélectionnez d'abord un graphique
theme-copy-one-graph = Sélectionnez un seul graphique
theme-save-one-graph = Sélectionnez un seul graphique pour enregistrer son thème
theme-nothing-copied = Copiez d'abord un thème
theme-copied-name = Thème copié
status-theme-copied = Thème copié. Utilisez Coller le thème ou Appliquer un thème sur un autre graphique
status-theme-saved = Thème « { $name } » enregistré
theme-apply-title = Appliquer un thème
theme-what-style = Style
    .hint = L'aspect du graphique : fond, polices des titres, axes, légende, courbes et barre de couleurs. Ouvrez la liste pour choisir des parties
theme-what-size = Taille
    .hint = Les tailles des zones de tracé et la disposition des calques
theme-what-texts = Textes
    .hint = Les titres, les titres d'axes, le texte de la légende et le titre de la barre de couleurs
theme-what-axis-ranges = Plages des axes
    .hint = Les limites des axes et leur inversion. Décoché par défaut : les limites dépendent des données
theme-part-background = Fond
    .hint = Les fonds du graphique et des calques
theme-part-title-fonts = Polices des titres
    .hint = Police, taille, couleur, alignement et visibilité des titres
theme-part-axes = Axes
    .hint = Échelle, graduations, grille, miroir et couleurs des graduations
theme-part-legend = Légende
    .hint = L'aspect de la légende, pas sa position ni son texte
theme-part-curves = Courbes
    .hint = Style des lignes et des symboles des courbes et dégradés de couleurs des groupes
theme-part-color-bar = Barre de couleurs
    .hint = L'aspect de la barre de couleurs, pas son contenu ni son titre
theme-preview-before = Avant
theme-preview-after = Après
theme-save-name = Nom
theme-save-name-hint = Nom du thème
theme-save-mine-read-only = Votre fichier de thèmes a été écrit par un StokesForge plus récent et ne peut pas être modifié
theme-save-name-needed = Saisissez un nom pour le thème
theme-mgr-rename = Renommer…
    .hint = Donne un autre nom au thème choisi
theme-mgr-delete = Supprimer
    .hint = Supprime le thème choisi
theme-rename-title = Renommer le thème
theme-rename-verb = Renommer
    .hint = Donne ce nom au thème
theme-delete-title = Supprimer le thème
theme-delete-body = Supprimer le thème « { $name } » ? Cette action est irréversible
theme-delete-verb = Supprimer
    .hint = Supprime définitivement le thème
status-theme-renamed = Thème renommé en « { $name } »
status-theme-deleted = Thème « { $name } » supprimé
error-theme-read-only = Le fichier de thèmes a été écrit par un StokesForge plus récent et ne peut pas être modifié
error-theme-empty-name = Le thème a besoin d'un nom
error-theme-duplicate-name = Un thème de ce nom existe déjà
error-theme-full = Il y a trop de thèmes : supprimez-en un d'abord
error-theme-unknown = Ce thème n'existe plus
error-office-install = Impossible d'installer le module : { $cause }
error-office-remove = Impossible de supprimer le module : { $cause }
error-office-look = Impossible de vérifier le module : { $cause }
error-office-timed-out = LibreOffice n'a pas répondu en 30 secondes
error-theme-not-saved = Les thèmes n'ont pas pu être enregistrés : { $cause }

# Réglages de script (#548)
action-add-script-settings = Ajouter des réglages de script
    .hint = Ajoute des réglages de script avec un exemple commenté, à modifier dans un formulaire
action-import-script-settings = Réglages de script…
    .hint = Lit un fichier TOML dans de nouveaux réglages de script
action-export-script-settings = Exporter…
    .hint = Écrit les réglages dans un fichier TOML, tels qu'ils sont enregistrés
window-kind-script-settings = Réglages de script
settings-tab-form = Formulaire
settings-tab-text = Texte
settings-import-title = Importer des réglages de script
settings-export-title = Exporter des réglages de script
settings-file-filter = Fichier TOML
settings-deleted = Ces réglages de script ont été supprimés
settings-empty = Aucun réglage pour l'instant. Ajoutez une clé dans l'onglet Texte, par exemple iterations = 200
settings-frozen-banner = Le texte a une erreur à la ligne { $line } : { $detail }. Corrigez-la dans l'onglet Texte
settings-text-kept = Le texte est conservé et enregistré. L'onglet Formulaire attend la correction
settings-help-between = Entre { $min } et { $max }
settings-help-at-least = Au moins { $min }
settings-help-at-most = Au plus { $max }
settings-out-of-choices = Ne fait pas partie des choix : { $choices }. Conservé tel quel
settings-out-of-limits = En dehors des limites de ce réglage. Conservé tel quel
settings-array-add = Ajouter une valeur
    .hint = Ajoute une valeur, copie de la dernière
    .disabled = La liste est vide : ajoutez la première valeur dans l'onglet Texte
settings-array-remove = Retirer la valeur
    .hint = Retire cette valeur de la liste
settings-array-read-only = Liste de plusieurs sortes de valeurs : modifiez-la dans l'onglet Texte
settings-refused-date = Saisissez une date comme 2026-11-16
settings-refused-date-time = Saisissez une date et une heure comme 2026-11-16 09:30:00
settings-refused-time = Saisissez une heure comme 09:30:00
settings-refused-date-time-offset = Saisissez une date, une heure et un décalage comme 2026-11-16 09:30:00+01:00
status-settings-exported = Réglages exportés dans { $path }
error-settings-syntax = Ligne { $line } : { $detail }
error-settings-import-invalid = { $path } n'a pas été importé. { $message }
error-settings-import-read = Impossible de lire { $path } : { $cause }
error-settings-import-not-text = Impossible de lire { $path } : ce n'est pas un fichier texte UTF-8
error-settings-too-large = Le texte est trop grand pour des réglages de script (4 Mo au plus)
error-settings-not-found = Aucun réglage nommé { $key }
error-settings-type-mismatch = Le réglage { $key } attend une valeur de type { $expected }, pas { $found }
error-settings-not-a-list = Le réglage { $key } n'est pas une liste d'une seule sorte de valeur
error-settings-no-element = Le réglage { $key } n'a pas cette valeur
error-settings-empty-list = Le réglage { $key } est vide : ajoutez la première valeur dans l'onglet Texte
error-settings-bad-date = Le réglage { $key } n'est pas une date ou une heure valide
error-settings-unsupported = Le réglage { $key } ne peut pas contenir cette valeur

# Exécution d'un fichier de script (#552)
action-run-script-file = Exécuter un fichier de script…
    .hint = Exécute un fichier Python en rendant son dossier importable
script-run-file = Exécuter un fichier…
    .hint = Exécute un fichier Python en rendant son dossier importable. Le texte ci-dessus n'est pas modifié
script-run-again = Exécuter à nouveau
disabled-script-no-file = Exécuter d'abord un fichier
script-run-file-title = Exécuter un fichier de script
script-file-filter = Script Python
script-drop-title = Exécuter le script
script-drop-run = Exécuter
    .hint = Exécute le script maintenant
script-drop-body = Exécuter « { $name } » depuis le dossier { $folder } ?
script-drop-warning = Un script peut modifier le projet et écrire des fichiers sur votre disque. Ce qu'il écrit en dehors du projet ne s'annule pas avec Ctrl+Z. N'exécutez que des scripts de confiance.
error-script-drop-several = Déposez un seul script à la fois. Aucun n'a été exécuté
error-script-drop-import-open = Fermez la fenêtre d'import avant de déposer un script

# Edition d'un objet du document d'un autre programme (#577)
action-update-object = Mettre à jour dans { $document }
    .hint = Renvoie le graphique au document
action-update-object-nameless = Mettre à jour le document
    .hint = Renvoie le graphique au document
window-title-object = { $name } dans { $document } — StokesForge
window-title-object-unsaved = { $name } dans { $document } • — StokesForge
window-title-object-nameless = { $name } dans un document — StokesForge
window-title-object-nameless-unsaved = { $name } dans un document • — StokesForge
disabled-object-edit-add-graphs = Cette fenêtre modifie un graphique d'un document : fermez-la pour ajouter des graphiques à un projet
disabled-object-edit-replace = Cette fenêtre modifie un graphique d'un document : fermez-la pour ouvrir un autre projet
status-object-sending = Envoi du graphique au document
status-object-sending-work = Envoi du graphique au document…
status-object-closing-work = StokesForge se ferme dès que le document a pris le graphique…
status-object-send-stopped = Envoi arrêté. Votre travail reste ici : Ctrl+S le renvoie
status-object-updated = Mis à jour dans { $document }
status-object-updated-nameless = Mis à jour dans le document
status-object-gone = Le document est fermé. Enregistrer sous garde votre travail
error-object-not-ours = Ce n'est pas un objet StokesForge
error-object-no-graph-inside = Cet objet ne contient aucun graphique
error-object-graph-deleted = Le graphique du document a été supprimé : annulez la suppression pour mettre le document à jour
error-object-no-answer = Le document n'a pas répondu à temps. Votre travail reste ici : réessayez
error-object-refused = Le document n'a pas pris la mise à jour : { $cause }
error-object-not-saved = Le document n'a pas gardé la modification. Votre travail reste ici : Ctrl+S réessaie, Enregistrer sous en garde une copie
error-object-save-refused = Le document a refusé d'enregistrer la modification. Votre travail reste ici : Ctrl+S réessaie, Enregistrer sous en garde une copie
error-object-container-busy = Le document est occupé (une boîte de dialogue est peut-être ouverte dans son programme). Votre travail reste ici : Ctrl+S réessaie dès qu'il est libre
error-object-document-closed = Le document a été fermé avant de prendre la modification. Votre travail reste ici : Enregistrer sous en garde une copie
error-object-no-document = L'objet n'est plus dans un document. Votre travail reste ici : Enregistrer sous en garde une copie
error-object-no-picture = L'image du graphique n'a pas pu être faite
error-object-no-file = --edit-object attend le fichier de l'objet
object-unreadable-title = StokesForge
object-unreadable-ok = Fermer

# Tableau de résultats (#564)
results-header-name = Nom
results-header-value = Valeur
results-header-uncertainty = ±
results-details = Détails
    .hint = Affiche toutes les valeurs du calcul, pas seulement les principales
results-copy-all = Tout copier
    .hint = Copie les en-têtes et les valeurs exactes ; se colle comme un tableau dans Excel et Word
results-copy-value = Copier la valeur exacte
    .hint = Copie le nombre seul, sans unité ni incertitude
analysis-input-series = Série : { $name }
analysis-input-range = Plage : de { $from } à { $to }
analysis-results-zone = Résultats

# Analyse : destination des nouvelles colonnes (#631)
analysis-output-destination = Écrire
analysis-output-copy = Copier
analysis-output-after-source = À côté de la colonne source
analysis-output-new-workbook = Nouveau classeur
analysis-output-workbook-hint = Le résultat va dans un nouveau classeur, à côté de sa colonne X. Les copies suivent leur source.
analysis-output-copy-source = { $column }
analysis-output-copy-error = { $column } (erreurs)
analysis-output-copy-reference = { $column } avec son X
disabled-analysis-new-workbook-edit = La destination d'un calcul existant ne peut pas changer.
disabled-analysis-new-workbook-replace = Remplacer les données originales n'écrit aucune nouvelle colonne.
disabled-analysis-new-workbook-no-column = Ce calcul n'écrit aucune colonne.

# Analysis: the Columns list of the Output block (#631)
analysis-columns-title = Colonnes de résultat
analysis-columns-main-tip = Cette colonne est toujours écrite
analysis-column-fit = Ajustement
analysis-column-corrected = Courbe corrigée
analysis-column-smoothed = Courbe lissée
analysis-column-deconvolved = Courbe déconvoluée
analysis-column-baseline = Ligne de base
analysis-column-cumulative = Intégrale cumulée
analysis-column-normalized = Intégrale normalisée
analysis-column-residuals = Résidus
analysis-column-peaks = Pics
    .hint = Une colonne par pic
analysis-column-background = Fond
analysis-column-peaks-sum = Somme des pics
analysis-column-exponentials = Exponentielles
    .hint = Une colonne par exponentielle, convoluée avec la réponse instrumentale

# Thèmes de graphique faits de parties (#635)
themes-part-colours = Couleurs
    .hint = Toutes les couleurs du graphique sauf les courbes : fonds, textes, échelles, légende
themes-part-fonts = Polices
    .hint = Police, taille et visibilité des textes
themes-part-axes = Axes
    .hint = Échelles, graduations, grille et aspect de la barre de couleurs
themes-part-legend = Légende
    .hint = L'aspect de la légende, pas sa position ni son texte
themes-part-curves = Courbes
    .hint = Styles de trait et de marqueur et couleurs des courbes
themes-part-size = Taille
    .hint = Taille du graphique sur la page et sa disposition
themes-parts-none = rien
themes-group-file = Dans ce fichier
themes-group-user = Utilisateur
themes-group-default = Par défaut
themes-replace-question = Remplacer « { $name } » ? Seules ces parties changent : { $parts }
status-theme-applied = Thème « { $name } » appliqué
status-theme-default-set = Le thème « { $name } » est maintenant celui des nouveaux graphiques
status-theme-default-cleared = Les nouveaux graphiques ne démarrent plus avec un thème
error-theme-software = Un thème logiciel garde son nom
error-theme-no-part = Cochez au moins une partie à enregistrer
themes-part-changes = { $part } : va changer
themes-part-same = { $part } : déjà identique
themes-rename-disabled = Un thème par défaut garde son nom
themes-delete-software = Un thème par défaut ne peut pas être supprimé
status-theme-library-read-only = Le fichier des thèmes utilisateur est en lecture seule : le thème est gardé dans ce fichier seulement

# La fenêtre Appliquer un thème, l'onglet Thème et la fenêtre d'enregistrement (#635)
themes-apply-verb = { $count ->
    [0] Appliquer à 0 graphique
    [one] Appliquer à 1 graphique
   *[other] Appliquer à { $count } graphiques
}
    .hint = Une seule étape d'annulation. Les retouches à la main dans les parties du thème sont remplacées
    .disabled = Cochez les graphiques à modifier
themes-graphs = Graphiques
themes-tick-none = Aucun
themes-tick-none-hint = Décocher tous les graphiques
themes-tick-using = Cocher les graphiques qui utilisent { $name }
    .hint = Cocher tous les graphiques qui suivent { $name }
themes-no-theme = Aucun thème
themes-graph-line = { $graph } · { $theme }
themes-edits = { $count ->
    [one] 1 retouche
   *[other] { $count } retouches
}
themes-edits-replaced = { $count ->
    [one] 1 retouche remplacée : { $parts }
   *[other] { $count } retouches remplacées : { $parts }
}
themes-preview-on = Aperçu sur { $graph }
themes-preview-no-change = Aucun changement sur { $graph }
themes-preview-tick = Cochez un graphique pour voir le thème dessus
themes-sets = Définit : { $parts }
themes-leaves = Ne touche pas : { $parts }
themes-set-default = Définir par défaut
    .hint = Les nouveaux graphiques démarrent avec ce thème
    .disabled = Déjà le thème par défaut des nouveaux graphiques
themes-save-graph-as = Enregistrer { $graph } comme thème…
    .hint = Garder des parties de ce graphique dans ce thème, ou dans un nouveau
    .disabled = Cochez d'abord un graphique
themes-save-graph-generic = Enregistrer le graphique comme thème…
themes-delete-file = Les graphiques gardent leur aspect et passent à Aucun thème
themes-delete-user = Demande d'abord : il est retiré pour tous vos fichiers
themes-tile-graphs = { $count ->
    [0] 0 graphique
    [one] 1 graphique
   *[other] { $count } graphiques
}
themes-tile-origin = { $origin } · { $count }
themes-name-origin = { $name } · { $origin }
themes-default-star = ★ Par défaut pour les nouveaux graphiques
themes-group-empty = Aucun
themes-tab-theme = Thème : { $name }
themes-tab-edits = · { $count ->
    [one] 1 retouche à la main
   *[other] { $count } retouches à la main
} : { $parts }
themes-tab-revert = Revenir à { $name }
    .hint = Remettre les valeurs du thème là où vous les avez changées
themes-tab-none = Aucun thème
themes-tab-none-hint = Ce graphique ne suit aucun thème. Cliquez sur l'un d'eux ci-dessous
themes-manage = Gérer les thèmes…
    .hint = Ouvrir Appliquer un thème : renommer, supprimer, appliquer à plusieurs graphiques
themes-save-title = Enregistrer { $graph } comme thème
themes-save-field = Thème
themes-save-field-hint = Nom existant ou nouveau
themes-save-existing = Noms existants
themes-save-parts = Parties
themes-save-verb = Enregistrer
    .hint = Garder les parties cochées de ce graphique dans le thème
themes-replace-verb = Remplacer
    .hint = Garder les parties cochées de ce graphique dans le thème
themes-save-reason-name = Donnez un nom au thème
themes-save-reason-parts = Cochez au moins une partie
themes-save-new = Nouveau thème dans Utilisateur avec : { $parts }
themes-save-default-note = Les thèmes par défaut ne changent jamais : ceci enregistre votre propre « { $name } » dans Utilisateur
themes-save-default-stays = Le thème par défaut « { $name } » reste tel quel
themes-save-file-note = La copie de ce fichier est remplacée aussi
themes-untouched = Reste intact : { $parts }
themes-nothing-differs = Rien ne diffère de ce que le thème contient déjà
themes-preview-unavailable = Aperçu indisponible
themes-name-default = ★ { $name }
themes-variant-numbered = { $theme } { $number }
themes-variant-look = Aspect de { $graph }
themes-delete-variant = Cet aspect appartient à ses graphiques : revenez au thème pour le retirer

# Fenêtre de l'ajustement par combinaison linéaire (#644)
action-analysis-combination = Ajustement par combinaison linéaire…
    .hint = Ajuste la courbe par une somme pondérée de courbes de référence mesurées
analysis-recent-combination = Ajustement par combinaison linéaire
analysis-issue-needs-references = Choisissez au moins une référence
analysis-column-references = Références pondérées
    .hint = Une colonne par référence, multipliée par son poids
analysis-combination-reference-row = Référence { $index }
analysis-combination-add = + Ajouter une référence
    .hint = Ajoute une colonne de référence ; Ctrl+clic sur des colonnes dans Choisir dans un classeur en sélectionne plusieurs, à utiliser d'un coup
analysis-combination-remove-disabled = Une combinaison linéaire demande au moins une référence
analysis-combination-non-negative = Poids positifs ou nuls
    .hint = Garde chaque poids à 0 ou plus ; un poids maintenu à 0 n'a pas d'erreur
disabled-analysis-reference-limit = Une combinaison linéaire prend au plus { $max } références
analysis-pick-refused-reference-used = Cette colonne est déjà une référence de ce calcul
analysis-pick-refused-reference-limit = Une combinaison linéaire prend au plus { $max } références
analysis-pick-prompt-references = Référence { $index } : cliquez une colonne, Maj+clic ou glissez pour une plage, Ctrl+clic pour en sélectionner plusieurs
analysis-pick-escape-done = Échap pour terminer
analysis-pick-use-many = Utiliser ces colonnes
analysis-pick-selected-count = { $count } colonnes
analysis-reference-line-numbered = Référence { $index } : { $reference }
analysis-reference-weight = { $weight } — { $reference }
