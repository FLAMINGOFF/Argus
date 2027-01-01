-- Read state is independent of delivery, muting and task state. An alert
-- retains its event at delivery even if the current event is regrouped later.
ALTER TABLE notification ADD COLUMN event_id TEXT;
ALTER TABLE notification ADD COLUMN opened_at INTEGER;
UPDATE notification SET event_id=coalesce(
  (SELECT event_id FROM task WHERE task.id=notification.task_id),
  (SELECT event_id FROM revision WHERE revision.id=json_extract(notification.body,'$.evidence_refs[0]'))
);
CREATE INDEX notification_page ON notification(at DESC,key DESC);
CREATE INDEX unread ON notification(at) WHERE opened_at IS NULL;
CREATE INDEX report_page ON report(cutoff DESC,revision DESC,id DESC);
CREATE INDEX assessment_window ON assessment(at,task_id,version);
PRAGMA user_version=7;
