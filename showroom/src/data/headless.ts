export const CLI_COMMANDS = [
  { command: 'library summary', nowrap: true },
  { command: 'search "portishead"', nowrap: true },
  { command: 'playlist create "Focus"', nowrap: false },
  { command: 'scan ~/Music', nowrap: true },
  { command: 'instrumental create 481', nowrap: true },
  { command: 'jobs status --batch b-2f9c', nowrap: true },
  { command: 'events tail --since 0', nowrap: true },
  { command: 'concerts list --all --json', nowrap: true },
] as const;
