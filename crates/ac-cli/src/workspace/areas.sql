CREATE TABLE workspace_areas (
    mission TEXT PRIMARY KEY REFERENCES missions(id),
    area TEXT NOT NULL CHECK (length(area) BETWEEN 1 AND 64),
    document TEXT NOT NULL CHECK (json_valid(document))
) STRICT;
PRAGMA user_version = 15;
