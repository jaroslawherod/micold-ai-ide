-- #3512 (postgres dialect). Never edited once shipped.
-- Every write of a message or its state stamps the state row with a revision, whoever writes it, so a
-- reader takes what changed since it last looked and not the whole history.
ALTER TABLE message_state ADD COLUMN rev BIGINT NOT NULL DEFAULT 0;
CREATE INDEX message_state_by_rev ON message_state (tenant_id, rev);

-- The writing transaction's id: no writer waits for another. A reader starts from the oldest
-- transaction that its last snapshot did not see, so a late commit is not passed over.
CREATE FUNCTION message_state_stamp() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  NEW.rev := pg_current_xact_id()::text::bigint;
  RETURN NEW;
END $$;
CREATE TRIGGER message_state_stamp BEFORE INSERT OR UPDATE ON message_state
FOR EACH ROW EXECUTE FUNCTION message_state_stamp();

CREATE FUNCTION message_stamp() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  UPDATE message_state SET rev = rev WHERE tenant_id = NEW.tenant_id AND message_id = NEW.id;
  RETURN NULL;
END $$;
CREATE TRIGGER message_stamp AFTER UPDATE ON messages
FOR EACH ROW EXECUTE FUNCTION message_stamp();

-- The periodic queries that do not go through that reader.
CREATE INDEX messages_by_unit ON messages (tenant_id, unit_id, kind, seq);
CREATE INDEX messages_by_event ON messages (tenant_id, event_type, request_id);
CREATE INDEX message_state_unacked ON message_state (tenant_id, message_id) WHERE acked_at IS NULL;
