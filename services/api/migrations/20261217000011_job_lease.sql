-- M7: long jobs (streamed replies) renew their lease while they run, so another runner does not
-- re-claim them. The claim's attempt number identifies it: a runner whose lease already expired
-- and was re-claimed (attempts + 1) cannot extend the newer claim.
CREATE FUNCTION extend_job_lease(p_id uuid, p_attempts int, p_lease_seconds int)
RETURNS boolean
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path = public AS
$$
    WITH renewed AS (
        UPDATE jobs
        SET locked_until = now() + make_interval(secs => p_lease_seconds), updated_at = now()
        WHERE id = p_id AND status = 'running' AND attempts = p_attempts
        RETURNING 1
    )
    SELECT EXISTS (SELECT 1 FROM renewed)
$$;

REVOKE ALL ON FUNCTION extend_job_lease(uuid, int, int) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION extend_job_lease(uuid, int, int) TO app_runtime;
