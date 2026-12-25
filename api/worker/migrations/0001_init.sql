-- Every time is whole seconds since 1970, UTC. STRICT, so that a wrong type is an error and not a surprise.

CREATE TABLE states (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL,
  updated_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE leases (
  key TEXT PRIMARY KEY,
  until INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
CREATE INDEX leases_until ON leases (until);

-- One row per account and clock window: a minute, an hour or a UTC day long.
CREATE TABLE spent (
  account TEXT NOT NULL,
  seconds INTEGER NOT NULL,
  ends_at INTEGER NOT NULL,
  amount REAL NOT NULL,
  PRIMARY KEY (account, seconds, ends_at)
) STRICT, WITHOUT ROWID;
CREATE INDEX spent_ends_at ON spent (ends_at);

CREATE TABLE holds (
  account TEXT PRIMARY KEY,
  until INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
CREATE INDEX holds_until ON holds (until);

-- A phone. Every table with something of its own refers to this one, so that deleting the row deletes it all.
CREATE TABLE installs (
  id TEXT PRIMARY KEY,
  token_hash TEXT NOT NULL UNIQUE,
  made_at INTEGER NOT NULL
) STRICT;
CREATE INDEX installs_made_at ON installs (made_at);

CREATE TABLE moments (
  id TEXT PRIMARY KEY,
  install_id TEXT NOT NULL REFERENCES installs (id) ON DELETE CASCADE,
  region TEXT NOT NULL,
  -- Rounded, such as 51.48,0.00.
  cell TEXT NOT NULL,
  starts_at INTEGER NOT NULL,
  ends_at INTEGER NOT NULL,
  kind TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  progress TEXT NOT NULL,
  next_check_at INTEGER NOT NULL
) STRICT;
CREATE INDEX moments_install ON moments (install_id, created_at);
CREATE INDEX moments_due ON moments (next_check_at);
CREATE INDEX moments_ends_at ON moments (ends_at);

CREATE TABLE reports (
  id TEXT PRIMARY KEY,
  install_id TEXT NOT NULL REFERENCES installs (id) ON DELETE CASCADE,
  cell TEXT NOT NULL,
  kind TEXT NOT NULL,
  happened_at INTEGER NOT NULL,
  made_at INTEGER NOT NULL
) STRICT;
CREATE INDEX reports_install ON reports (install_id, made_at);
CREATE INDEX reports_made_at ON reports (made_at);
