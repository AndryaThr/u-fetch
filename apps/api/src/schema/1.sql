-- Un seul compte : la contrainte sur `id` l'impose.
CREATE TABLE admin (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  email TEXT NOT NULL,
  password_hash TEXT NOT NULL,
  totp_salt TEXT,
  totp_step INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE recovery (code_hash TEXT PRIMARY KEY) WITHOUT ROWID;
CREATE TABLE sessions (
  token_hash TEXT PRIMARY KEY,
  csrf TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  seen_at INTEGER NOT NULL
) WITHOUT ROWID;
CREATE TABLE audit (
  id INTEGER PRIMARY KEY,
  at INTEGER NOT NULL,
  action TEXT NOT NULL,
  detail TEXT NOT NULL DEFAULT ''
);
CREATE TABLE feedback (
  id INTEGER PRIMARY KEY,
  ticket TEXT NOT NULL UNIQUE,
  created_at INTEGER NOT NULL,
  kind TEXT NOT NULL,
  title TEXT NOT NULL,
  message TEXT NOT NULL,
  steps TEXT NOT NULL DEFAULT '',
  expected TEXT NOT NULL DEFAULT '',
  actual TEXT NOT NULL DEFAULT '',
  email TEXT NOT NULL DEFAULT '',
  source TEXT NOT NULL,
  version TEXT NOT NULL DEFAULT '',
  system TEXT NOT NULL DEFAULT '',
  language TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'new',
  duplicate_of TEXT REFERENCES feedback (ticket) ON DELETE SET NULL,
  note TEXT NOT NULL DEFAULT '',
  closed_at INTEGER,
  content_hash TEXT NOT NULL UNIQUE
);
CREATE INDEX feedback_date ON feedback (created_at);
CREATE INDEX feedback_kind ON feedback (kind, created_at);
CREATE INDEX feedback_status ON feedback (status, created_at);
CREATE INDEX feedback_version ON feedback (version);
CREATE INDEX feedback_system ON feedback (system);
CREATE INDEX feedback_duplicate ON feedback (duplicate_of);
CREATE TABLE feedback_history (
  id INTEGER PRIMARY KEY,
  feedback INTEGER NOT NULL REFERENCES feedback (id) ON DELETE CASCADE,
  at INTEGER NOT NULL,
  status TEXT NOT NULL
);
CREATE INDEX history_feedback ON feedback_history (feedback);
CREATE TABLE downloads (
  id INTEGER PRIMARY KEY,
  at INTEGER NOT NULL,
  version TEXT NOT NULL,
  file TEXT NOT NULL,
  system TEXT NOT NULL,
  kind TEXT NOT NULL
);
CREATE INDEX downloads_at ON downloads (at);
CREATE TABLE daily (
  day INTEGER NOT NULL,
  metric TEXT NOT NULL,
  key TEXT NOT NULL,
  count INTEGER NOT NULL,
  PRIMARY KEY (metric, day, key)
) WITHOUT ROWID;
