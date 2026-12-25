# Review instructions

Important means a wrong forecast or time, a leaked exact location or secret, a broken API contract, or an upstream failure that isn't handled. Everything else is a nit. Report at most three nits.

Skip `api/openapi.json`, `*.lock`, `*.snap`, `fixtures/recorded/` and anything `./verify` checks.

Always check:
- units and time zones at every provider boundary
- an exact pin can't reach a log, URL, cache, database row or error message
- each new endpoint has a test for missing or stale upstream data
