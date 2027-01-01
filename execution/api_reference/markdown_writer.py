"""
@docs ARCHITECTURE:Infrastructure

### AI Assist Note
**API_REFERENCE.md Documentation Emitter**.

### 🔍 Debugging & Observability
- **Failure Path**: Route parsing or OpenAPI/Markdown generation drift in `api_ref_markdown_writer`.
- **Telemetry Link**: Search `[api_ref_markdown_writer]` in system logs.
"""

from __future__ import annotations

from .discovery import API_REFERENCE, Route, current_version
from .metadata import tag_for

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



# Metadata: [api_ref_markdown_writer]
