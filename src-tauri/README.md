> [!IMPORTANT]
> **AI Assist Note (Knowledge Heritage)**:
> This document is part of the "Sovereign Reality" documentation.
> - **@docs ARCHITECTURE:Core**
> - **Failure Path**: Information drift, legacy terminology, or documentation mismatch.
> - **Telemetry Link**: Search `[tauri_readme]` in audit logs.
>
> ### AI Assist Note
> Technical overview and initialization guidelines for the optional Tauri v2 desktop shell.
>
> ### 🔍 Debugging & Observability
> Traceability via `parity_guard.py`.

# Tauri Desktop Shell (Optional Target)

This directory contains configuration for building Tadpole OS as a native desktop application with [Tauri v2](https://v2.tauri.app/).

## Status

The primary runtime architecture for Tadpole OS is:
1. **Rust Engine (`server-rs`)**: Native Axum/Tokio HTTP & WebSocket control plane on `127.0.0.1:8000`.
2. **Web Dashboard (`src/`)**: React 19 / TypeScript SPA served directly by the Rust engine or Vite dev server.

Desktop containerization via Tauri is an **optional packaging target** already configured as a Cargo workspace member (`src-tauri/Cargo.toml`, `src-tauri/src/{lib,main}.rs`, `src-tauri/tauri.conf.json` mapping frontend distribution to `../dist`). To run or package the native desktop shell:

1. Ensure the frontend and Rust dependencies are installed (`npm install`).
2. Run desktop dev:
   ```bash
   npm run tauri:dev
   ```
3. Build desktop release:
   ```bash
   npm run tauri:build
   ```
4. Regenerate desktop icons (optional):
   ```bash
   npm run tauri:icon
   ```

<!-- Telemetry Tag: [tauri_readme] -->
