#!/usr/bin/env python3
"""Central vocabulary for CUA roles and stable Reprise surface labels."""

from __future__ import annotations

from typing import Any, Mapping


CANONICAL_ROW_ROLE = "row"

# Every spelling variant seen from cua-driver or Atspi.get_role_name(), folded
# onto one token. This is the only place that knows about spellings; the
# geometry matcher and the hover sweep both go through canonical_role. Each
# entry was measured, never guessed, and an unknown spelling still falls
# through unchanged so it fails visibly where it is used.
ROLE_ALIASES: Mapping[str, str] = {
    "list item": CANONICAL_ROW_ROLE,
    "listitem": CANONICAL_ROW_ROLE,
    "table row": CANONICAL_ROW_ROLE,
    "tablerow": CANONICAL_ROW_ROLE,
    "tree item": CANONICAL_ROW_ROLE,
    "treeitem": CANONICAL_ROW_ROLE,
    "push button": "button",
    "pushbutton": "button",
    "togglebutton": "toggle button",
    "checkbox": "check box",
    "radiobutton": "radio button",
    "menuitem": "menu item",
    "table cell": "grid cell",
    "tablecell": "grid cell",
    "gridcell": "grid cell",
    "tree grid": "table",
    "treegrid": "table",
    "frame": "window",
    "grouping": "group",
    "scrollbar": "scroll bar",
}

# Measured over all 1020 recorded snapshots of the 2026-08-10 exploratory run
# (GTK 4.22, Reprise edd458e8df): 27 distinct action names, exactly one of them
# invocable. Structural means assistive technology may call it, but it is not a
# user affordance - GTK4 puts listitem.scroll-to on every row and cell of a
# ColumnView, list.select-all on every list, and the win.*/window.*/default.*
# GActions on the window itself.
#
# cua-driver 0.73 (GTK 4.22) exposes more of them, measured over the 2026-12-06
# run (seed 11, 5 missions): clipboard.*, selection.*, link.* and menu.popup on
# every heading and label, navigation.pop on the page group, the tracklist.*
# context-menu GActions on the track list, podcasts.* and radio.* GActions on
# the source pages' containers and seek.explain-color-scale on the position
# slider. All are widget-scope GActions that assistive technology may call, not
# something a user clicks; counting them made the LIBRARY, SMART and PLAYLISTS
# headings and the position slider look like targets.
STRUCTURAL_ACTION_PREFIXES = (
    "listitem.",
    "list.",
    "win.",
    "window.",
    "default.",
    "clipboard.",
    "selection.",
    "link.",
    "menu.",
    "navigation.",
    "tracklist.",
    "podcasts.",
    "radio.",
    "seek.",
    # Still reported as unclassified after the 2026-12-06 run: the entry and
    # editable-label widget actions (`editing.*`, `misc.*`, `text.*`), the stats
    # songs row's context menu (`song.*`, stats_songs_row_actions.rs) and the
    # bottom sheet's `sheet.close`. Same kind: widget-scope GActions.
    "editing.",
    "misc.",
    "text.",
    "song.",
    "sheet.",
)
# `activate` (a source card's header button, and the search box) and `clear`
# (the search box) were measured on 0.73 next to `click`; each is a real control.
MEASURED_INVOCABLE_ACTIONS = frozenset({"click", "activate", "clear"})

# Only the spellings that really denote a row - ROLE_ALIASES also carries
# button, cell and window variants now, and folding those in here would have
# made the row matcher accept everything.
ROW_ROLES = frozenset(
    {CANONICAL_ROW_ROLE}
    | {
        spelling
        for spelling, canonical in ROLE_ALIASES.items()
        if canonical == CANONICAL_ROW_ROLE
    }
)
BUTTON_ROLES = frozenset(
    {
        "button",
        "push button",
        "toggle button",
        "link",
        "check box",
        "radio button",
        "menu item",
    }
)
SOFT_HOVER_ROLES = frozenset(
    {CANONICAL_ROW_ROLE, "cell", "tab", "chip", "cover tile"}
)
# The driver spells a GTK text entry "text box"; the tag editor fields use it.
ENTRY_ROLES = frozenset({"entry", "search box", "text field", "text box"})
VALUE_BEARING_ROLES = frozenset({*ENTRY_ROLES, "slider", "spin button"})
# A column header is not in cua-driver's element list at all. The harness adds
# one element per header from its own accessibility walk (see
# `atspi_geometry.column_header_elements`), and a header click sorts the list, so
# it is an action target although the hover sweep has no contract for it.
COLUMN_HEADER_ROLE = "column header"
COLUMN_HEADER_LABEL_SUFFIX = " column header"
ACTIONABLE_ROLES = frozenset(
    {*BUTTON_ROLES, *SOFT_HOVER_ROLES, *ENTRY_ROLES, "switch", COLUMN_HEADER_ROLE}
)
WINDOW_ROLES = frozenset({"window", "frame", "dialog", "application"})
BUSY_ROLES = frozenset({"progress bar", "spinner", "status", "statusbar"})
BUSY_WORDS = (
    "loading",
    "refreshing",
    "scanning",
    "saving",
    "working",
    "progress",
    "queued",
    "waiting",
)
OFFLINE_WORDS = ("offline", "no connection", "needs network", "queued offline")
# The offline banner's action reads "Try again" (SOURCE_TRY_AGAIN); older copy said "Retry".
RETRY_WORDS = ("retry", "try again")
# The offline banner headline is SOURCE_OFFLINE; older copy said "No connection".
OFFLINE_STATUS_WORDS = ("you're offline", "no connection")
# The search box inside the popover, and the header lens that opens it. They
# carry different names (ACC-2, issue #1502); the lens used to share the box's.
SEARCH_ENTRY_LABEL = "Search all fields"
SEARCH_TOGGLE_LABEL = "Show search"
SIDEBAR_TOGGLE_LABEL = "Toggle sidebar"
# The remove button of the chip a closed search leaves behind (REMOVE_SEARCH_LABEL).
SEARCH_CHIP_REMOVE_PREFIX = "Remove search: "

# Static labels mirrored from sidebar_rebuild.rs and its section headings.
KNOWN_SECTION_LABELS = (
    "Music",
    "Podcasts",
    "YouTube",
    "Radio",
    "Queue",
    "Playlists",
    "Releases",
    "Concerts",
    "My Stats",
    "Import Errors",
    "Missing Files",
    "Library Doctor",
)


def column_header_label(column: str) -> str:
    """The label the harness gives a column header, distinct from every other node.

    The tree's own name for the header is the bare column name, which is also the
    name of the facet "Year" in the Add filter popover and of the "Title" field in
    the tag dialog. A target is resolved by label, so the bare name would be
    ambiguous exactly when two of them are on screen.
    """
    return f"{str(column).strip()}{COLUMN_HEADER_LABEL_SUFFIX}"


def canonical_role(role: str) -> str:
    """Return the stable role spelling used by every harness consumer."""
    normalized = str(role or "unknown").strip().casefold()
    return ROLE_ALIASES.get(normalized, normalized)


def _action_tokens(names: Any) -> tuple[str, ...]:
    """Fold whatever an element carries under "actions" onto comparable tokens.

    Two measured defects meet here. An element with `"actions": null` reaches
    `driver._target` through `.get("actions", ())` - the default never fires,
    and iterating None raised a TypeError that ended the run. And
    `oracles.normalize_snapshot` lowercases the names while
    `atspi_geometry._action_names` hands them through verbatim, so the same
    node was classified twice under two spellings.
    """
    if names is None:
        return ()
    # A lone string is one action name, not a sequence of characters.
    if isinstance(names, (str, bytes)):
        names = (names,)
    try:
        return tuple(str(name).strip().casefold() for name in names)
    except TypeError:
        return ()


def is_structural_action(name: str) -> bool:
    return str(name).strip().casefold().startswith(STRUCTURAL_ACTION_PREFIXES)


def invocable_actions(names: Any) -> tuple[str, ...]:
    """Keep measured invocable and unknown names visible to the harness."""
    return tuple(name for name in _action_tokens(names) if not is_structural_action(name))


def unknown_action_names(names: Any) -> tuple[str, ...]:
    return tuple(
        name
        for name in _action_tokens(names)
        if not is_structural_action(name) and name not in MEASURED_INVOCABLE_ACTIONS
    )


def is_row(role: str) -> bool:
    return canonical_role(role) == CANONICAL_ROW_ROLE


def is_buttonish(role: str) -> bool:
    return canonical_role(role) in BUTTON_ROLES


def is_entry(role: str) -> bool:
    return canonical_role(role) in ENTRY_ROLES


def hover_strictness(role: str) -> str:
    normalized = canonical_role(role)
    if normalized in BUTTON_ROLES:
        return "strict"
    if normalized in SOFT_HOVER_ROLES:
        return "soft"
    return "skip"
