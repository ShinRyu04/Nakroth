# Security Policy

## Supported Versions

Only the latest minor release of **Nakroth** receives active security updates.

| Version | Supported |
| ------- | --------- |
| `1.1.x` | Yes |
| `< 1.1` | No |

## Reporting a Vulnerability

If you discover a security vulnerability in Nakroth (including the IDE, CLI shim, Computer Use bridge, MCP server, Node Extension Host, or Collab Relay):

1. **Do NOT open a public GitHub issue.**
2. Report it privately via [GitHub Private Vulnerability Reporting](https://github.com/ShinRyu04/Nakroth/security/advisories/new).
3. Include:
   - Nakroth version and OS (Windows / Linux / macOS)
   - Clear reproduction steps or proof-of-concept
   - Potential impact and suggested mitigation (if any)

We aim to acknowledge reports within **72 hours** and provide a timeline for remediation once confirmed.

## Security Architecture Notes

- **Computer Use**: Disabled by default (`OFF`). Protected by explicit user consent, `Shift+Esc` / double-`Esc` global kill switch, `blocked_apps` guard, `confirm_destructive` / `read_only` safety modes, and session-scoped `127.0.0.1` token auth.
- **Secret Storage**: API keys are stored encrypted locally (never logged or synced to remote repos).
- **Release Integrity**: Every official release publishes a unified `SHA256SUMS.txt` and `latest.json` manifest for checksum verification.
