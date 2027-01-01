#!/usr/bin/env python3
"""
@docs ARCHITECTURE:Infrastructure

### AI Assist Note
**🛡️ Tadpole OS: Generate Api Reference**
CLI entry point generating docs/openapi.yaml and docs/API_REFERENCE.md from server-rs/src/router.rs.
Core route discovery, metadata, schemas, and emitters live under `execution/api_reference/`.

### 🔍 Debugging & Observability
- **Failure Path**: Unexpected execution drift or type compatibility issues.
- **Telemetry Link**: Search `[generate_api_reference]` in system logs.
"""

from __future__ import annotations

import sys
from pathlib import Path

_EXEC_DIR = str(Path(__file__).resolve().parent)
if _EXEC_DIR not in sys.path:
    sys.path.insert(0, _EXEC_DIR)

from api_reference import (  # noqa: E402
    API_REFERENCE,
    OPENAPI,
    PUBLIC_PATHS,
    ROOT,
    ROUTER,
    Route,
    current_version,
    discover_routes,
    extract_function_body,
    extract_route_calls,
    join_path,
    method_from_target,
    rust_path_to_openapi,
    summary_for,
    tag_for,
    write_api_reference,
    write_openapi,
)


def main() -> None:
    routes = discover_routes()
    if not routes:
        raise SystemExit("No routes discovered from server-rs/src/router.rs")
    write_openapi(routes)
    write_api_reference(routes)
    print(f"Generated {len(routes)} routes into {OPENAPI} and {API_REFERENCE}")


if __name__ == "__main__":
    main()

# Metadata: [generate_api_reference]
