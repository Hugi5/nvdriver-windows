# Security Policy

## Reporting a Vulnerability

Please do not open a public issue for a security problem.

Report it privately through GitHub's private vulnerability reporting:
go to the **Security** tab of this repository and click **Report a vulnerability**
(or open https://github.com/nvdriver/nvdriver-windows/security/advisories/new directly).
Your report stays private between you and the maintainers until a fix is ready.

If private vulnerability reporting is unavailable for any reason, reach out to a
maintainer privately instead of posting details in a public issue or PR.

## What to Include

- The affected component (for example, the WDDM kernel miniport `nvdriver_wddm.sys`,
  a `DxgkDdiEscape` / IOCTL handler, a user-mode driver component, or a build/install script)
  and how to reproduce the issue.
- What an attacker would need (local unprivileged user access, a specific GPU, a crafted
  escape/IOCTL buffer) and what the impact would be (BSOD/DoS, kernel memory disclosure,
  privilege escalation).
- A fix or patch, if you have one ready.

## Scope

`nvdriver-windows` is under active early development on the `main` branch. Reports against
the current `main` are what we can act on; older snapshots may already be fixed. Issues
specific to the Linux driver should be reported to [`nvdriver/nvdriver`](https://github.com/nvdriver/nvdriver/security/advisories/new).
Forks and downstream packages are maintained separately, so please report issues affecting
them to their own maintainers as well.
