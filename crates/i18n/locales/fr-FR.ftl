# Messages de Nagira en français (France). Chaque id est l’id de la variante de `Message` dans
# crates/i18n/src/lib.rs. Chaque catalogue doit définir tous les ids ; les tests le vérifient.

save = Enregistrer
discard = Ignorer
overwrite = Écraser
reload-from-disk = Recharger depuis le disque
cancel = Annuler
unsaved-question = Enregistrer les modifications apportées à { $name } ?
changed-question = { $name } a été modifié sur le disque alors qu’il contient des modifications non enregistrées.
changed-again-question = { $name } a de nouveau été modifié sur le disque.

mode-read = Lecture
mode-source = Édition du code source
mode-edit = Édition
edit-modes = Façons de modifier

window-title = Nagira — { $path }

settings = Paramètres
close-settings = Fermer les paramètres
theme = Thème
accent = Couleur d’accentuation
theme-light = Clair
theme-auto = Automatique
theme-dark = Sombre
accent-system = Système
accent-blue = Bleu
accent-purple = Violet
accent-pink = Rose
accent-orange = Orange
accent-green = Vert
accent-graphite = Graphite
accent-label = Couleur d’accentuation : { $accent }

hide-file-panel = Masquer le panneau des fichiers
show-file-panel = Afficher le panneau des fichiers
open-file = Ouvrir un fichier
unsaved-changes = Modifications non enregistrées

cut = Couper
copy = Copier
paste = Coller
select-all = Tout sélectionner
undo = Annuler
redo = Rétablir
undo-steps = Annuler plusieurs étapes
redo-steps = Rétablir plusieurs étapes
step-typing = Saisie
step-deletion = Suppression
step-line-break = Nouvelle ligne
step-paste = Coller
step-cut = Couper
step-indent = Retrait
step-task-box = Case de tâche
step-move = Déplacement de texte
step-other = Autre modification

bold = Gras
italic = Italique
strikethrough = Barré
inline-code = Code en ligne
link = Lien
edit-link = Modifier le lien
paragraph = Paragraphe
heading = Titre
heading-level = Titre { $level }
bulleted-list = Liste à puces
numbered-list = Liste numérotée
task-list = Liste de tâches
quote = Citation
code-block = Bloc de code
block-type = Type de bloc : { $type }
other-block = Autre
format = Mise en forme
numbering = Numérotation
restart-numbering = Recommencer à 1
continue-numbering = Continuer la numérotation
code-language = Langage du code
copy-code = Copier le code
copied = Copié
table = Tableau
insert-table = Insérer un tableau
row-above = Insérer une ligne au-dessus
row-below = Insérer une ligne en dessous
column-left = Insérer une colonne à gauche
column-right = Insérer une colonne à droite
delete-row = Supprimer la ligne
delete-column = Supprimer la colonne
delete-table = Supprimer le tableau
table-row = Ligne de tableau
table-column = Colonne de tableau
link-text = Texte
link-address = Adresse
link-address-fixed = Une définition du document fixe cette adresse.
form-refused = Markdown ne peut pas écrire ce texte ici.
apply = Appliquer

close = Fermer
minimize = Réduire
maximize = Agrandir
restore = Restaurer
context-menu = Menu contextuel

language = Langue
language-system = Par défaut du système
web-images = Images du web
web-images-note = Charger une image indique à son serveur votre adresse Internet et l’ouverture du document.
on = Activé
off = Désactivé

save-failed = Impossible d’enregistrer le fichier.
open-failed = Impossible d’ouvrir le fichier.
own-files-failed = Impossible de lire ou d’enregistrer les fichiers propres à Nagira.
ok = OK

address-failed = Impossible d’ouvrir l’adresse.
only-markdown = Nagira n’ouvre que les fichiers Markdown.
other-computer = Nagira ne suit pas les liens vers d’autres ordinateurs ou appareils.
address-kind = Nagira n’ouvre pas ce type d’adresse.
site-name = Nagira n’ouvre pas les sites dont le nom contient des caractères inhabituels.
file-not-found = Le fichier est introuvable.
heading-not-found = Le titre est introuvable.
no-folder = Ce document n’a pas de dossier de départ.
open-link = Ouvrir le lien
copy-link-address = Copier l’adresse du lien

diagram = Diagramme
diagram-type = Nagira ne sait pas dessiner ce type de diagramme : { $type }.
diagram-too-large = Ce diagramme est trop grand pour être dessiné.
diagram-line = La ligne { $line } de ce diagramme est incompréhensible.
diagram-failed = Ce diagramme ne peut pas être dessiné.
empty-flowchart = Organigramme vide
empty-diagram = Diagramme vide
show-in-source = Afficher dans Édition du code source
delete-diagram = Supprimer le diagramme

formula = Formule
formula-refused = Ces signes ne peuvent pas être écrits à cet endroit.
formula-failed = Cette formule ne peut pas être dessinée.
box-numerator = Numérateur
box-denominator = Dénominateur
box-power = Puissance
box-index = Indice
box-root = Racine
box-root-index = Indice de la racine
box-above = Au-dessus
box-below = Au-dessous
box-brackets = Parenthèses
box-text = Texte
box-group = Groupe
box-cell = Ligne { $row }, colonne { $column }
add-box = Ajouter une boîte
delete-element = Supprimer l’élément
new-box = Nouvelle boîte
delete-box = Supprimer la boîte
delete-arrow = Supprimer la flèche
deleted-box = Boîte { $name } supprimée.
deleted-arrow = Flèche de { $from } vers { $to } supprimée.
diagram-source-only = Ce diagramme ne peut être modifié que dans Édition du code source.
delete-refused = Cet élément ne peut être supprimé que dans Édition du code source.
arrows-counted = Impossible d’ajouter ou de supprimer des flèches tant qu’une ligne de ce diagramme n’est pas comprise.
text-refused = Ce texte ne peut pas être écrit dans un organigramme.
new-box-refused = Une nouvelle boîte ne peut être ajoutée à ce diagramme que dans Édition du code source.
grows-too-large = Cela rendrait le diagramme trop grand.
lines-not-shown =
    { $count ->
        [one] { $count } ligne n’est pas affichée.
       *[other] { $count } lignes ne sont pas affichées.
    }
flowchart-name =
    Organigramme, { $boxes ->
        [one] { $boxes } boîte
       *[other] { $boxes } boîtes
    }, { $arrows ->
        [one] { $arrows } flèche
       *[other] { $arrows } flèches
    }
enter-edits = Entrée pour le modifier.
box-name = Boîte { $name }
box-place = { $number } sur { $count }.
arrows-to =
    { $count ->
        [one] Flèche vers { $names }.
       *[other] Flèches vers { $names }.
    }
arrow-name = Flèche de { $from } vers { $to }
