# Verdant — Spanish

app-name = Verdant

week-title = Semana { $number }
week-range-same-month = { $start } – { $end } de { $month }
week-range-two-months = { $startDay } de { $startMonth } – { $endDay } de { $endMonth }
week-summary-title = Esta semana
week-hint = Elige un huerto para abrir su día.

week-kept-none = Aún no hay nada fijado. Una misión basta.
week-kept-one = Una misión clave mantenida. Deja libre la tarde de mañana.
week-kept-many = { $count ->
    [one] Una misión clave mantenida. La semana aún tiene espacio.
   *[other] { $count } misiones clave mantenidas. La semana aún tiene espacio.
  }
week-kept-and-closed = { $kept ->
    [one] Una misión clave mantenida y
   *[other] { $kept } misiones clave mantenidas y
  } { $closed ->
    [one] un día cerrado.
   *[other] { $closed } días cerrados.
  } El descanso es parte del plan.

guardian-nothing-yet = Nada que observar todavía.
guardian-day-closed = El día está cerrado. Nada más te necesita.
guardian-day-quiet = Nada necesita tu atención.
guardian-unplanned = { $count ->
    [one] Un bloque no planificado. También cuenta.
   *[other] { $count } bloques no planificados. El plan se dobló; no se rompió.
  }
guardian-drift = { $count ->
    [one] Un bloque se desvió del plan. El resto del día sigue siendo tuyo.
   *[other] { $count } bloques se desviaron del plan. El resto del día sigue siendo tuyo.
  }
guardian-mixed = { $drift ->
    [one] Un bloque se desvió
   *[other] { $drift } bloques se desviaron
  } y { $unplanned ->
    [one] uno llegó sin planificar.
   *[other] { $unplanned } llegaron sin planificar.
  } Mantén la próxima hora pequeña.
guardian-empty = Tranquilo por ahora. Nada necesita tu atención.
guardian-card-title = Una sugerencia amable
guardian-accept = Hazlo
guardian-dismiss = Ahora no
guardian-mute = Silenciar hoy
guardian-close = Cerrar
guardian-rule-break = Llevas un rato trabajando. Diez minutos de pausa vendrían bien.
guardian-rule-shutdown-time = La ventana del día terminó. Ciérralo y deja que mañana empiece limpio.
guardian-rule-unclosed-day = Ayer nunca se cerró. Cerrarlo mantiene tus planes honestos.
guardian-rule-overload = Hoy está casi todo planificado. Mover el bloque abierto más pequeño a mañana deja espacio para respirar.
guardian-rule-no-buffer = Quedan menos de treinta minutos de margen. Mover un bloque a mañana los protege.
guardian-rule-unmarked-block = Un bloque planificado terminó hace un rato y sigue sin marcar. Márcalo como hecho si ocurrió.
guardian-rule-task-too-big = Una misión es más larga que el mayor hueco libre que queda hoy. Planifica la parte que cabe o divídela.
guardian-rule-backlog-bloat = El backlog ha pasado de una docena de elementos. Una breve poda lo mantiene útil.
guardian-rule-drift = El día se ha desviado del plan varias veces. Desplaza lo que queda para que empiece ahora.

day-title = { $weekday } { $day }
day-subtitle = { $month } · Semana { $week }
day-plan-label = Plan
day-plan-hint = Lo que pretendías
day-actual-label = Real
day-actual-hint = Lo que pasó
day-zoom-level = { $percent } %
day-drawer-close = Cerrar

drawer-backlog = Pendientes
drawer-shutdown = Cierre
drawer-guardian = Guardián
drawer-backlog-hint = Elige una misión para planificarla.
drawer-shutdown-hint = Cerrar mantiene las misiones sin terminar en pendientes.
drawer-guardian-hint = { $name } habla solo cuando se lo pides.
drawer-shutdown-closed = El día está cerrado. Lo de mañana puede esperar.
drawer-shutdown-open = El día se cierra aquí, no a medianoche. Las misiones sin terminar siguen en pendientes.
drawer-shutdown-action = Cerrar el día

shutdown-title = Cerrar el día
shutdown-summary-none = Nada quedó a medias.
shutdown-summary-one = Un bloque quedó a medias.
shutdown-summary-many = { $count ->
    [one] Un bloque quedó a medias.
   *[other] { $count } bloques quedaron a medias.
  }
shutdown-note-label = Una línea para mañana
shutdown-note-placeholder = ¿Qué debe recordar mañana?
shutdown-policy-move = Mover a mañana
shutdown-policy-drop = Descartarlos
shutdown-policy-keep = Dejarlos

draft-pending = El plan de mañana espera. Confírmalo cuando quieras.
draft-confirm = Confirmar plan
draft-edit = Editar primero

keystone-label = Misión clave
keystone-fallback = Misión clave
buffer-label = Margen
day-tab = Día
garden-tab = Jardín

block-untitled = Bloque sin título
task-meta-idea = Sin estimación · Idea
task-meta-mission = { $duration } · { $lane }
task-meta-mission-no-lane = { $duration }

duration-zero = 0
duration-minutes = { $minutes } min
duration-hours = { $hours } h
duration-hours-minutes = { $hours } h { $minutes } min
percent = { $value } %

lane-focus = Enfoque
lane-shallow = Ligero
lane-rest = Descanso

backlog-promote = Promover
backlog-plan = Planificar
backlog-keystone = Misión clave
backlog-done = Hecha
backlog-drop = Descartar

drawer-capture-placeholder = Captura una idea
drawer-capture-add = Añadir
drawer-new-block = Nuevo bloque
day-shift-label = Mover el plan
day-shift-earlier = 15 min antes
day-shift-later = 15 min después
palette-heading = Comando
palette-hint = add "review PR" 30m tomorrow · export day · move block 3 to 15:00
palette-placeholder = Escribe un comando
palette-action = Ejecutar
palette-close = Cerrar
palette-error-empty = Escribe un comando, como add "review PR" 30m tomorrow.
palette-error-command = Verdant aún no conoce ese comando.
palette-error-title = Pon el título entre comillas.
palette-error-quote = Cierra el título con una comilla.
palette-error-duration = Añade una duración, como 30m o 1h.
palette-error-invalid-duration = Esa duración no cabe en el día. Prueba 30m o 1h.
palette-error-time = Usa una hora entre 00:00 y 24:00.
palette-error-block = Usa un número de bloque, como move block 3 to 15:00.
palette-error-task = Usa un número del backlog, como done mission 2.
palette-error-trailing = Ese comando tiene palabras que Verdant no entiende.

export-notes = Notas
export-week-title = Semana { $number } · { $year }
export-week-empty = Esta semana no tiene nada registrado.
export-month-title = { $month } de { $year }
export-month-empty = Este mes no tiene nada registrado.
export-range-title = { $start } – { $end }
export-range-empty = Este intervalo no tiene nada registrado.
export-date = { $day } de { $month } de { $year }
export-no-plan = No hay bloques planificados.
export-no-actual = No hay tiempo registrado.
export-unplanned-tag = (sin planificar)
export-buffer = Margen: { $duration }
export-breaks = Descansos: { $duration }
export-unplanned = Sin planificar: { $duration }
export-closed = Cerrado a las { $time }
export-closing-note = Nota de cierre
export-saved = Guardado en { $path }
export-failed = No se pudo guardar la exportación: { $reason }
shortcuts-heading = Teclado
shortcuts-hint = Pulsa ? otra vez para cerrar
shortcuts-palette = Paleta de comandos
shortcuts-sheet = Mostrar esta hoja
shortcuts-new-block = Nuevo bloque
shortcuts-backlog = Pendientes
shortcuts-shutdown = Cierre
shortcuts-guardian = Guardián
shortcuts-zoom = Acercar o alejar
shortcuts-zoom-reset = Restablecer zoom
shortcuts-escape = Cerrar un panel
shortcuts-tab = Pasar entre campos
shortcuts-nudge = Mover bloque 15 minutos
shortcuts-close = Cerrar

promotion-title = Conviértela en misión
promotion-confirm = Crear misión
promotion-cancel = Cancelar

editor-new-title = Nuevo bloque
editor-edit-title = Bloque
editor-title-placeholder = ¿Para qué es este bloque?
block-kind-plan = Plan
block-kind-actual = Real
editor-save-plan = Planificar bloque
editor-save-actual = Registrar real
editor-start-label = Inicio
editor-duration-label = Duración
editor-cancel = Cancelar
editor-back = Volver
editor-actual-label = Intervalo real
editor-end-label = Fin
editor-record-actual = Registrar real
editor-update-actual = Actualizar real

block-meta = { $time } · { $lane } · { $state }
block-start-now = Empezar ahora
block-stop-now = Parar ahora
block-move-earlier = 15 min antes
block-move-later = 15 min después
block-longer = 15 min más
block-shorter = 15 min menos
block-mark-done = Marcar hecho
block-drop = Descartar
block-state-planned = Planificado
block-state-active = Grabando
block-state-recorded = Registrado
block-state-done = Hecho
block-state-dropped = Descartado
block-state-moved = Movido

error-overlap = Ese bloque se solapa con otro.
error-invalid-interval = Ese intervalo no cabe en el día.
error-day-closed = El día está cerrado.
error-task-not-found = Esa misión ya no está abierta.
error-task-not-mission = Primero promueve la idea.
error-task-not-idea = Ya es una misión.
error-day-not-found = No se pudo abrir ese día.
error-block-not-found = Ese bloque ya no está.
error-suggestion-not-found = Esa sugerencia ya está resuelta.
error-block-not-started = Empieza el bloque antes de pararlo.
error-block-finished = Ese bloque ya está terminado.
error-empty-title = Escribe un título primero.
error-invalid-estimate = Elige una estimación mayor que cero.
error-store = No se pudo actualizar el almacén.
startup-store-locked = Verdant ya está abierto en otra ventana. Ciérrala e inténtalo de nuevo.
startup-store-error = Verdant no pudo abrir su almacén: { $reason }

weekday-0 = lun
weekday-1 = mar
weekday-2 = mié
weekday-3 = jue
weekday-4 = vie
weekday-5 = sáb
weekday-6 = dom

month-1 = enero
month-2 = febrero
month-3 = marzo
month-4 = abril
month-5 = mayo
month-6 = junio
month-7 = julio
month-8 = agosto
month-9 = septiembre
month-10 = octubre
month-11 = noviembre
month-12 = diciembre

# First run

onboarding-progress = Paso { $step } de 3
onboarding-next = Continuar
onboarding-back = Atrás
onboarding-finish = Empezar el día

onboarding-window-title = ¿Cuándo empieza tu día?
onboarding-window-body = Verdant usa esta franja como ventana de trabajo del día. El tiempo fuera de ella queda sin planificar.
onboarding-window-label = Ventana del día
onboarding-start = Inicio
onboarding-end = Fin
onboarding-duration = { $duration } disponibles

onboarding-keystone-title = Elige una misión clave
onboarding-keystone-body = Una misión clave es la que haría que el día mereciera la pena aunque fuera lo único que terminaras.
onboarding-keystone-label = Misión clave de hoy
onboarding-keystone-placeholder = Escribir la propuesta
onboarding-keystone-hint = Una misión, no una lista. Puedes cambiarla después.

onboarding-mission-title = Planta una primera misión
onboarding-mission-body = Una misión es un trabajo concreto con una estimación. Espera en el backlog hasta que le planifiques un bloque.
onboarding-mission-label = Primera misión
onboarding-mission-placeholder = Leer el informe
onboarding-mission-hint = Que sea lo bastante pequeña para terminarla.

onboarding-error-keystone = Ponle nombre a la misión clave antes de continuar.
onboarding-error-mission = Ponle nombre a la primera misión antes de empezar.
error-invalid-window = La ventana del día necesita al menos cuatro horas sin cruzar la medianoche.

# Headless commands

cli-help =
    Uso: verdant-cli [opciones] <comando>

    Comandos:
      status    Muestra el plan, el tiempo real y el backlog de un día.
      rebuild   Reconstruye las proyecciones desde el registro de eventos.
      export    Imprime un día, un intervalo o un resumen como Markdown.
      run CMD   Ejecuta un comando de la paleta, como add "review PR" 30m tomorrow.
      close     Cierra un día o una semana ISO; necesita --unfinished move, drop o keep.

    Opciones:
      --day FECHA    today, tomorrow o AAAA-MM-DD (por defecto: today)
      --json         imprime status como JSON estable
      --follow       mantiene status actualizado cuando cambia el registro
      --notice       una línea cuando el día seguido se cierra o se queda sin margen
      --interval SEC periodo de refresco en segundos, 1-60 (con --follow)
      --week         exporta o cierra la semana ISO que contiene --day
      --month        exporta el mes natural que contiene --day
      --from FECHA   primer día de un intervalo de exportación
      --to FECHA     último día de un intervalo de exportación (necesita --from)
      --unfinished   mueve, descarta o conserva los bloques sin terminar (solo close)
      --day-policy   FECHA=move|drop|keep para un día del cierre semanal
      --note TEXTO   nota para el día cerrado (solo close; no con --week)
      --at HH:MM     minuto de cierre en vez de ahora (solo close)
      --out RUTA     escribe la exportación en un archivo en vez de stdout
      --db RUTA      usa otra base de datos
      --config RUTA  usa otro archivo de configuración
      -h, --help     muestra esta ayuda
      -V, --version  muestra la versión

cli-status-open = Abierto
cli-status-closed = Cerrado a las { $time }
cli-status-keystone = Misión clave: { $title }
cli-status-no-keystone = Sin misión clave
cli-status-empty = No hay eventos para este día.
cli-status-planned = Planificado { $duration }
cli-status-actual = Real { $duration }
cli-status-buffer = Colchón { $duration }
cli-status-backlog = Backlog: { $count } abiertas
cli-status-events = Eventos: { $count }
cli-rebuild-done = Proyecciones reconstruidas desde { $count } eventos.
cli-idea-captured = Guardado «{ $title }» en el backlog.
cli-block-planned = Planificado «{ $title }» de { $start } a { $end }.
cli-block-moved = Bloque movido a { $start }–{ $end }.
cli-block-retitled = Bloque renombrado a «{ $title }».
cli-task-done = «{ $title }» marcada como hecha.
cli-task-dropped = «{ $title }» descartada.
cli-break-taken = Descanso de { $duration } registrado.
cli-closed = Cerrado { $day } a las { $time }.
cli-closed-already = { $day } ya estaba cerrado a las { $time }.
cli-unfinished-none = No quedaban bloques sin terminar.
cli-unfinished-moved =
    { $count ->
        [one] Un bloque sin terminar movido a mañana.
       *[other] { $count } bloques sin terminar movidos a mañana.
    }
cli-unfinished-moved-some =
    { $count ->
        [one] Un bloque sin terminar movido a mañana; el resto se quedó en el día cerrado.
       *[other] { $count } bloques sin terminar movidos a mañana; el resto se quedó en el día cerrado.
    }
cli-unfinished-dropped =
    { $count ->
        [one] Un bloque sin terminar descartado.
       *[other] { $count } bloques sin terminar descartados.
    }
cli-unfinished-kept =
    { $count ->
        [one] Un bloque sin terminar se quedó en el día cerrado.
       *[other] { $count } bloques sin terminar se quedaron en el día cerrado.
    }
cli-week-unfinished-none = No quedaban bloques sin terminar en la semana.
cli-week-unfinished-moved =
    { $count ->
        [one] Un bloque sin terminar movido a { $day }.
       *[other] { $count } bloques sin terminar movidos a { $day }.
    }
cli-week-unfinished-dropped =
    { $count ->
        [one] Un bloque sin terminar descartado.
       *[other] { $count } bloques sin terminar descartados.
    }
cli-week-unfinished-kept =
    { $count ->
        [one] Un bloque sin terminar se quedó en su día cerrado.
       *[other] { $count } bloques sin terminar se quedaron en sus días cerrados.
    }
cli-week-closed =
    { $count ->
        [one] Cerrado un día de la semana { $week }.
       *[other] Cerrados { $count } días de la semana { $week }.
    }
cli-week-nothing = No hay nada que cerrar en la semana { $week }.
cli-week-skipped =
    { $count ->
        [one] Quedó un día sin tocar.
       *[other] Quedaron { $count } días sin tocar.
    }
cli-ui-only = Ese comando solo funciona en la app.
cli-follow-hint = Actualizando cada { $seconds } s. Pulsa Ctrl-C para salir.
cli-notice-closed = El día se cerró a las { $time }.
cli-notice-no-buffer = El día se quedó sin margen.
cli-error = verdant-cli: { $reason }
