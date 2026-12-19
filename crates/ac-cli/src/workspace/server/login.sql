CREATE TABLE workspace_login_checks (
    prefix TEXT PRIMARY KEY,
    checked_at INTEGER NOT NULL
) STRICT;

INSERT INTO workspace_login_checks(prefix, checked_at)
SELECT rtrim(id, '0123456789'), max(json_extract(document, '$.observed_at'))
FROM workspace_questions
WHERE id GLOB 'login-agy-*-*' AND json_type(document, '$.observed_at') = 'integer'
GROUP BY rtrim(id, '0123456789');

PRAGMA user_version = 28;
