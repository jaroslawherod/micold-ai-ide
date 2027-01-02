-- #3512 (sqlite dialect). Never edited once shipped.
-- Every write of a message or its state stamps the state row with a revision, whoever writes it, so a
-- reader takes what changed since it last looked and not the whole history.
ALTER TABLE message_state ADD COLUMN rev BIGINT NOT NULL DEFAULT 0;
-- One writer at a time: a counter is in commit order.
CREATE TABLE message_clock (tenant_id TEXT PRIMARY KEY, rev BIGINT NOT NULL);
CREATE INDEX message_state_by_rev ON message_state (tenant_id, rev);

CREATE TRIGGER message_state_inserted AFTER INSERT ON message_state BEGIN
  INSERT INTO message_clock (tenant_id, rev) VALUES (NEW.tenant_id, 1)
    ON CONFLICT (tenant_id) DO UPDATE SET rev = rev + 1;
  UPDATE message_state SET rev = (SELECT rev FROM message_clock WHERE tenant_id = NEW.tenant_id)
    WHERE tenant_id = NEW.tenant_id AND message_id = NEW.message_id;
END;
CREATE TRIGGER message_state_updated AFTER UPDATE ON message_state WHEN NEW.rev = OLD.rev BEGIN
  INSERT INTO message_clock (tenant_id, rev) VALUES (NEW.tenant_id, 1)
    ON CONFLICT (tenant_id) DO UPDATE SET rev = rev + 1;
  UPDATE message_state SET rev = (SELECT rev FROM message_clock WHERE tenant_id = NEW.tenant_id)
    WHERE tenant_id = NEW.tenant_id AND message_id = NEW.message_id;
END;
CREATE TRIGGER message_updated AFTER UPDATE ON messages BEGIN
  UPDATE message_state SET rev = rev WHERE tenant_id = NEW.tenant_id AND message_id = NEW.id;
END;

-- The periodic queries that do not go through that reader.
CREATE INDEX messages_by_unit ON messages (tenant_id, unit_id, kind, seq);
CREATE INDEX messages_by_event ON messages (tenant_id, event_type, request_id);
CREATE INDEX message_state_unacked ON message_state (tenant_id, message_id) WHERE acked_at IS NULL;
