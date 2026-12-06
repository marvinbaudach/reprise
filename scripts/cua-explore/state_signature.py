#!/usr/bin/env python3
"""The identity of a snapshot as a person could tell it apart."""

from __future__ import annotations

import hashlib
from typing import Any, Iterable


def content_signature(elements: Iterable[Any]) -> str:
    """Hash what the elements show, never what the driver stamped on the response.

    The previous hash covered the whole response, and a 0.73 response carries a
    fresh `snapshot_id`, `capture_id`, per-element `element_token` and the walk
    time on every call: no two snapshots ever shared a signature, so the explorer
    saw the state it had just left as a new one and activated `Music` again.
    Positions stay in, because a re-sorted list keeps every label and moves the
    rows, and the audits read that as a state change.
    """
    payload = repr(
        sorted(
            (
                e.stable_key,
                e.value,
                e.enabled,
                e.visible,
                e.focused,
                e.selected,
                round(e.frame.x),
                round(e.frame.y),
                round(e.frame.width),
                round(e.frame.height),
            )
            for e in elements
        )
    )
    return hashlib.sha256(payload.encode("utf-8")).hexdigest()
