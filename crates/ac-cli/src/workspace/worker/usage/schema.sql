PRAGMA max_page_count = 32768;
CREATE TABLE IF NOT EXISTS accounts(
    number INTEGER PRIMARY KEY, provider TEXT, account TEXT, UNIQUE(provider,account)
);
CREATE TABLE IF NOT EXISTS samples(
    provider TEXT, account TEXT, at INTEGER, reset INTEGER, used REAL,
    PRIMARY KEY(provider,account,at)
);
CREATE TABLE IF NOT EXISTS sources(
    source TEXT PRIMARY KEY, cli TEXT, role TEXT, cursor TEXT
);
CREATE TABLE IF NOT EXISTS events(
    source TEXT REFERENCES sources(source), event TEXT, at INTEGER,
    provider TEXT, model TEXT, input INTEGER, read INTEGER, write INTEGER,
    output INTEGER, noncached INTEGER, PRIMARY KEY(source,event)
);
