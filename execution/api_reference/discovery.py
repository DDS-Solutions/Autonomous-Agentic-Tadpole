"""
@docs ARCHITECTURE:Infrastructure

### AI Assist Note
**Axum Router AST Route Discovery**.

### 🔍 Debugging & Observability
- **Failure Path**: Route parsing or OpenAPI/Markdown generation drift in `api_ref_discovery`.
- **Telemetry Link**: Search `[api_ref_discovery]` in system logs.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable

ROOT = Path(__file__).resolve().parents[2]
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

PUBLIC_PATHS = {
    "/v1/engine/health",
    "/health",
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



# Metadata: [api_ref_discovery]
