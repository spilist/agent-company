CREATE TABLE workspace_repositories (
    slug TEXT PRIMARY KEY,
    document TEXT NOT NULL CHECK (json_valid(document))
) STRICT;
INSERT INTO workspace_repositories (slug, document) VALUES ('ac', '{"slug":"ac","remote":null,"actor":"upgrade","reason":"The home repository: every record made before repositories existed belongs to it.","recorded_at":"1970-01-01T00:00:00.000Z"}');
PRAGMA user_version = 15;
