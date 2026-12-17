-- Bulk import must report emails that already exist anywhere (emails are globally unique),
-- but RLS hides users of other organizations. This returns only the matching addresses.
CREATE FUNCTION existing_emails(p_emails text[])
RETURNS TABLE (email text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public AS
$$
    SELECT lower(u.email) FROM users u WHERE lower(u.email) = ANY (p_emails)
$$;

REVOKE ALL ON FUNCTION existing_emails(text[]) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION existing_emails(text[]) TO app_runtime, app_platform;
