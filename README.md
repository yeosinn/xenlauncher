# Xen (`xen-launcher`)

Launcher minimalista de código abierto para gestionar múltiples compilaciones de **Victory / forks compatibles** en sandboxes aislados, precalentar shaders DXIL/pipelines y diagnosticar logs de rendimiento en Windows.

> **Aviso importante:** Este repositorio contiene **únicamente** el código fuente de Xen. No incluye archivos de juegos con copyright ni ejecutables de terceros.

## Características principales

- **Aislamiento limpio por versión:** cada build que añades (carpeta o `.zip`) conserva su propia carpeta `data/` y `logs/`.
- **Caché de shaders aislada o compartida (`shared_cache_key`):** puedes reutilizar cachés DXIL entre builds hermanas con el mismo traductor o mantenerlas totalmente separadas.
- **Precalentado dual automático:** compatible con builds clásicas (`translate --warm all`) y builds estilo `cool_fox` (`shaders` + `warm --used`), con **Escaneo rápido** para no escanear archivos gigantes de audio/mapas innecesariamente.
- **Presets hardware opt-in y Modo Nativo puro:** por defecto toda build importada arranca sin variables extra (**Modo Nativo**); cuando quieres optimizar VRAM/RAM o activar ajustes específicos (`cool_fox · 8 GB` / `32-64 GB`), los aplicas en un clic.
- **Estudio de Logs:** gráfica de FPS, desglose CPU/GPU/`copy-back`, detección de copias comparadas en CPU (`VICTORY_CARD_BUFFERS_MIN_MB=1`), PSOs rechazados y botones de acción directa.
- **Auto-updater integrado:** comprueba actualizaciones firmadas desde [GitHub Releases](https://github.com/yeosinn/xenlauncher/releases).

## Instalación para usuarios finales

1. Descarga el instalador `Xen_*_x64-setup.exe` desde la pestaña [Releases](https://github.com/yeosinn/xenlauncher/releases/latest).
2. Ejecuta el instalador.
3. A partir de ahí, las nuevas versiones se detectan y se instalan desde la propia interfaz de **Xen**.

## Desarrollo local (Windows)

Requisitos: Node.js 20+, Rust (`stable`), WebView2 y herramientas C++ de Visual Studio.

```bash
npm install
npm run dev          # Frontend Vite en http://localhost:1420
npm run tauri dev    # App Tauri en modo desarrollo
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri build  # Genera xen.exe e instalador NSIS (si NSIS está instalado)
```

## Publicar un nuevo Release con Auto-Update

1. Añade el secreto `TAURI_SIGNING_PRIVATE_KEY` en `Settings → Secrets and variables → Actions` de tu repositorio de GitHub (la clave pública ya está en `src-tauri/tauri.conf.json`).
2. Actualiza la versión en `package.json`, `src-tauri/Cargo.toml` y `src-tauri/tauri.conf.json`.
3. Crea un tag `vX.Y.Z` y súbelo:
   ```bash
   git tag v0.1.0
   git push origin v0.1.0
   ```
   GitHub Actions compilará `Xen_X.Y.Z_x64-setup.exe` y publicará `latest.json` firmado en GitHub Releases.

## Licencia

Distribuido bajo licencia **GNU General Public License v3.0 or later** ([LICENSE](LICENSE)).
