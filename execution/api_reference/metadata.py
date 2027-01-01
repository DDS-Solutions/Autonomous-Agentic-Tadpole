"""
@docs ARCHITECTURE:Infrastructure

### AI Assist Note
**OpenAPI Route Metadata, Tags, and Summaries**.

### 🔍 Debugging & Observability
- **Failure Path**: Route parsing or OpenAPI/Markdown generation drift in `api_ref_metadata`.
- **Telemetry Link**: Search `[api_ref_metadata]` in system logs.
"""

from __future__ import annotations

import json
import re
from .discovery import PUBLIC_PATHS, ROOT, Route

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



# Metadata: [api_ref_metadata]
