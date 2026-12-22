#!/usr/bin/env python3
"""
@docs ARCHITECTURE:Infrastructure

### AI Assist Note
**🛡️ Tadpole OS: Generate Api Reference**
Generate docs/openapi.yaml and docs/API_REFERENCE.md from server-rs/src/router.rs.

This intentionally keeps schemas shallow until route handlers expose typed
request/response metadata. The route list, auth boundary, and feature-disabled
memory behavior are generated from the Axum router source.

### 🔍 Debugging & Observability
- **Failure Path**: Unexpected execution drift or type compatibility issues.
- **Telemetry Link**: Search `[generate_api_reference]` in system logs.
"""

from __future__ import annotations

import json
import re
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable

ROOT = Path(__file__).resolve().parent.parent
ROUTER = ROOT / "server-rs" / "src" / "router.rs"
OPENAPI = ROOT / "docs" / "openapi.yaml"
API_REFERENCE = ROOT / "docs" / "API_REFERENCE.md"
VERSION_JSON = ROOT / "version.json"


@dataclass(frozen=True)
class Route:
    method: str
    path: str
    handler: str
    public: bool = False
    feature_note: str | None = None


NESTS = {
    "build_agent_routes": "/agents",
    "build_a2a_routes": "/a2a",
    "build_intelligence_routes": "/intelligence",
    "build_oversight_routes": "/oversight",
    "build_infra_routes": "/infra",
    "build_model_manager_routes": "/model-manager",
    "build_skills_routes": "/skills",
    "build_benchmark_routes": "/benchmarks",
    "build_continuity_routes": "/continuity",
    "build_docs_routes": "/docs",
    "build_system_routes": "/system",
    "build_governance_routes": "/governance",
    "build_sovereign_routes": "/sovereign",
    "build_knowledge_routes": "/knowledge",
    "build_iacp_routes": "/iacp",
    "build_cas_routes": "/cas",
    "build_missions_routes": "/missions",
    "build_engine_public_routes": "",
    "build_engine_protected_routes": "",
}

METHOD_ROUTER_MAP = {
    "build_agent_memory_route": [
        ("GET", "routes::memory::get_agent_memory", "Requires Cargo feature vector-memory; otherwise returns 501."),
        ("POST", "routes::memory::save_agent_memory", "Requires Cargo feature vector-memory; otherwise returns 501."),
    ],
    "build_agent_memory_delete_route": [
        ("DELETE", "routes::memory::delete_agent_memory", "Requires Cargo feature vector-memory; otherwise returns 501."),
    ],
    "build_search_memory_route": [
        ("GET", "routes::memory::global_search", "Requires Cargo feature vector-memory; otherwise returns 501."),
    ],
    "build_bm25_search_route": [
        ("GET", "routes::memory::bm25_search_handler", "Zero-cloud sub-millisecond BM25 lexical search."),
    ],
}

TAG_BY_PREFIX = [
    ("/v1/engine", "engine"),
    ("/v1/intelligence", "intelligence"),
    ("/v1/agents", "agents"),
    ("/v1/a2a", "governance"),
    ("/v1/oversight", "oversight"),
    ("/v1/infra", "infra"),
    ("/v1/model-manager", "model-manager"),
    ("/v1/skills", "skills"),
    ("/v1/benchmarks", "benchmarks"),
    ("/v1/continuity", "continuity"),
    ("/v1/docs", "docs"),
    ("/v1/system", "system"),
    ("/v1/governance", "governance"),
    ("/v1/sovereign", "sovereign"),
    ("/v1/knowledge", "knowledge"),
    ("/v1/iacp", "iacp"),
    ("/v1/cas", "cas"),
    ("/v1/missions", "missions"),
    ("/v1/search/memory", "memory"),
    ("/v1/memory/search", "memory"),
    ("/v1/mcp", "mcp"),
    ("/v1/env-schema", "system"),
    ("/v1/api/pull", "model-manager"),
]

PUBLIC_PATHS = {
    "/v1/engine/health",
    "/health",
}


def current_version() -> str:
    if VERSION_JSON.exists():
        match = re.search(r'"version"\s*:\s*"([^"]+)"', VERSION_JSON.read_text(encoding="utf-8"))
        if match:
            return match.group(1)
    return "0.0.0"


def rust_path_to_openapi(path: str) -> str:
    return re.sub(r":([a-zA-Z0-9_]+)", r"{\1}", path)


def join_path(prefix: str, path: str) -> str:
    res = f"/v1{prefix}{path}".replace("//", "/").rstrip("/")
    return res if res else "/"


def _rust_code_mask(source: str) -> str:
    """Blank quoted strings and Rust comments without changing source offsets."""
    masked = list(source)
    index = 0
    length = len(source)

    def blank(start: int, end: int) -> None:
        masked[start:end] = [
            "\n" if char == "\n" else "\r" if char == "\r" else " "
            for char in source[start:end]
        ]

    while index < length:
        if source.startswith("//", index):
            end = index + 2
            while end < length and source[end] not in "\r\n":
                end += 1
            blank(index, end)
            index = end
            continue
        if source.startswith("/*", index):
            end = index + 2
            depth = 1
            while end < length and depth:
                if source.startswith("/*", end):
                    depth += 1
                    end += 2
                elif source.startswith("*/", end):
                    depth -= 1
                    end += 2
                else:
                    end += 1
            blank(index, end)
            index = end
            continue
        if source[index] == '"':
            end = index + 1
            escaped = False
            while end < length:
                char = source[end]
                end += 1
                if escaped:
                    escaped = False
                elif char == "\\":
                    escaped = True
                elif char == '"':
                    break
            blank(index, end)
            index = end
            continue
        index += 1
    return "".join(masked)


def _matching_delimiter(source: str, opening: int) -> int | None:
    """Return the matching delimiter while ignoring Rust strings and comments."""
    code = _rust_code_mask(source)
    pairs = {"(": ")", "[": "]", "{": "}"}
    first = code[opening]
    if first not in pairs:
        return None
    stack = [pairs[first]]
    for index in range(opening + 1, len(code)):
        char = code[index]
        if char in pairs:
            stack.append(pairs[char])
        elif char in ")]}":
            if not stack or char != stack.pop():
                return None
            if not stack:
                return index
    return None


def _top_level_comma(source: str) -> int | None:
    """Find the first comma outside nested Rust delimiters, strings, and comments."""
    code = _rust_code_mask(source)
    pairs = {"(": ")", "[": "]", "{": "}"}
    stack: list[str] = []
    for index, char in enumerate(code):
        if char in pairs:
            stack.append(pairs[char])
        elif char in ")]}":
            if stack and char == stack[-1]:
                stack.pop()
        elif char == "," and not stack:
            return index
    return None


def extract_function_body(source: str, fn_name: str) -> str:
    code = _rust_code_mask(source)
    match = re.search(rf"\bfn\s+{re.escape(fn_name)}\s*\(", code)
    if not match:
        return ""
    brace_start = code.find("{", match.end())
    if brace_start == -1:
        return ""
    brace_end = _matching_delimiter(source, brace_start)
    if brace_end is None:
        return ""
    return source[brace_start + 1 : brace_end]


def extract_route_calls(body: str) -> Iterable[tuple[str, str, str]]:
    cursor = 0
    code = _rust_code_mask(body)
    while True:
        start = code.find(".route", cursor)
        if start == -1:
            return
        paren = code.find("(", start + len(".route"))
        if paren == -1:
            return
        end = _matching_delimiter(body, paren)
        if end is None:
            return

        args = body[paren + 1 : end]
        cursor = end + 1

        comma = _top_level_comma(args)
        if comma is None:
            continue

        path_expr = args[:comma].strip()
        target = " ".join(args[comma + 1 :].strip().rstrip(",").split())
        path_match = re.match(r'"([^"]+)"$', path_expr)
        if path_match:
            yield path_match.group(1), target, target


def method_from_target(target: str) -> list[tuple[str, str, str | None]]:
    for builder, routes in METHOD_ROUTER_MAP.items():
        if target.startswith(builder):
            return routes

    methods = []
    method_map = {
        "get": "GET",
        "post": "POST",
        "put": "PUT",
        "delete": "DELETE",
        "patch": "PATCH",
    }

    # Match chained and direct methods e.g. get(...).put(...) or axum::routing::delete(...)
    matches = list(re.finditer(r"(?:axum::routing::)?(get|post|put|delete|patch)\(([^()]+)\)", target))
    if matches:
        for m in matches:
            http_method = method_map[m.group(1)]
            handler = m.group(2).strip()
            methods.append((http_method, handler, None))
    else:
        for rust_method, http_method in method_map.items():
            direct = re.match(rf"{rust_method}\((.+)\)$", target)
            if direct:
                methods.append((http_method, direct.group(1), None))

            qualified = re.match(rf"axum::routing::{rust_method}\((.+)\)$", target)
            if qualified:
                methods.append((http_method, qualified.group(1), None))

    return methods


def discover_routes() -> list[Route]:
    source = ROUTER.read_text(encoding="utf-8")
    routes: list[Route] = []

    for fn_name, prefix in NESTS.items():
        body = extract_function_body(source, fn_name)
        for route_path, target, _raw in extract_route_calls(body):
            for method, handler, note in method_from_target(target):
                full_path = join_path(prefix, route_path)
                routes.append(
                    Route(
                        method=method,
                        path=full_path,
                        handler=handler,
                        public=full_path in PUBLIC_PATHS,
                        feature_note=note,
                    )
                )

    protected_body = extract_function_body(source, "build_protected_v1_routes")
    for route_path, target, _raw in extract_route_calls(protected_body):
        for method, handler, note in method_from_target(target):
            full_path = join_path("", route_path)
            routes.append(Route(method=method, path=full_path, handler=handler, feature_note=note))

    root_body = extract_function_body(source, "create_router")
    for route_path, target, _raw in extract_route_calls(root_body):
        for method, handler, note in method_from_target(target):
            routes.append(
                Route(
                    method=method,
                    path=route_path,
                    handler=handler,
                    public=route_path in PUBLIC_PATHS,
                    feature_note=note,
                )
            )

    # Stable ordering and dedupe.
    deduped = {(route.method, route.path): route for route in routes}
    return sorted(deduped.values(), key=lambda route: (route.path, route.method))


def tag_for(path: str) -> str:
    for prefix, tag in TAG_BY_PREFIX:
        if path.startswith(prefix):
            return tag
    return "system"


def load_api_metadata() -> tuple[dict[tuple[str, str], str], dict[tuple[str, str], str]]:
    metadata_file = ROOT / "execution" / "api_metadata.json"
    req_map = {}
    resp_map = {}
    if metadata_file.exists():
        try:
            data = json.loads(metadata_file.read_text(encoding="utf-8"))
            for key, val in data.get("request_body_map", {}).items():
                parts = key.split(maxsplit=1)
                if len(parts) == 2:
                    req_map[(parts[0], parts[1])] = val
            for key, val in data.get("success_response_map", {}).items():
                parts = key.split(maxsplit=1)
                if len(parts) == 2:
                    resp_map[(parts[0], parts[1])] = val
        except Exception as e:
            print(f"Warning: Failed to load api_metadata.json: {e}")
    return req_map, resp_map


REQUEST_BODY_MAP, SUCCESS_RESPONSE_MAP = load_api_metadata()


def summary_for(route: Route) -> str:
    if route.method == "PUT" and "/v1/skills/" in route.path:
        if "post_hook" in route.handler:
            return "Save hook"
        if "post_script" in route.handler:
            return "Save script"
        if "post_workflow" in route.handler:
            return "Save workflow"

    clean = route.handler.split("::")[-1]
    words = clean.replace("_handler", "").replace("_", " ")
    return words[:1].upper() + words[1:]


def escape_yaml_string(s: str) -> str:
    escaped = s.replace('\\', '\\\\').replace('"', '\\"')
    return f'"{escaped}"'


def path_params(path: str) -> list[str]:
    return re.findall(r"\{([a-zA-Z0-9_]+)\}", path)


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

    lines.extend(
        [
            "components:",
            "  securitySchemes:",
            "    bearerAuth:",
            "      type: http",
            "      scheme: bearer",
            "  schemas:",
            "    GenericResponse:",
            "      type: object",
            "      additionalProperties: true",
            "    ProblemDetails:",
            "      type: object",
            "      required: [type, title, status, detail, severity]",
            "      properties:",
            "        type: { type: string }",
            "        title: { type: string }",
            "        status: { type: integer }",
            "        detail: { type: string }",
            "        instance: { type: string, nullable: true }",
            "        error_code: { type: string, nullable: true }",
            "        help_link: { type: string, nullable: true }",
            "        severity: { type: string }",
            "    AgentResponse:",
            "      type: object",
            "      required: [id, name, role, department, status, model, provider, budgetUsd, costUsd, isHealthy, isBankrupt, skills, version]",
            "      properties:",
            "        id: { type: string }",
            "        name: { type: string }",
            "        role: { type: string }",
            "        department: { type: string }",
            "        status: { type: string }",
            "        model: { type: string }",
            "        provider: { type: string }",
            "        budgetUsd: { type: number }",
            "        costUsd: { type: number }",
            "        isHealthy: { type: boolean }",
            "        isBankrupt: { type: boolean }",
            "        skills:",
            "          type: array",
            "          items: { type: string }",
            "        createdAt: { type: string, format: date-time, nullable: true }",
            "        version: { type: integer }",
            "    AgentResponseList:",
            "      type: object",
            "      required: [data, page, perPage, total, totalPages, _links]",
            "      properties:",
            "        data:",
            "          type: array",
            "          items: { $ref: '#/components/schemas/AgentResponse' }",
            "        page: { type: integer }",
            "        perPage: { type: integer }",
            "        total: { type: integer }",
            "        totalPages: { type: integer }",
            "        _links:",
            "          type: object",
            "          additionalProperties:",
            "            $ref: '#/components/schemas/HateoasLink'",
            "    HateoasLink:",
            "      type: object",
            "      required: [href]",
            "      properties:",
            "        href: { type: string }",
            "        method: { type: string, nullable: true }",
            "    EngineAgent:",
            "      type: object",
            "      required: [identity, models, economics, health, capabilities, state]",
            "      properties:",
            "        identity: { $ref: '#/components/schemas/AgentIdentity' }",
            "        models: { $ref: '#/components/schemas/AgentModels' }",
            "        economics: { $ref: '#/components/schemas/AgentEconomics' }",
            "        health: { $ref: '#/components/schemas/AgentHealth' }",
            "        capabilities: { $ref: '#/components/schemas/AgentCapabilities' }",
            "        state: { $ref: '#/components/schemas/AgentState' }",
            "        metadata: { type: object, additionalProperties: true }",
            "        createdAt: { type: string, format: date-time, nullable: true }",
            "        requiresOversight: { type: boolean }",
            "        voiceId: { type: string, nullable: true }",
            "        voiceEngine: { type: string, nullable: true }",
            "        sttEngine: { type: string, nullable: true }",
            "        connectorConfigs:",
            "          type: array",
            "          items: { type: object }",
            "        version: { type: integer }",
            "    AgentIdentity:",
            "      type: object",
            "      required: [id, name, role, department, description, category]",
            "      properties:",
            "        id: { type: string }",
            "        name: { type: string }",
            "        role: { type: string }",
            "        department: { type: string }",
            "        description: { type: string }",
            "        category: { type: string }",
            "        themeColor: { type: string, nullable: true }",
            "    AgentEconomics:",
            "      type: object",
            "      required: [budgetUsd, costUsd, tokensUsed, tokenUsage]",
            "      properties:",
            "        budgetUsd: { type: number }",
            "        costUsd: { type: number }",
            "        tokensUsed: { type: integer }",
            "        tokenUsage: { $ref: '#/components/schemas/TokenUsage' }",
            "    TokenUsage:",
            "      type: object",
            "      required: [input, output, total]",
            "      properties:",
            "        input: { type: integer }",
            "        output: { type: integer }",
            "        total: { type: integer }",
            "    AgentHealth:",
            "      type: object",
            "      required: [status, failureCount]",
            "      properties:",
            "        status: { type: string }",
            "        failureCount: { type: integer }",
            "        lastFailureAt: { type: string, format: date-time, nullable: true }",
            "        heartbeatAt: { type: string, format: date-time, nullable: true }",
            "    AgentModels:",
            "      type: object",
            "      required: [model]",
            "      properties:",
            "        modelId: { type: string, nullable: true }",
            "        model: { $ref: '#/components/schemas/ModelConfig' }",
            "        model2: { type: string, nullable: true }",
            "        model3: { type: string, nullable: true }",
            "        modelConfig2: { $ref: '#/components/schemas/ModelConfig', nullable: true }",
            "        modelConfig3: { $ref: '#/components/schemas/ModelConfig', nullable: true }",
            "        activeModelSlot: { type: integer, nullable: true }",
            "    ModelConfig:",
            "      type: object",
            "      required: [provider, modelId]",
            "      properties:",
            "        provider: { type: string }",
            "        modelId: { type: string }",
            "        apiKey: { type: string, nullable: true }",
            "        temperature: { type: number, nullable: true }",
            "        baseUrl: { type: string, nullable: true }",
            "        reasoningDepth: { type: integer, nullable: true }",
            "        actThreshold: { type: number, nullable: true }",
            "    AgentCapabilities:",
            "      type: object",
            "      required: [skills, workflows, mcpTools]",
            "      properties:",
            "        skills:",
            "          type: array",
            "          items: { type: string }",
            "        workflows:",
            "          type: array",
            "          items: { type: string }",
            "        mcpTools:",
            "          type: array",
            "          items: { type: string }",
            "        skillManifest: { type: object, nullable: true }",
            "    AgentState:",
            "      type: object",
            "      required: [workingMemory, currentReasoningTurn]",
            "      properties:",
            "        activeMission: { type: object, nullable: true }",
            "        currentTask: { type: string, nullable: true }",
            "        workingMemory: { type: object }",
            "        currentReasoningTurn: { type: integer }",
            "    AgentConfigUpdate:",
            "      type: object",
            "      properties:",
            "        name: { type: string }",
            "        role: { type: string }",
            "        department: { type: string }",
            "        provider: { type: string }",
            "        modelId: { type: string }",
            "        modelConfig: { $ref: '#/components/schemas/ModelConfig' }",
            "        model2: { type: string }",
            "        model3: { type: string }",
            "        apiKey: { type: string }",
            "        systemPrompt: { type: string }",
            "        temperature: { type: number }",
            "        baseUrl: { type: string }",
            "        reasoningDepth: { type: integer }",
            "        actThreshold: { type: number }",
            "        themeColor: { type: string }",
            "        budgetUsd: { type: number }",
            "        externalId: { type: string }",
            "        skills:",
            "          type: array",
            "          items: { type: string }",
            "        workflows:",
            "          type: array",
            "          items: { type: string }",
            "        mcpTools:",
            "          type: array",
            "          items: { type: string }",
            "        activeModelSlot: { type: integer }",
            "        modelConfig2: { $ref: '#/components/schemas/ModelConfig' }",
            "        modelConfig3: { $ref: '#/components/schemas/ModelConfig' }",
            "        voiceId: { type: string }",
            "        voiceEngine: { type: string }",
            "        sttEngine: { type: string }",
            "        category: { type: string }",
            "        requiresOversight: { type: boolean }",
            "        connectorConfigs:",
            "          type: array",
            "          items: { type: object }",
            "        metadata: { type: object, additionalProperties: true }",
            "    Mandate:",
            "      type: object",
            "      required: [executionPlane, acceptMode, budgetUsd]",
            "      properties:",
            "        executionPlane: { type: string, enum: [engine-maintenance, smb-digital-twin] }",
            "        acceptMode: { type: string, enum: [auto, observe] }",
            "        allowedTools:",
            "          type: array",
            "          nullable: true",
            "          items: { type: string }",
            "        pathBoundary: { type: string, nullable: true }",
            "        budgetUsd: { type: number }",
            "        deliveryTarget: { type: string, nullable: true }",
            "        requiredChecks:",
            "          type: array",
            "          nullable: true",
            "          items: { type: string, enum: [cargo_check, npm_lint, npm_test, parity_guard, security_scan] }",
            "    TaskPayload:",
            "      type: object",
            "      required: [message]",
            "      properties:",
            "        message: { type: string, description: 'Task instruction message (alias: task)' }",
            "        task: { type: string, description: 'Alias for message' }",
            "        traceparent: { type: string, nullable: true }",
            "        cluster_id: { type: string, nullable: true }",
            "        department: { type: string, nullable: true }",
            "        provider: { type: string, nullable: true }",
            "        model_id: { type: string, nullable: true }",
            "        budget_usd: { type: number, nullable: true }",
            "        safe_mode: { type: boolean, nullable: true }",
            "        execution_mode: { type: string, enum: [chat, plan, swarm], nullable: true }",
            "        isolated_worktree: { type: boolean, nullable: true }",
            "        recent_findings: { type: string, nullable: true }",
            "        enabled_skills:",
            "          type: array",
            "          nullable: true",
            "          items: { type: string }",
            "        execution_plane: { type: string, enum: [engine-maintenance, smb-digital-twin], nullable: true }",
            "        accept_mode: { type: string, enum: [auto, observe], nullable: true }",
            "        mandate: { $ref: '#/components/schemas/Mandate' }",
            "    TaskAcceptedResponse:",
            "      type: object",
            "      required: [status, agent_id]",
            "      properties:",
            "        status: { type: string }",
            "        agent_id: { type: string }",
            "    SpeechRequest:",
            "      type: object",
            "      required: [text]",
            "      properties:",
            "        text: { type: string }",
            "        voice: { type: string, nullable: true }",
            "        engine: { type: string, nullable: true }",
            "    AudioEngineCapability:",
            "      type: object",
            "      required: [available]",
            "      properties:",
            "        available: { type: boolean }",
            "        reason: { type: string, nullable: true }",
            "    AudioCapabilitiesResponse:",
            "      type: object",
            "      required: [privacy_mode, tts, stt]",
            "      properties:",
            "        privacy_mode: { type: boolean }",
            "        tts:",
            "          type: object",
            "          additionalProperties:",
            "            $ref: '#/components/schemas/AudioEngineCapability'",
            "        stt:",
            "          type: object",
            "          additionalProperties:",
            "            $ref: '#/components/schemas/AudioEngineCapability'",
            "    SpeechResponse:",
            "      type: object",
            "      required: [status, message]",
            "      properties:",
            "        status: { type: string }",
            "        message: { type: string }",
            "    TranscribeResponse:",
            "      type: object",
            "      required: [status, text]",
            "      properties:",
            "        status: { type: string }",
            "        text: { type: string }",
            "    RegisterPayload:",
            "      type: object",
            "      required: [type, data, category]",
            "      properties:",
            "        type: { type: string }",
            "        data: { type: object }",
            "        category: { type: string }",
            "    ResolveProposalPayload:",
            "      type: object",
            "      required: [decision]",
            "      properties:",
            "        decision: { type: string }",
            "        comments: { type: string, nullable: true }",
            "    PromotePayload:",
            "      type: object",
            "      required: [name, description, capType, content, agentId]",
            "      properties:",
            "        name: { type: string }",
            "        description: { type: string }",
            "        capType: { type: string }",
            "        content: { type: string }",
            "        agentId: { type: string }",
            "        missionId: { type: string, nullable: true }",
            "    DeployResponse:",
            "      type: object",
            "      required: [status, revision]",
            "      properties:",
            "        status: { type: string }",
            "        revision: { type: string }",
            "    GenericSuccessResponse:",
            "      type: object",
            "      required: [status]",
            "      properties:",
            "        status: { type: string }",
            "    SkillDefinition:",
            "      type: object",
            "      required: [name, description, execution_command, schema, category]",
            "      properties:",
            "        id: { type: string, nullable: true }",
            "        name: { type: string }",
            "        description: { type: string }",
            "        execution_command: { type: string }",
            "        schema: { type: object }",
            "        oversight_required: { type: boolean }",
            "        doc_url: { type: string, nullable: true }",
            "        tags:",
            "          type: array",
            "          items: { type: string }",
            "        full_instructions: { type: string, nullable: true }",
            "        negative_constraints:",
            "          type: array",
            "          items: { type: string }",
            "        verification_script: { type: string, nullable: true }",
            "        category: { type: string }",
            "    WorkflowDefinition:",
            "      type: object",
            "      required: [name, content, category]",
            "      properties:",
            "        id: { type: string, nullable: true }",
            "        name: { type: string }",
            "        content: { type: string }",
            "        doc_url: { type: string, nullable: true }",
            "        tags:",
            "          type: array",
            "          items: { type: string }",
            "        category: { type: string }",
            "    HookDefinition:",
            "      type: object",
            "      required: [name, description, hook_type, content, active, category]",
            "      properties:",
            "        name: { type: string }",
            "        description: { type: string }",
            "        hook_type: { type: string }",
            "        content: { type: string }",
            "        active: { type: boolean }",
            "        category: { type: string }",
            "    CreateJobRequest:",
            "      type: object",
            "      required: [agent_id, name, prompt, cron_expr]",
            "      properties:",
            "        agent_id: { type: string }",
            "        workflow_id: { type: string, nullable: true }",
            "        name: { type: string }",
            "        prompt: { type: string }",
            "        cron_expr: { type: string }",
            "        budget_usd: { type: number, nullable: true }",
            "        max_failures: { type: integer, nullable: true }",
            "        metadata: { type: object, nullable: true }",
            "        accept_mode: { type: string, enum: [auto, observe], nullable: true }",
            "    UpdateJobRequest:",
            "      type: object",
            "      properties:",
            "        name: { type: string, nullable: true }",
            "        prompt: { type: string, nullable: true }",
            "        workflow_id: { type: string, nullable: true }",
            "        cron_expr: { type: string, nullable: true }",
            "        budget_usd: { type: number, nullable: true }",
            "        enabled: { type: boolean, nullable: true }",
            "        max_failures: { type: integer, nullable: true }",
            "        accept_mode: { type: string, enum: [auto, observe], nullable: true }",
            "    CreateWorkflowRequest:",
            "      type: object",
            "      required: [name]",
            "      properties:",
            "        name: { type: string }",
            "        description: { type: string, nullable: true }",
            "    AddStepRequest:",
            "      type: object",
            "      required: [agent_id, name, prompt_template, step_order]",
            "      properties:",
            "        agent_id: { type: string }",
            "        name: { type: string }",
            "        prompt_template: { type: string }",
            "        step_order: { type: integer }",
            "    AppendNodeRequest:",
            "      type: object",
            "      required: [role, content]",
            "      properties:",
            "        parent_id: { type: string, nullable: true }",
            "        role: { type: string }",
            "        content: { type: string }",
            "        metadata: { type: object, nullable: true }",
            "    OversightDecision:",
            "      type: object",
            "      required: [decision]",
            "      properties:",
            "        decision: { type: string, enum: [approved, rejected] }",
            "        answer: { type: string, nullable: true }",
            "        scope: { type: string, enum: [once, mission], nullable: true }",
            "        edited_params: { type: object, nullable: true, additionalProperties: true }",
            "    SteerAgentPayload:",
            "      type: object",
            "      required: [message]",
            "      properties:",
            "        message: { type: string }",
            "        priority: { type: string, enum: [normal, urgent], nullable: true }",
            "    ReplayNodeRequest:",
            "      type: object",
            "      properties:",
            "        steering_prompt: { type: string, nullable: true }",
            "    UpsertPolicyRulePayload:",
            "      type: object",
            "      required: [id, tool_pattern, action]",
            "      properties:",
            "        id: { type: string }",
            "        priority: { type: integer }",
            "        tool_pattern: { type: string }",
            "        path_glob: { type: string, nullable: true }",
            "        agent_id: { type: string, nullable: true }",
            "        action: { type: string, enum: [allow, prompt, dual_control, deny] }",
            "        require_admin: { type: boolean }",
            "        require_aletheia: { type: boolean }",
            "        max_cost_usd: { type: number, nullable: true }",
            "        enabled: { type: boolean }",
            "        description: { type: string, nullable: true }",
            "    SimulatePolicyPayload:",
            "      type: object",
            "      required: [tool_name]",
            "      properties:",
            "        tool_name: { type: string }",
            "        path: { type: string, nullable: true }",
            "        agent_id: { type: string, nullable: true }",
            "        estimated_cost_usd: { type: number, nullable: true }",
            "    ResolveEscalationPayload:",
            "      type: object",
            "      required: [action]",
            "      properties:",
            "        action: { type: string, enum: [resume, abort, top_up_budget, reassign] }",
            "        notes: { type: string, nullable: true }",
            "        top_up_usd: { type: number, nullable: true }",
        ]
    )

    schemas_raw = """SymbolNode:
  type: object
  required: [name, path, kind, signature, start_line, end_line, tokens]
  properties:
    name: { type: string }
    path: { type: string }
    kind: { type: string }
    signature: { type: string }
    start_line: { type: integer }
    end_line: { type: integer }
    tokens: { type: integer }
CodeGraphLink:
  type: object
  required: [source, target]
  properties:
    source: { type: string }
    target: { type: string }
CodeGraphResponse:
  type: object
  required: [nodes, links, anomalies]
  properties:
    nodes:
      type: array
      items: { $ref: '#/components/schemas/SymbolNode' }
    links:
      type: array
      items: { $ref: '#/components/schemas/CodeGraphLink' }
    anomalies:
      type: array
      items: { type: string }
GraphSummary:
  type: object
  required: [node_count, edge_count, file_count]
  properties:
    node_count: { type: integer }
    edge_count: { type: integer }
    file_count: { type: integer }
GraphRebuildResponse:
  type: object
  required: [status, dry_run]
  properties:
    status: { type: string }
    dry_run: { type: boolean }
    summary: { $ref: '#/components/schemas/GraphSummary', nullable: true }
SymbolNodeList:
  type: array
  items: { $ref: '#/components/schemas/SymbolNode' }
ResolveResponse:
  type: object
  required: [symbols, budget, accumulated_tokens, truncation_estimate]
  properties:
    symbols:
      type: array
      items: { $ref: '#/components/schemas/SymbolNode' }
    budget: { type: integer }
    accumulated_tokens: { type: integer }
    truncation_estimate: { type: boolean }"""
    # Parse the multiline string and split by lines, prefixing each line with two spaces (since we are outputting under schemas)
    for schema_line in schemas_raw.strip().split("\n"):
        lines.append("    " + schema_line)
    
    OPENAPI.write_text("\n".join(lines) + "\n", encoding="utf-8")


def write_api_reference(routes: list[Route]) -> None:
    version = current_version()
    lines = [
        "# Tadpole OS API Reference",
        "",
        "> [!IMPORTANT]",
        "> **AI Assist Note (Knowledge Heritage)**:",
        '> This document is part of the "Sovereign Reality" documentation.',
        "> - **@docs ARCHITECTURE:Documentation**",
        "> - **Failure Path**: Information drift, legacy terminology, or documentation mismatch.",
        "> - **Telemetry Link**: Cross-reference with `execution/parity_guard.py` results.",
        ">",
        "> ### AI Assist Note",
        "> API reference generated from `server-rs/src/router.rs`.",
        ">",
        "> ### Debugging & Observability",
        "> Traceability via `execution/parity_guard.py`.",
        "",
        f"**Version**: {version}",
        "**Source of truth**: `server-rs/src/router.rs`",
        "",
        "The Rust engine binds to `127.0.0.1:8000` by default and nests application routes under `/v1`.",
        "",
        "## Authentication",
        "",
        "The current shared bearer credential is an operator capability. Middleware records successful verification in a typed request extension consumed by task dispatch. `x-tadpole-role`, `user_id`, and `auto_resume` do not establish identity or role. `auto_resume` controls the authenticated operator's suspension preference. Separately authenticated tenant roles are outside the current authentication model.",
        "",
        "Public routes:",
        "",
    ]
    for route in routes:
        if route.public:
            lines.append(f"- `{route.method} {route.path}`")
    lines.extend(
        [
            "",
            "Protected routes require:",
            "",
            "```http",
            "Authorization: Bearer <NEURAL_TOKEN>",
            "```",
            "",
            "Protected WebSocket routes (`GET /v1/engine/ws`, `GET /v1/engine/live-voice`) require token authentication via the WebSocket subprotocol header:",
            "",
            "```http",
            "Sec-WebSocket-Protocol: bearer.<NEURAL_TOKEN>",
            "```",
            "",
        ]
    )

    grouped: dict[str, list[Route]] = {}
    for route in routes:
        grouped.setdefault(tag_for(route.path), []).append(route)

    for tag in sorted(grouped):
        title = tag.replace("-", " ").title()
        lines.extend([f"## {title}", ""])
        if tag == "agents":
            lines.extend(
                [
                    "Successful agent deletion commits dependent database cleanup before removing the live agent, aborting its runner, and clearing its retained mission receipts. A rejected deletion preserves the live identity and runner. Cancellation and preemption of a retained agent preserve acknowledged provider usage under the server-created mission/run identity; caller-supplied identity properties do not replace that ownership.",
                    "",
                ]
            )
        lines.extend(["| Method | Path | Handler | Notes |", "| --- | --- | --- | --- |"])
        for route in grouped[tag]:
            if route.path in ("/v1/engine/ws", "/v1/engine/live-voice"):
                note = "Protected (WS Subprotocol)"
            else:
                note = "Public" if route.public else "Protected"
            if route.feature_note:
                note = f"{note}; {route.feature_note}"
            lines.append(f"| `{route.method}` | `{route.path}` | `{route.handler}` | {note} |")
        lines.append("")

    lines.append("[//]: # (Metadata: [API_REFERENCE])")
    API_REFERENCE.write_text("\n".join(lines) + "\n", encoding="utf-8")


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
