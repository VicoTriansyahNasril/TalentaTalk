"""`ai.v1.Pronunciation` — scores a recording against the target IPA."""

import asyncio
import logging
from concurrent.futures import Executor

import grpc

from talentatalk_ai.pronunciation import InvalidScoreInputError, PhonemeScorer
from talentatalk_ai.pronunciation.align import Status
from talentatalk_ai.proto.ai.v1 import pronunciation_pb2, pronunciation_pb2_grpc

log = logging.getLogger(__name__)

_STATUS = {
    Status.CORRECT: pronunciation_pb2.PHONEME_STATUS_CORRECT,
    Status.SUBSTITUTED: pronunciation_pb2.PHONEME_STATUS_SUBSTITUTED,
    Status.MISSING: pronunciation_pb2.PHONEME_STATUS_MISSING,
    Status.EXTRA: pronunciation_pb2.PHONEME_STATUS_EXTRA,
}


class PronunciationService(pronunciation_pb2_grpc.PronunciationServicer):
    def __init__(self, scorer: PhonemeScorer, executor: Executor | None = None) -> None:
        self._scorer = scorer
        self._executor = executor

    async def Score(  # noqa: N802 - gRPC method name
        self, request: pronunciation_pb2.ScoreRequest, context: grpc.aio.ServicerContext
    ) -> pronunciation_pb2.ScoreResponse:
        loop = asyncio.get_running_loop()
        error: tuple[grpc.StatusCode, str] | None = None
        try:
            outcome = await loop.run_in_executor(
                self._executor,
                self._scorer.score,
                request.audio.data,
                request.audio.mime_type,
                request.target_text,
                request.target_ipa,
            )
        except InvalidScoreInputError as err:
            error = (grpc.StatusCode.INVALID_ARGUMENT, str(err))
        except Exception:
            log.exception("pronunciation scoring failed")
            error = (grpc.StatusCode.INTERNAL, "scoring failed")
        if error is not None:
            await context.abort(*error)
        return pronunciation_pb2.ScoreResponse(
            score=outcome.score,
            spoken_ipa=outcome.spoken_ipa,
            target_ipa=outcome.target_ipa,
            phonemes=[
                pronunciation_pb2.PhonemeResult(
                    expected=p.expected, spoken=p.spoken, status=_STATUS[p.status]
                )
                for p in outcome.phonemes
            ],
            model_version=outcome.model_version,
        )
