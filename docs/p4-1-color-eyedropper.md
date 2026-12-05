# P4.1 — Cuentagotas del monitor

## Alcance implementado

El inspector de texto y formas puede tomar un color del fotograma compuesto que
se muestra en el monitor. El botón está disponible para relleno de texto,
contorno, sombra, resplandor, fondo, relleno y contorno de formas y cada parada
visible del degradado.

El muestreo:

- usa `MonitorPane.image`, es decir, el resultado compuesto y no el archivo fuente;
- convierte la coordenada normalizada del monitor al buffer real;
- promedia un vecindario 3 × 3 para evitar saltos por escalado;
- conserva el alpha que ya tenía el parámetro;
- aplica el cambio mediante el flujo normal `clip_set_colour` + `clip_commit`, por
  lo que la operación queda en un solo paso de undo/redo;
- oculta temporalmente los controles de transformación para que no intercepten
  el clic;
- se cancela pulsando nuevamente el botón o con Escape.

Los colores internos de paquetes de efectos, chroma key y backdrop siguen usando
sus modelos propios y no se presentan falsamente como compatibles.

## Evidencia y estado

- Slint generó correctamente la interfaz durante `cargo check -p concat -j1`.
- Se añadieron pruebas unitarias del promedio 3 × 3 y los bordes del buffer.
- El `cargo check` completo no terminó: se detuvo al llegar a 0,80 GiB y 0,91 GiB
  de RAM libre en dos intentos, respetando el límite de seguridad de 1 GiB.
- Falta ejecutar esas pruebas dentro del binario monolítico de `concat` y hacer
  aceptación visual con un proyecto real.

Por lo anterior, el código está integrado en la rama de consolidación, pero no
se instaló sobre el ejecutable funcional.
