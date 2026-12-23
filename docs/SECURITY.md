# Security Policy

<b>English</b> · <a href="SECURITY.uk.md">Українська</a>

Passtuck stores secrets for teams, so we take every report seriously and appreciate the time you spend on it.

## Supported versions

| Version | Supported |
|---|---|
| 1.0.x | Yes |
| Older | No |

Security fixes are released for the latest minor version. Please upgrade before reporting an issue that may already be fixed.

## Reporting a vulnerability

**Do not open a public issue, pull request or discussion for a security problem.**

Report it privately through GitHub: [open a private vulnerability report](https://github.com/passtuck/download/security/advisories/new). Only the maintainers can see the report.

Please include:
- the affected version or commit
- a description of the issue and its impact
- steps to reproduce, a proof of concept or the affected endpoint
- any suggested fix, if you have one

Please do not include real user data or real secrets in the report.

## What to expect

| Step | Target time |
|---|---|
| Acknowledgement of your report | 3 business days |
| Initial assessment and severity | 7 business days |
| Fix for critical and high severity issues | 30 days |
| Fix for medium and low severity issues | Next planned release |

We will keep you updated while we work on the fix, agree on a disclosure date with you, and credit you in the release notes unless you prefer to stay anonymous.

## Scope

In scope:
- the desktop app for Windows, macOS and Linux built with Electron
- escaping the renderer sandbox, unsafe navigation or opening of external links
- the auto-updater, release manifests and the packaged installers

Out of scope:
- vulnerabilities that require a compromised user device or a malicious browser extension
- missing security headers that have no demonstrated impact
- rate limits that can only be bypassed with a large botnet
- reports produced only by automated scanners without a working proof of concept
- social engineering of maintainers or users
- issues in third-party dependencies that are already publicly known and tracked upstream

## Safe harbor

We will not take legal action against research that:
- is done in good faith and only against your own installation or test accounts
- does not access, modify or delete data that is not yours
- does not degrade the service for other users
- is reported to us privately and not disclosed before a fix is available
