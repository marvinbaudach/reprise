#!/usr/bin/env python3
"""Shared cua-driver payloads for the real desktop pointer route."""

from __future__ import annotations

from typing import Any


def desktop_pointer_payload(x: float, y: float) -> dict[str, Any]:
    """Address `hover` so that the real pointer moves there and stays.

    With a window target `hover` uses a separate pointer instead, which is not the
    one a user moves and not the one the harness measures.
    """
    return {"scope": "desktop", "x": x, "y": y}


def desktop_pointer_position_payload() -> dict[str, Any]:
    """Make `get_desktop_state` read the real pointer without a screenshot."""
    return {"metadata_only": "pointer"}
