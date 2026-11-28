# Security policy

## Reporting a vulnerability

This repository is maintained by Alakazam Labs ("we" below). Please report security problems
**privately**, through GitHub private vulnerability reporting: the **Security** tab of this
repository → **Report a vulnerability**. Do not open a public issue, pull request or
discussion.

Include the commit you used, what you found, and how to reproduce it if you can.

This repository is a benchmark: it is not published as a crate and nothing here is meant to be
shipped.

## Scope

In scope: problems in this harness's code and scripts, for example a way around the trace
download check (`tools/fetch_trace.sh` and its pinned sha256), or a script that writes or deletes
outside the folders it names.

Not in scope: a problem in one of the libraries it measures belongs to that library's own
security policy. For kessel-crdt, report it privately through the Security tab of its
repository, https://github.com/AlakazamLabs/kessel.

## What happens next

1. We acknowledge your report.
2. We confirm the problem, fix it privately, and keep you informed.
3. We credit you when the fix lands, unless you would rather stay anonymous.
