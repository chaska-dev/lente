# Trabajar en Lente

El código y sus comentarios están en inglés; los textos de la interfaz, en español, con su traducción al inglés y al portugués.

Al agregar un texto en `ui/app.slint`, escríbelo como `@tr("…")` y tradúcelo en los dos archivos de `ui/lang`; una prueba avisa si falta. Los textos que salen de Rust llevan los tres idiomas juntos: `tr(["…", "…", "…"])`.

| Archivo | Contenido |
|---|---|
| `ui/app.slint` | La interfaz |
| `src/app.rs` | Une la ventana, las cuentas y sus páginas; decide qué suspender |
| `src/split.rs` | Cómo se reparte la ventana entre varias páginas |
| `src/browser.rs` | Todo lo propio de WebView2 |
| `src/picture.rs` | Fotos de las cuentas y logos de los sitios |
| `src/runtime.rs` | Instala WebView2 si falta |
| `src/update.rs` | Busca, descarga e instala versiones nuevas |
| `src/language.rs` | El idioma de la interfaz |
| `src/config.rs` | Cuentas, ajustes y guardado en disco |
| `installer/lente.iss` | El instalador, hecho con Inno Setup 6 |

Antes de enviar un cambio:

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Para probar con otros datos, define `LENTE_DATA_DIR` con una carpeta vacía. Si el linker falla con `LNK1104`, la ruta del proyecto es demasiado larga: muévelo a una más corta.

## Publicar una versión

1. Sube el número en `Cargo.toml`, compila para actualizar `Cargo.lock` y súbelo todo a `main`.
2. Escribe las novedades en `docs/releases/v0.2.0.md`, con la versión anterior como modelo. Sin ese archivo, GitHub pone una lista de cambios.
3. Crea la etiqueta con ese número y súbela:

```powershell
git tag v0.2.0
git push origin v0.2.0
```

GitHub compila, prueba el instalador y publica la release con `Lente-Setup.exe` y `lente.exe`. Si algo falla, no publica nada. Para ensayar sin publicar, ejecuta a mano el flujo **Release** en la pestaña Actions.

Lente solo acepta actualizaciones de las releases de este repositorio y comprueba el SHA-256 que publica GitHub. No cambies el nombre `lente.exe`: es el archivo que buscan las versiones instaladas.
