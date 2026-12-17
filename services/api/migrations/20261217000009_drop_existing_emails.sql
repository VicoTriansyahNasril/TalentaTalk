-- M7: `existing_emails()` looked up addresses in every organization, so a bulk import told an
-- org admin which addresses were registered elsewhere. The API now checks only its own
-- organization (under RLS) and handles other conflicts generically and rate limited.
DROP FUNCTION existing_emails(text[]);
