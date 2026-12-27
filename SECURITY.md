# Security policy

## Report a concern privately

Use the repository's **Security → Report a vulnerability** option if it is available. Otherwise contact the repository owner through an established private channel. Do not use a public issue or pull request for sensitive reports.

Include the affected version, operating system, expected behavior and the smallest reproduction using a throwaway repository. Remove private paths, repository addresses, account details, session identifiers and credentials from all attachments. If a credential was disclosed, revoke or rotate it before sending a report.

## Review boundaries

- Only add workspaces you trust. Git registrations can point to worktrees outside the workspace. Check the scan settings and review the listed sources.
- Review editor mappings and session links before opening external applications. Git remote checks can use the authentication configured on your machine.
- Treat the local database, worktree labels, screenshots, diagnostic output and session indexes as private. Keep them out of version control.
- Try cleanup operations with disposable worktrees first. Confirm the worktree paths and verify that important changes have been saved elsewhere.
- Build the default configuration for normal use. The test driver is intended for controlled test environments.

Reports are evaluated against the current development branch. There is no separate long-term support branch.
