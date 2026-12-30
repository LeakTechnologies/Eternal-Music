# Security policy

Eternal is an early local-first music library and player. It handles local
media, desktop sharing and paired Android clients; it is not yet a hardened
multi-tenant service.

## Reporting a vulnerability

Please report security issues privately through GitHub's "Report a
vulnerability" / Security advisories for this repository. Do not open a public
issue containing exploit details, credentials, pairing codes, host addresses,
private library information or raw logs.

Include only sanitized technical facts: affected version/commit, platform,
observable impact, reproduction steps that avoid real credentials or personal
data, and any proposed mitigation.

## Scope and boundaries

- Desktop and Android clients use pinned TLS host identities and bearer tokens
  stored in platform-protected storage. Plaintext LAN sharing is an explicit
  temporary exception, not a secure default.
- Media paths are resolved through configured roots; clients address catalog
  IDs, not arbitrary filesystem paths.
- Reports and diagnostics must never contain tokens, pairing codes, private
  addresses, personal paths or media metadata.
- Supported builds are preview builds. Public stable updates are designed around
  signed GitHub Releases manifests and production signing keys; until those
  keys and the protected release environment are provisioned, update-channel
  claims remain incomplete. Development host APK serving is not a public
  update channel.

This policy does not claim that the current preview is vulnerability-free. It
sets the private-reporting path and the boundary for sanitized public issue
reports.
