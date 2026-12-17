"""`ai.v1.Speech` — transcription and words per minute."""

import asyncio
import logging
from concurrent.futures import Executor

import grpc

from talentatalk_ai.pronunciation.audio import AudioError
from talentatalk_ai.proto.ai.v1 import speech_pb2, speech_pb2_grpc
from talentatalk_ai.speech import Transcriber

log = logging.getLogger(__name__)


class SpeechService(speech_pb2_grpc.SpeechServicer):
    def __init__(self, transcriber: Transcriber, executor: Executor | None = None) -> None:
        self._transcriber = transcriber
        self._executor = executor

    async def Transcribe(  # noqa: N802 - gRPC method name
        self, request: speech_pb2.TranscribeRequest, context: grpc.aio.ServicerContext
    ) -> speech_pb2.TranscribeResponse:
        loop = asyncio.get_running_loop()
        error: tuple[grpc.StatusCode, str] | None = None
        try:
            result = await loop.run_in_executor(
                self._executor, self._transcriber.transcribe, request.audio.data, request.audio.mime_type
            )
        except AudioError as err:
            error = (grpc.StatusCode.INVALID_ARGUMENT, str(err))
        except Exception:
            log.exception("transcription failed")
            error = (grpc.StatusCode.INTERNAL, "transcription failed")
        if error is not None:
            await context.abort(*error)
        return speech_pb2.TranscribeResponse(
            text=result.text,
            speech_seconds=result.speech_seconds,
            words_per_minute=result.words_per_minute,
            model_version=result.model_version,
        )
