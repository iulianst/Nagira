# Mensajes de Nagira en español (España). Cada id es el id de la variante de `Message` en
# crates/i18n/src/lib.rs. Todos los catálogos deben definir todos los ids; los tests lo comprueban.

save = Guardar
discard = Descartar
overwrite = Sobrescribir
reload-from-disk = Volver a cargar desde el disco
cancel = Cancelar
unsaved-question = ¿Guardar los cambios en { $name }?
changed-question = { $name } ha cambiado en el disco mientras tenía cambios sin guardar.
changed-again-question = { $name } ha vuelto a cambiar en el disco.

mode-read = Lectura
mode-source = Edición de código fuente
mode-edit = Edición
edit-modes = Formas de editar

window-title = Nagira — { $path }

settings = Ajustes
close-settings = Cerrar ajustes
theme = Tema
accent = Color de énfasis
theme-light = Claro
theme-auto = Automático
theme-dark = Oscuro
accent-system = Sistema
accent-blue = Azul
accent-purple = Morado
accent-pink = Rosa
accent-orange = Naranja
accent-green = Verde
accent-graphite = Grafito
accent-label = Color de énfasis: { $accent }

hide-file-panel = Ocultar panel de archivos
show-file-panel = Mostrar panel de archivos
open-file = Abrir archivo
unsaved-changes = Cambios sin guardar

cut = Cortar
copy = Copiar
paste = Pegar
select-all = Seleccionar todo
undo = Deshacer
redo = Rehacer
undo-steps = Deshacer varios pasos
redo-steps = Rehacer varios pasos
step-typing = Escritura
step-deletion = Eliminación
step-line-break = Línea nueva
step-paste = Pegar
step-cut = Cortar
step-indent = Sangría
step-task-box = Casilla de tarea
step-move = Mover texto
step-other = Otro cambio

bold = Negrita
italic = Cursiva
strikethrough = Tachado
inline-code = Código en línea
link = Enlace
edit-link = Editar enlace
paragraph = Párrafo
heading = Encabezado
heading-level = Encabezado { $level }
bulleted-list = Lista con viñetas
numbered-list = Lista numerada
task-list = Lista de tareas
quote = Cita
code-block = Bloque de código
block-type = Tipo de bloque: { $type }
other-block = Otro
format = Formato
numbering = Numeración
restart-numbering = Reiniciar en 1
continue-numbering = Continuar la numeración
code-language = Lenguaje del código
copy-code = Copiar el código
copied = Copiado
table = Tabla
insert-table = Insertar tabla
row-above = Insertar fila arriba
row-below = Insertar fila abajo
column-left = Insertar columna a la izquierda
column-right = Insertar columna a la derecha
delete-row = Eliminar fila
delete-column = Eliminar columna
delete-table = Eliminar tabla
table-row = Fila de tabla
table-column = Columna de tabla
link-text = Texto
link-address = Dirección
link-address-fixed = Una definición del documento fija esta dirección.
form-refused = Markdown no puede escribir este texto aquí.
apply = Aplicar

close = Cerrar
minimize = Minimizar
maximize = Maximizar
restore = Restaurar
context-menu = Menú contextual

language = Idioma
language-system = Predeterminado del sistema
web-images = Imágenes de la web
web-images-note = Al cargar una imagen, su servidor conoce tu dirección de internet y que has abierto el documento.
on = Activado
off = Desactivado

save-failed = No se ha podido guardar el archivo.
open-failed = No se ha podido abrir el archivo.
own-files-failed = No se han podido leer o guardar los archivos propios de Nagira.
ok = Aceptar

address-failed = No se ha podido abrir la dirección.
only-markdown = Nagira solo abre archivos Markdown.
other-computer = Nagira no sigue enlaces a otros ordenadores o dispositivos.
address-kind = Nagira no abre este tipo de dirección.
site-name = Nagira no abre sitios con caracteres inusuales en su nombre.
file-not-found = No se ha encontrado el archivo.
heading-not-found = No se ha encontrado el encabezado.
no-folder = Este documento no tiene una carpeta de partida.
open-link = Abrir enlace
copy-link-address = Copiar dirección del enlace

diagram = Diagrama
diagram-type = Nagira no puede dibujar este tipo de diagrama: { $type }.
diagram-too-large = Este diagrama es demasiado grande para dibujarlo.
diagram-line = No se entiende la línea { $line } de este diagrama.
diagram-failed = Este diagrama no se puede dibujar.
empty-flowchart = Diagrama de flujo vacío
empty-diagram = Diagrama vacío
show-in-source = Mostrar en Edición de código fuente
delete-diagram = Eliminar diagrama

formula = Fórmula
formula-refused = Estos signos no se pueden escribir en este lugar.
formula-failed = Esta fórmula no se puede dibujar.
box-numerator = Numerador
box-denominator = Denominador
box-power = Potencia
box-index = Subíndice
box-root = Raíz
box-root-index = Índice de la raíz
box-above = Encima
box-below = Debajo
box-brackets = Paréntesis
box-text = Texto
box-group = Grupo
box-cell = Fila { $row }, columna { $column }
add-box = Añadir cuadro
delete-element = Eliminar elemento
new-box = Cuadro nuevo
delete-box = Eliminar cuadro
delete-arrow = Eliminar flecha
deleted-box = Se eliminó el cuadro { $name }.
deleted-arrow = Se eliminó la flecha de { $from } a { $to }.
diagram-source-only = Este diagrama solo se puede cambiar en Edición de código fuente.
delete-refused = Esto solo se puede eliminar en Edición de código fuente.
arrows-counted = No se pueden añadir ni eliminar flechas mientras no se entienda una línea de este diagrama.
text-refused = Este texto no se puede escribir en un diagrama de flujo.
new-box-refused = Solo se puede añadir un cuadro nuevo a este diagrama en Edición de código fuente.
grows-too-large = Esto haría que el diagrama fuera demasiado grande.
lines-not-shown =
    { $count ->
        [one] { $count } línea no se muestra.
       *[other] { $count } líneas no se muestran.
    }
flowchart-name =
    Diagrama de flujo, { $boxes ->
        [one] { $boxes } cuadro
       *[other] { $boxes } cuadros
    }, { $arrows ->
        [one] { $arrows } flecha
       *[other] { $arrows } flechas
    }
enter-edits = Intro para editarlo.
box-name = Cuadro { $name }
box-place = { $number } de { $count }.
arrows-to =
    { $count ->
        [one] Flecha a { $names }.
       *[other] Flechas a { $names }.
    }
arrow-name = Flecha de { $from } a { $to }
