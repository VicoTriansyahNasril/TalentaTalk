-- M5: conversation and interview sessions, their turns, and the audio of spoken turns.
--
-- A session snapshots its topic (title, description, level) or its interview questions when it
-- starts. Turns are numbered per session (seq). A user turn is answered by exactly one assistant
-- turn (reply_to is unique), which keeps the at-least-once reply job idempotent. All three tables
-- belong to one user in one organization; RLS admits only that user (admin read access = M6).

CREATE TABLE conversation_sessions (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    organization_id  uuid NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    user_id          uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    kind             text NOT NULL CHECK (kind IN ('conversation', 'interview')),
    topic_id         uuid REFERENCES conversation_topics (id) ON DELETE SET NULL,
    title            text NOT NULL,
    context          text NOT NULL DEFAULT '',
    level            text CHECK (level IN ('beginner', 'intermediate', 'advanced')),
    -- Interview only: snapshot of the questions, in order (array of strings).
    questions        jsonb NOT NULL DEFAULT '[]'::jsonb CHECK (jsonb_typeof(questions) = 'array'),
    status           text NOT NULL DEFAULT 'active'
                     CHECK (status IN ('active', 'summarizing', 'completed')),
    avg_wpm          real CHECK (avg_wpm >= 0),
    summary          jsonb,
    started_at       timestamptz NOT NULL DEFAULT now(),
    ended_at         timestamptz,
    completed_at     timestamptz,
    updated_at       timestamptz NOT NULL DEFAULT now(),
    CHECK ((status = 'active') = (ended_at IS NULL)),
    CHECK ((status = 'completed') = (completed_at IS NOT NULL))
);
CREATE INDEX conversation_sessions_user_idx ON conversation_sessions (organization_id, user_id, id DESC);
CREATE INDEX conversation_sessions_topic_idx ON conversation_sessions (topic_id);

CREATE TABLE conversation_turns (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    session_id       uuid NOT NULL REFERENCES conversation_sessions (id) ON DELETE CASCADE,
    organization_id  uuid NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    user_id          uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    seq              int NOT NULL CHECK (seq > 0),
    role             text NOT NULL CHECK (role IN ('user', 'assistant')),
    -- User turns: typed text or a recording (transcribed by the reply job).
    input            text CHECK (input IN ('text', 'audio')),
    status           text NOT NULL DEFAULT 'done' CHECK (status IN ('queued', 'processing', 'done', 'failed')),
    text             text NOT NULL DEFAULT '',
    reply_to         uuid UNIQUE REFERENCES conversation_turns (id) ON DELETE CASCADE,
    wpm              real CHECK (wpm >= 0),
    speech_seconds   real CHECK (speech_seconds >= 0),
    duration_ms      int CHECK (duration_ms >= 0),
    -- User turns: [{excerpt, message, suggestion}] from the reply's feedback.
    grammar_issues   jsonb,
    feedback         text,
    model_version    text,
    error_code       text CHECK (error_code IN ('audio_invalid', 'no_speech', 'ai_unavailable', 'reply_failed')),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT conversation_turns_seq_key UNIQUE (session_id, seq),
    CHECK ((role = 'user') = (input IS NOT NULL)),
    CHECK ((status = 'failed') = (error_code IS NOT NULL))
);
CREATE INDEX conversation_turns_owner_idx ON conversation_turns (organization_id, user_id);

CREATE TABLE conversation_audio (
    turn_id          uuid PRIMARY KEY REFERENCES conversation_turns (id) ON DELETE CASCADE,
    organization_id  uuid NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    user_id          uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    mime_type        text NOT NULL,
    data             bytea NOT NULL,
    created_at       timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX conversation_audio_owner_idx ON conversation_audio (organization_id, user_id);

DO $$
DECLARE t text;
BEGIN
    FOREACH t IN ARRAY ARRAY['conversation_sessions', 'conversation_turns', 'conversation_audio'] LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format(
            'CREATE POLICY %I ON %I
               USING (organization_id = app_org_id() AND user_id = app_user_id())
               WITH CHECK (organization_id = app_org_id() AND user_id = app_user_id())',
            t || '_own', t);
    END LOOP;
END $$;
