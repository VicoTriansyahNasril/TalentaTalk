"""M0 placeholders. Each RPC answers UNIMPLEMENTED with the milestone that delivers it."""

from collections.abc import AsyncIterator

import grpc

from talentatalk_ai.proto.ai.v1 import (
    conversation_pb2,
    conversation_pb2_grpc,
    pronunciation_pb2,
    pronunciation_pb2_grpc,
    speech_pb2,
    speech_pb2_grpc,
)


class PronunciationService(pronunciation_pb2_grpc.PronunciationServicer):
    async def Score(  # noqa: N802 - gRPC method name
        self, request: pronunciation_pb2.ScoreRequest, context: grpc.aio.ServicerContext
    ) -> pronunciation_pb2.ScoreResponse:
        await context.abort(grpc.StatusCode.UNIMPLEMENTED, "Pronunciation.Score arrives in M3")


class SpeechService(speech_pb2_grpc.SpeechServicer):
    async def Transcribe(  # noqa: N802
        self, request: speech_pb2.TranscribeRequest, context: grpc.aio.ServicerContext
    ) -> speech_pb2.TranscribeResponse:
        await context.abort(grpc.StatusCode.UNIMPLEMENTED, "Speech.Transcribe arrives in M5")


class ConversationService(conversation_pb2_grpc.ConversationServicer):
    async def Reply(  # noqa: N802
        self, request: conversation_pb2.ReplyRequest, context: grpc.aio.ServicerContext
    ) -> AsyncIterator[conversation_pb2.ReplyChunk]:
        await context.abort(grpc.StatusCode.UNIMPLEMENTED, "Conversation.Reply arrives in M5")
        yield conversation_pb2.ReplyChunk()  # pragma: no cover
