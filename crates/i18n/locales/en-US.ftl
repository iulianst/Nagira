# Nagira's English messages, the source catalog. Each id is the `Message` variant's id in
# crates/i18n/src/lib.rs. Every catalog must define every id; the tests check it.

save = Save
discard = Discard
overwrite = Overwrite
reload-from-disk = Reload from disk
cancel = Cancel
unsaved-question = Save the changes to { $name }?
changed-question = { $name } changed on disk while it has unsaved edits.
changed-again-question = { $name } changed again on disk.

mode-read = Read
mode-source = Source Edit
mode-edit = Edit
edit-modes = Ways to edit

window-title = Nagira — { $path }

settings = Settings
close-settings = Close settings
theme = Theme
accent = Accent
theme-light = Light
theme-auto = Auto
theme-dark = Dark
accent-system = System
accent-blue = Blue
accent-purple = Purple
accent-pink = Pink
accent-orange = Orange
accent-green = Green
accent-graphite = Graphite
accent-label = { $accent } accent

hide-file-panel = Hide file panel
show-file-panel = Show file panel
open-file = Open file
unsaved-changes = Unsaved changes

cut = Cut
copy = Copy
paste = Paste
select-all = Select All
undo = Undo
redo = Redo
undo-steps = Undo several steps
redo-steps = Redo several steps
step-typing = Typing
step-deletion = Deletion
step-line-break = New line
step-paste = Paste
step-cut = Cut
step-indent = Indent
step-task-box = Task box
step-move = Move text
step-other = Other edit

bold = Bold
italic = Italic
strikethrough = Strikethrough
inline-code = Inline code
link = Link
edit-link = Edit link
paragraph = Paragraph
heading = Heading
heading-level = Heading { $level }
bulleted-list = Bulleted list
numbered-list = Numbered list
task-list = Task list
quote = Quote
code-block = Code block
block-type = Block type: { $type }
other-block = Other
format = Format
numbering = Numbering
restart-numbering = Restart at 1
continue-numbering = Continue numbering
code-language = Language of the code
copy-code = Copy code
copied = Copied
table = Table
insert-table = Insert table
row-above = Insert row above
row-below = Insert row below
column-left = Insert column left
column-right = Insert column right
delete-row = Delete row
delete-column = Delete column
delete-table = Delete table
table-row = Table row
table-column = Table column
link-text = Text
link-address = Address
link-address-fixed = A definition in the document sets this address.
form-refused = Markdown cannot write this text here.
apply = Apply

close = Close
minimize = Minimize
maximize = Maximize
restore = Restore
context-menu = Context menu

language = Language
language-system = System default
web-images = Images from the web
web-images-note = Loading an image tells its server your internet address, and that you opened the document.
on = On
off = Off

save-failed = Couldn't save the file.
open-failed = Couldn't open the file.
own-files-failed = Couldn't read or save Nagira's own files.
ok = OK

address-failed = Couldn't open the address.
only-markdown = Nagira opens only Markdown files.
other-computer = Nagira does not follow links to other computers or devices.
address-kind = Nagira does not open this kind of address.
site-name = Nagira does not open sites with unusual characters in their name.
file-not-found = The file was not found.
heading-not-found = The heading was not found.
no-folder = This document has no folder to start from.
open-link = Open link
copy-link-address = Copy link address

diagram = Diagram
diagram-type = Nagira cannot draw this type of diagram: { $type }.
diagram-too-large = This diagram is too large to draw.
diagram-line = Line { $line } of this diagram cannot be read.
diagram-failed = This diagram cannot be drawn.
empty-flowchart = Empty flowchart
empty-diagram = Empty diagram
show-in-source = Show in Source Edit
delete-diagram = Delete diagram

formula = Formula
formula-refused = These signs cannot be written in this place.
formula-failed = This formula cannot be drawn.
box-numerator = Numerator
box-denominator = Denominator
box-power = Power
box-index = Index
box-root = Root
box-root-index = Index of the root
box-above = Above
box-below = Below
box-brackets = Brackets
box-text = Text
box-group = Group
box-cell = Row { $row }, column { $column }
add-box = Add box
delete-element = Delete element
new-box = New box
delete-box = Delete box
delete-arrow = Delete arrow
deleted-box = Deleted box { $name }.
deleted-arrow = Deleted arrow { $from } to { $to }.
diagram-source-only = This diagram can only be changed in Source Edit.
delete-refused = This can only be deleted in Source Edit.
arrows-counted = Arrows cannot be added or deleted while a line of this diagram is not understood.
text-refused = This text cannot be written in a flowchart.
new-box-refused = A new box can only be added to this diagram in Source Edit.
grows-too-large = This would make the diagram too large.
lines-not-shown =
    { $count ->
        [one] { $count } line is not shown.
       *[other] { $count } lines are not shown.
    }
flowchart-name =
    Flowchart, { $boxes ->
        [one] { $boxes } box
       *[other] { $boxes } boxes
    }, { $arrows ->
        [one] { $arrows } arrow
       *[other] { $arrows } arrows
    }
enter-edits = Enter edits it.
box-name = Box { $name }
box-place = { $number } of { $count }.
arrows-to =
    { $count ->
        [one] Arrow to { $names }.
       *[other] Arrows to { $names }.
    }
arrow-name = Arrow { $from } to { $to }
