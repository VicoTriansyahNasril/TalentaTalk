-- M7 metrics: queue gauges across organizations for `/metrics` (counts only, no payloads).
CREATE FUNCTION job_stats()
RETURNS TABLE (kind text, status text, jobs bigint, oldest_due_seconds double precision)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public AS
$$
    SELECT j.kind, j.status::text, count(*),
           coalesce(max(extract(epoch FROM now() - j.run_after))
                    FILTER (WHERE j.status = 'queued' AND j.run_after <= now()), 0)::float8
    FROM jobs j
    GROUP BY j.kind, j.status
    ORDER BY j.kind, j.status
$$;

REVOKE ALL ON FUNCTION job_stats() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION job_stats() TO app_runtime;
