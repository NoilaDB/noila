# Security policy

## Supported versions

Noila is pre-alpha and has no releases yet.

Once releases exist, security fixes ship as a new patch release of the latest version. Older versions do not receive fixes; there is no backport branch and no automatic rollback.

## Reporting a vulnerability

Please do not report vulnerabilities in public issues, discussions or pull requests.

Report them privately, using GitHub's private vulnerability reporting:

1. Open <https://github.com/noiladb/noila/security/advisories/new>, or go to the repository's **Security** tab and choose **Report a vulnerability**.
2. Describe:
   - the issue;
   - the affected version and operating system;
   - the steps to reproduce;
   - the impact you expect.

This is the only channel for security reports. There is no security email address.

## What happens next

The report and the discussion stay private between you and the maintainer, inside the draft advisory. The maintainer confirms the issue, prepares a fix, and publishes the advisory together with the fixed release. You are credited in the advisory unless you ask not to be.

## Scope

Reports in these areas matter most:

- Exposure of stored secrets: passwords, API keys or private keys, from the OS credential store, the encrypted vault, logs, IPC messages or the user interface.
- Bypassing the AI policy engine. Examples: getting the AI assistant to run a write, DDL or destructive statement without the confirmation its mode requires, or turning on automatic writes on a connection tagged as production.
- Bypassing the verification of update signatures.
- Running remote or injected script in the app window, for example through database content, AI output or release notes, or bypassing its content security policy or permissions.
- Bypassing TLS certificate checks or SSH host key verification.

Out of scope:

- vulnerabilities in database servers, AI providers or the operating system themselves;
- attacks that require an already compromised user account or machine.
