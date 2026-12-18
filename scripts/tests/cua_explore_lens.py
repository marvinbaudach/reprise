"""The recordings predate the search lens's own accessible name (ACC-2, #1502).

Every recording names the header lens (role `toggle button`) "Search all fields",
the label the search box inside the popover also carries. The app now calls the
lens "Show search", so tests that replay a recording read it through this
rename instead of editing the measured fixture.
"""

from __future__ import annotations

import copy
from typing import Any

OLD_LENS_LABEL = "Search all fields"
NEW_LENS_LABEL = "Show search"
LENS_ROLE = "toggle button"


def with_renamed_search_lens(raw: dict[str, Any]) -> dict[str, Any]:
    """A copy of a recorded snapshot whose search lens carries its new name."""
    renamed = copy.deepcopy(raw)
    for item in renamed.get("elements", []):
        if item.get("label") == OLD_LENS_LABEL and item.get("role") == LENS_ROLE:
            item["label"] = NEW_LENS_LABEL
    return renamed
