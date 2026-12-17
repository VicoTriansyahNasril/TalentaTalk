"""`ai.v1.Conversation` — streamed replies with grammar feedback, and end-of-session summaries."""

import logging
from collections.abc import AsyncIterator

import grpc

from talentatalk_ai.conversation import PROMPT_VERSION, parse_feedback, parse_summary, prompts
from talentatalk_ai.llm.base import ChatTurn, LlmProvider, LlmUnavailableError
from talentatalk_ai.proto.ai.v1 import conversation_pb2, conversation_pb2_grpc

log = logging.getLogger(__name__)

MAX_USER_TEXT = 4000

_KIND = {
    conversation_pb2.SESSION_KIND_INTERVIEW: "interview",
    conversation_pb2.SESSION_KIND_CONVERSATION: "conversation",
}


def _history(turns) -> list[ChatTurn]:
    return [
        ChatTurn("assistant" if t.role == conversation_pb2.ROLE_ASSISTANT else "user", t.text)
        for t in turns
        if t.text.strip()
    ]


class ConversationService(conversation_pb2_grpc.ConversationServicer):
    def __init__(self, provider: LlmProvider) -> None:
        self._provider = provider

    @property
    def model_version(self) -> str:
        return f"{self._provider.model}/{PROMPT_VERSION}"

    async def Reply(  # noqa: N802 - gRPC method name
        self, request: conversation_pb2.ReplyRequest, context: grpc.aio.ServicerContext
    ) -> AsyncIterator[conversation_pb2.ReplyChunk]:
        user_text = request.user_text.strip()
        if not user_text or len(user_text) > MAX_USER_TEXT:
            await context.abort(grpc.StatusCode.INVALID_ARGUMENT, "user_text must be 1-4000 characters")
        kind = _KIND.get(request.kind, "conversation")
        messages = prompts.reply_messages(
            kind, request.context, request.level, _history(request.history), user_text, request.next_question
        )
        error: tuple[grpc.StatusCode, str] | None = None
        try:
            async for delta in self._provider.stream_reply(messages):
                if delta:
                    yield conversation_pb2.ReplyChunk(delta=delta)
            raw = await self._provider.complete_json(prompts.grammar_messages(user_text), "grammar")
        except LlmUnavailableError as err:
            error = (grpc.StatusCode.UNAVAILABLE, f"LLM unavailable: {err}")
        except Exception:
            log.exception("conversation reply failed")
            error = (grpc.StatusCode.INTERNAL, "reply failed")
        if error is not None:
            await context.abort(*error)
        feedback = parse_feedback(raw)
        yield conversation_pb2.ReplyChunk(
            feedback=conversation_pb2.Feedback(
                grammar_issues=[
                    conversation_pb2.GrammarIssue(
                        excerpt=i.excerpt, message=i.message, suggestion=i.suggestion
                    )
                    for i in feedback.issues
                ],
                comment=feedback.comment,
                model_version=self.model_version,
            )
        )

    async def Summarize(  # noqa: N802 - gRPC method name
        self, request: conversation_pb2.SummarizeRequest, context: grpc.aio.ServicerContext
    ) -> conversation_pb2.SummarizeResponse:
        kind = _KIND.get(request.kind, "conversation")
        messages = prompts.summary_messages(kind, request.context, _history(request.history), request.avg_wpm)
        error: tuple[grpc.StatusCode, str] | None = None
        try:
            raw = await self._provider.complete_json(messages, "summary")
        except LlmUnavailableError as err:
            error = (grpc.StatusCode.UNAVAILABLE, f"LLM unavailable: {err}")
        except Exception:
            log.exception("conversation summary failed")
            error = (grpc.StatusCode.INTERNAL, "summary failed")
        if error is not None:
            await context.abort(*error)
        summary = parse_summary(raw)
        return conversation_pb2.SummarizeResponse(
            comment=summary.comment,
            strengths=summary.strengths,
            improvements=summary.improvements,
            model_version=self.model_version,
        )
