"""Placeholders for RPCs of later milestones (UNIMPLEMENTED with the delivering milestone)."""

from collections.abc import AsyncIterator

import grpc

from talentatalk_ai.proto.ai.v1 import (
    conversation_pb2,
    conversation_pb2_grpc,
    speech_pb2,
    speech_pb2_grpc,
)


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
