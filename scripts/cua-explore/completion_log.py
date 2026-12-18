#!/usr/bin/env python3
"""Whether the app has logged that a long operation finished.

A batch tag write shows no progress widget on the library view, so the plan waits
a fixed 27 seconds after Save and the waiting oracle faults every wait. The app
writes one line when the batch is done; reading it lets the deck stop waiting and
stop expecting a waiting state. The line is a contract with the app:
`scripts/tests/cua-explore.sh` checks that the Rust source still emits it.
"""

from __future__ import annotations

import pathlib
from typing import Callable, Sequence

BATCH_COMPLETED_MARKER = "tag-edit batch completed"
BATCH_COMPLETED_SOURCE = "crates/reprise-gnome/src/ui/tag_edit/tag_save_refresh.rs"


class CompletionLog:
    """Counts completion lines the app logged since the last time it was asked."""

    def __init__(
        self,
        paths: Callable[[], Sequence[pathlib.Path]],
        marker: str = BATCH_COMPLETED_MARKER,
    ) -> None:
        self._paths = paths
        self._marker = marker.encode("utf-8")
        self._offsets: dict[pathlib.Path, int] = {}

    def new_completions(self) -> int:
        count = 0
        for path in self._paths():
            offset = self._offsets.get(path, 0)
            try:
                with path.open("rb") as handle:
                    handle.seek(offset)
                    data = handle.read()
            except OSError:
                continue
            # A line the app is still writing is read once it ends, not twice.
            complete = data[: data.rfind(b"\n") + 1]
            self._offsets[path] = offset + len(complete)
            count += complete.count(self._marker)
        return count


class BatchCompletionWatch:
    """Tracks whether the batch the last activation started has finished.

    Only an activation can start a batch, so a completion line that arrives
    during any other step (an earlier save finishing while the deck scrolls) is
    discarded rather than handed to a later, unrelated wait.
    """

    def __init__(self, log: CompletionLog | None) -> None:
        self._log = log
        self._armed = False
        self.done = False

    def begin(self, kind: str) -> bool:
        """Call before a step runs; True when a wait has nothing left to wait for."""
        if self._log is None:
            return False
        completed = self._log.new_completions() > 0
        if kind == "wait":
            self.done = self.done or (completed and self._armed)
            return self.done
        self._armed = kind == "activate"
        self.done = False
        return False

    def end(self, kind: str) -> None:
        """Call after a step; a batch that finished during its trigger step counts."""
        if self._log is None or kind == "wait":
            return
        if self._log.new_completions() and self._armed:
            self.done = True
