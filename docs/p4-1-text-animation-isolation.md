# P4.1 — Aislamiento de animaciones de texto

Las tarjetas de animación de texto ahora aceptan únicamente clips
`ClipKind::Text`. Un preset de texto no puede aplicarse accidentalmente al video,
imagen o forma que está debajo, y el movimiento se construye alrededor de la
posición final elegida por el usuario.

Existe una prueba del guard de tipo. Aún falta una prueba visual pixel-diff por
preset que demuestre aislamiento completo del fondo en preview y exportación;
por eso el catálogo completo no se declara validado en Windows.
