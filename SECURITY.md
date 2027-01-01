# Security policy

Please report security problems privately through
[a security advisory](https://github.com/FablePeak/orbitdesk/security/advisories/new),
not in a public issue. Include what you found, how to reproduce it, and which
version or commit you tested.

Orbitdesk has no release yet; fixes go to `main` and into the next release.

The README's [Security](README.md#security) section describes how sessions,
passwords and the web console are protected.

## The Windows service

The service runs as SYSTEM, and it takes its settings, the permanent password
and who may connect among them, from the account that set it up. A program
running in that account can therefore gain the service's rights. Turn the
service on only where you trust what runs there. We plan to close this by
keeping the service's settings where only administrators can write.

The service is set up only from a folder that administrators alone can change,
such as Program Files. One that an earlier version set up from another folder
goes on as before, and Settings says to set it up again. Do that: until then,
the program the service runs is itself not protected.
