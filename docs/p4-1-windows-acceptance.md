# P4.1–P4.3 — Estado de aceptación Windows

**Rama:** `feature/concat-p4-1-p4-3-consolidation`  
**Instalación protegida:** `C:\Users\USER\AppData\Local\Programs\Concat-Ligero\concat.exe`

## Evidencia aprobada

- P4.1 fue respaldado previamente en el commit `4f827b4c5`.
- P4.2 se integró selectivamente mediante sus tres commits de keyframes.
- P4.3 se integró mediante sus commits exclusivos de subtítulos, sin duplicar
  la base P4.2.
- `cargo test -p concat-project -j1 -- --test-threads=1`: 164/164 aprobadas.
- Layout P4.3 aislado: 6/6 aprobadas, incluyendo español, puntuación, 1–3
  líneas, predeterminado de dos líneas, segmentos cortos y duración mínima
  legible en el borrador palabra por palabra.
- `cargo check -p concat-project -p concat-export -j1`: aprobado antes de la
  consolidación P4.3.
- El generador Slint aceptó la UI consolidada y el cuentagotas durante el check.

## Evidencia pendiente

- `cargo check -p concat -j1` posterior a la consolidación: dos intentos
  detenidos al bajar de 1 GiB de RAM libre; no aprobado ni fallido.
- Compilación del candidato Windows.
- Generación Whisper real en los cuatro modos.
- Guardado/reapertura, edición manual y undo/redo desde la GUI.
- Importación/exportación SRT real.
- Exportación H.264 y comparación visual/temporal.
- Prueba del proyecto G&A, señal L/R conocida y acceso directo instalado.

## Decisión de instalación

No se sustituyó el ejecutable instalado. Su SHA-256 previo es
`A2D2E066876EAC38C16E994D447C85DE0716F3F489A565971C721CB51324776D`.
La instalación solo puede continuar después de compilar el candidato en una
carpeta separada y superar las pruebas críticas anteriores. La versión instalada
sigue siendo el rollback funcional.
