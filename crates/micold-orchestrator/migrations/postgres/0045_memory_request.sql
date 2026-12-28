-- #3110 (postgres dialect). Never edited once shipped.

-- The memory request that the worker had: empty when it was the limit, `value_in_force`, as of every
-- record from before; 'unknown' when nobody could tell. A new kind is 'evicted_for_memory'.
ALTER TABLE worker_evidence ADD COLUMN request_in_force TEXT NOT NULL DEFAULT '';
DROP INDEX worker_evidence_once;
CREATE UNIQUE INDEX worker_evidence_once
    ON worker_evidence (tenant_id, unit, kind, value_in_force, request_in_force);

-- Of a proposal for 'memory_request', what its old value comes from: a quantity that the project or
-- the template set apart, or 'the memory limit'.
ALTER TABLE worker_proposals ADD COLUMN old_basis TEXT;
