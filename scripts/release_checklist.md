> [!IMPORTANT]
> **AI Assist Note (Knowledge Heritage)**:
> This document is part of the "Sovereign Reality" documentation.
> - **@docs ARCHITECTURE:Core**
> - **Failure Path**: Information drift, legacy terminology, or documentation mismatch.
> - **Telemetry Link**: Search `[release_checklist]` in audit logs.
>
> ### AI Assist Note
> Core technical resource for the Tadpole OS Sovereign infrastructure.
>
> ### 🔍 Debugging & Observability
> Traceability via `parity_guard.py`.

# Release Checklist

This guide ensures release builds are clean, verified, and complete.

## 1. Pre-Flight Compilation & Gates

- [ ] Ensure all local changes are committed.
- [ ] Run `python execution/verify_all.py` and confirm 100% test success.
- [ ] Run `npm run context:verify` to check context alignment.
- [ ] Run `npm run docs:parity` to verify API, `.env.schema`/`.env.example` (81 vars), and documentation parity.
- [ ] Verify manifest versions are aligned using `npm run version:sync`.

## 2. Version Bump & Sync

- [ ] Bump version in `version.json` (e.g. `1.1.59`).
- [ ] Run version synchronization:
  ```bash
  npm run version:sync
  ```
  This automatically propagates the new version string to `Cargo.toml`, `package.json`, `package-lock.json`, and all manifest defaults.

## 3. SBOM & Dependency Auditing

- [ ] Generate the Software Bill of Materials (SBOM) for the Rust binary:
  ```bash
  cargo syft target/release/server-rs.exe -o spdx-json > sbom-rust.json
  ```
- [ ] Generate the SBOM for the node frontend:
  ```bash
  npx @cyclonedx/cyclonedx-npm --output-file sbom-node.json
  ```

## 4. Release Build

- [ ] Build release packages:
  ```powershell
  powershell -ExecutionPolicy Bypass -File scripts/deploy-linuxlite.ps1
  ```

[//]: # (Metadata: [release_checklist])
