#!/usr/bin/env python3
"""Snapshot builders shared by the cua-explore unit tests."""

from __future__ import annotations

import pathlib
import sys

EXPLORE_ROOT = pathlib.Path(__file__).resolve().parents[2] / "scripts" / "cua-explore"
sys.path.insert(0, str(EXPLORE_ROOT))

from oracles import normalize_snapshot  # noqa: E402


def window_element(x=0, y=0, w=1200, h=800, **extra):
    """The depth-0 root cua-driver puts in front of every real snapshot."""
    return {
        "element_index": 0,
        "label": "Reprise",
        "role": "frame",
        "depth": 0,
        "parent_index": None,
        "frame": {"x": x, "y": y, "w": w, "h": h},
        "actions": [],
        "enabled": True,
        **extra,
    }


def snapshot(
    elements, *, state_id="state", width=1200, height=800, window=True, popups=None
):
    raw = {"structuredContent": {"elements": list(elements)}}
    if popups is not None:
        raw["structuredContent"]["popups"] = list(popups)
    if width is not None and height is not None:
        raw["screenshot_width"] = width
        raw["screenshot_height"] = height
    if window is True:
        window = (0, 0, width or 1200, height or 800)
    if window is not None:
        raw["structuredContent"]["elements"].insert(0, window_element(*window))
    return normalize_snapshot(raw, state_id=state_id, captured_ms=0)


SNAPSHOT_ID = "s00000001"


def raw_snapshot(elements, *, width=800, height=600):
    """The envelope cua-driver returns: the snapshot names itself.

    Every element_token embeds that name, and the address contract refuses a
    token it cannot check against one.
    """
    return {
        "snapshot_id": SNAPSHOT_ID,
        "screenshot_width": width,
        "screenshot_height": height,
        "structuredContent": {"elements": list(elements)},
    }


def element(index, label, role="button", x=10, y=10, w=100, h=32, **extra):
    return {
        "element_index": index,
        "element_token": f"{SNAPSHOT_ID}:{index}",
        "label": label,
        "role": role,
        "frame": {"x": x, "y": y, "w": w, "h": h},
        "actions": ["click"] if role in {"button", "row"} else [],
        "enabled": True,
        **extra,
    }


def driver_element(index, label, role, x, y, w, h, *, depth=3, parent_index=0, enabled=True):
    """Exactly the key set cua-driver emits: no 'visible', no 'states'."""
    return {
        "depth": depth,
        "element_index": index,
        "element_token": f"tok-{index}",
        "enabled": enabled,
        "frame": {"x": x, "y": y, "w": w, "h": h},
        "label": label,
        "parent_index": parent_index,
        "role": role,
        "value": "",
    }
