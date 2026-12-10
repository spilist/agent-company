-- A comment that answers a work report is anchored to that report and to the
-- report's commit as recorded at write time. The commit is copied, not read
-- from a head, because the head moves after the report.
ALTER TABLE workspace_comments ADD COLUMN report TEXT;
ALTER TABLE workspace_comments ADD COLUMN report_commit TEXT;
CREATE INDEX workspace_comment_reports ON workspace_comments(report) WHERE report IS NOT NULL;
PRAGMA user_version = 22;
