"""
@docs ARCHITECTURE:Infrastructure

### AI Assist Note
**API Reference Generator Package**.

### 🔍 Debugging & Observability
- **Failure Path**: Route parsing or OpenAPI/Markdown generation drift in `api_reference_pkg`.
- **Telemetry Link**: Search `[api_reference_pkg]` in system logs.
"""

from __future__ import annotations

from .discovery import (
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
)
from .markdown_writer import write_api_reference
from .metadata import summary_for, tag_for
from .openapi_writer import write_openapi

__all__ = [
    "API_REFERENCE",
    "OPENAPI",
    "PUBLIC_PATHS",
    "ROOT",
    "ROUTER",
    "Route",
    "current_version",
    "discover_routes",
    "extract_function_body",
    "extract_route_calls",
    "join_path",
    "method_from_target",
    "rust_path_to_openapi",
    "summary_for",
    "tag_for",
    "write_api_reference",
    "write_openapi",
]

# Metadata: [api_reference_pkg]
