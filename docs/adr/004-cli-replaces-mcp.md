# ADR 004: The CLI replaces the MCP server

## Status

Accepted on 2026-12-17.

## Context

Reprise had two headless surfaces over the same `reprise-core` facades:
`reprise-cli` and `reprise-mcp`, a local stdio MCP server. Agents can run
command-line tools directly, so the second surface duplicated schemas, tests and
gates, and it brought its own SDK dependency with its own advisories. The MCP
server was never part of the Flatpak.

## Decision

Remove `reprise-mcp`. `reprise-cli` is the only headless surface, for scripts
and for agents. The workspace has eight crates.

The core facades, the `org.reprise.Player1` and `org.reprise.DeviceSync1` D-Bus
interfaces and `reprise-runtime-protocol` stay.

## Consequences

- The `rmcp` dependency and the JSON-RPC fixtures are gone.
- The CLI does not yet cover everything the MCP server did. Without a headless
  path for now: Library Doctor scans and tag fixes, device sync, the play queue,
  targeted play, explicit play, pause and stop (the CLI only toggles), volume,
  seek, shuffle and repeat, finding and managing podcasts, YouTube channels and
  radio stations, downloading episodes, reading channel details, the global
  online-sources switch, appending tracks to an existing playlist, artist and
  album search, and reading new releases and cached sources.
  Each one returns as a CLI command when it is needed.
- The `agent.capability.*` settings have no reader any more. Existing rows stay
  in the database untouched.
- An agent client that still has `reprise-mcp` configured must drop that entry.
