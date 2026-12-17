-- M7: recordings move to S3-compatible object storage. The audio tables stay as the index
-- (ownership, RLS, retention) and hold the object key; `data` remains only for recordings
-- stored before M7, which are still served.
ALTER TABLE pronunciation_audio
    ADD COLUMN object_key text,
    ALTER COLUMN data DROP NOT NULL,
    ADD CONSTRAINT pronunciation_audio_location CHECK (data IS NOT NULL OR object_key IS NOT NULL);

ALTER TABLE conversation_audio
    ADD COLUMN object_key text,
    ALTER COLUMN data DROP NOT NULL,
    ADD CONSTRAINT conversation_audio_location CHECK (data IS NOT NULL OR object_key IS NOT NULL);
