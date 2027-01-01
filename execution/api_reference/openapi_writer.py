"""
@docs ARCHITECTURE:Infrastructure

### AI Assist Note
**OpenAPI YAML Specification Emitter**.

### 🔍 Debugging & Observability
- **Failure Path**: Route parsing or OpenAPI/Markdown generation drift in `api_ref_openapi_writer`.
- **Telemetry Link**: Search `[api_ref_openapi_writer]` in system logs.
"""

from __future__ import annotations

from .discovery import OPENAPI, Route, current_version, rust_path_to_openapi
from .metadata import (
    PUBLIC_PATHS,
    REQUEST_BODY_MAP,
    SUCCESS_RESPONSE_MAP,
    escape_yaml_string,
    path_params,
    summary_for,
    tag_for,
)
from .schemas import append_component_schemas

def write_openapi(routes: list[Route]) -> None:
    version = current_version()
    tags = sorted({tag_for(route.path) for route in routes})
    lines = [
        "openapi: 3.0.3",
        "info:",
        "  title: Tadpole OS API",
        f"  version: {version}",
        "  description: >",
        "    API surface generated from server-rs/src/router.rs.",
        "servers:",
        "  - url: http://127.0.0.1:8000",
        "    description: Default local Rust engine",
        "security:",
        "  - bearerAuth: []",
        "tags:",
    ]
    lines.extend(f"  - name: {tag}" for tag in tags)
    lines.append("paths:")

    grouped: dict[str, list[Route]] = {}
    for route in routes:
        grouped.setdefault(rust_path_to_openapi(route.path), []).append(route)

    for path, path_routes in grouped.items():
        lines.append(f"  {path}:")
        for route in path_routes:
            lines.extend(
                [
                    f"    {route.method.lower()}:",
                    f"      tags: [{tag_for(route.path)}]",
                    f"      summary: {escape_yaml_string(summary_for(route))}",
                ]
            )
            if route.public:
                lines.append("      security: []")
            params = path_params(path)
            intel_params = []
            if path == "/v1/intelligence/graph":
                intel_params = [
                    ("path_prefix", "query", False, "string", "Filter nodes by path prefix"),
                    ("max_nodes", "query", False, "integer", "Cap maximum nodes returned")
                ]
            elif path == "/v1/intelligence/graph/rebuild":
                intel_params = [
                    ("dry_run", "query", False, "boolean", "Dry run capacity check")
                ]
            elif path in ("/v1/intelligence/blast-radius", "/v1/intelligence/resolve"):
                intel_params = [
                    ("name", "query", True, "string", "Symbol name"),
                    ("path", "query", True, "string", "Obfuscated file path")
                ]
                if path == "/v1/intelligence/resolve":
                    intel_params.append(("budget", "query", False, "integer", "Token budget constraint"))
            elif path == "/v1/intelligence/impacted-tests":
                intel_params = [
                    ("path", "query", True, "string", "File path"),
                    ("name", "query", False, "string", "Symbol name")
                ]

            if params or intel_params:
                lines.append("      parameters:")
                for param in params:
                    lines.extend(
                        [
                            f"        - name: {param}",
                            "          in: path",
                            "          required: true",
                            "          schema: { type: string }",
                        ]
                    )
                for p_name, p_in, p_req, p_type, p_desc in intel_params:
                    lines.extend(
                        [
                            f"        - name: {p_name}",
                            f"          in: {p_in}",
                            f"          required: {str(p_req).lower()}",
                            f"          description: {escape_yaml_string(p_desc)}",
                            f"          schema: {{ type: {p_type} }}",
                        ]
                    )
            if route.feature_note:
                lines.extend(["      description: >", f"        {route.feature_note}"])

            # Request Body
            req_schema = REQUEST_BODY_MAP.get((route.method, path))
            if req_schema:
                lines.extend(
                    [
                        "      requestBody:",
                        "        required: true",
                        "        content:",
                        "          application/json:",
                        "            schema:",
                        f"              $ref: '#/components/schemas/{req_schema}'",
                    ]
                )
            elif path == "/v1/engine/transcribe":
                lines.extend(
                    [
                        "      requestBody:",
                        "        required: true",
                        "        content:",
                        "          multipart/form-data:",
                        "            schema:",
                        "              type: object",
                        "              required: [file]",
                        "              properties:",
                        "                file:",
                        "                  type: string",
                        "                  format: binary",
                    ]
                )
            elif path == "/v1/skills/import":
                lines.extend(
                    [
                        "      requestBody:",
                        "        required: true",
                        "        content:",
                        "          multipart/form-data:",
                        "            schema:",
                        "              type: object",
                        "              required: [file]",
                        "              properties:",
                        "                file:",
                        "                  type: string",
                        "                  format: binary",
                    ]
                )

            # Responses
            success_schema = SUCCESS_RESPONSE_MAP.get((route.method, path), "GenericResponse")
            if (route.method, path) == ("GET", "/v1/intelligence/impacted-tests"):
                lines.extend(
                    [
                        "      responses:",
                        '        "200":',
                        "          description: Success",
                        "          content:",
                        "            application/json:",
                        "              schema:",
                        "                type: array",
                        "                items:",
                        "                  type: string",
                    ]
                )
            else:
                lines.extend(
                    [
                        "      responses:",
                        '        "200":',
                        "          description: Success",
                        "          content:",
                        "            application/json:",
                        "              schema:",
                        f"                $ref: '#/components/schemas/{success_schema}'",
                    ]
                )

            # 400 Bad Request for POST/PUT
            if route.method in ("POST", "PUT"):
                lines.extend(
                    [
                        '        "400":',
                        "          description: Bad Request",
                        "          content:",
                        "            application/json:",
                        "              schema:",
                        "                $ref: '#/components/schemas/ProblemDetails'",
                    ]
                )

            if route.feature_note and "501" in route.feature_note:
                lines.extend(
                    [
                        '        "501":',
                        "          description: Required feature disabled",
                        "          content:",
                        "            text/plain:",
                        "              schema:",
                        "                type: string",
                    ]
                )

            if not route.public:
                lines.extend(
                    [
                        '        "401":',
                        "          description: Unauthorized",
                        "          content:",
                        "            application/json:",
                        "              schema:",
                        "                $ref: '#/components/schemas/ProblemDetails'",
                        '        "403":',
                        "          description: Forbidden",
                        "          content:",
                        "            application/json:",
                        "              schema:",
                        "                $ref: '#/components/schemas/ProblemDetails'",
                    ]
                )

            if params:
                lines.extend(
                    [
                        '        "404":',
                        "          description: Not Found",
                        "          content:",
                        "            application/json:",
                        "              schema:",
                        "                $ref: '#/components/schemas/ProblemDetails'",
                    ]
                )

    append_component_schemas(lines)
    OPENAPI.write_text("\n".join(lines) + "\n", encoding="utf-8")

# Metadata: [api_ref_openapi_writer]
