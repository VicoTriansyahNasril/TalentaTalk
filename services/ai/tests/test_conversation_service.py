import grpc
import pytest
from wavs import silence, tone, wav_bytes

from talentatalk_ai.llm import ChatTurn, FakeLlmProvider, LlmUnavailableError
from talentatalk_ai.proto.ai.v1 import (
    conversation_pb2,
    conversation_pb2_grpc,
    pronunciation_pb2,
    speech_pb2,
    speech_pb2_grpc,
)
from talentatalk_ai.server import build_server

C = conversation_pb2


class DownProvider(FakeLlmProvider):
    async def stream_reply(self, turns: list[ChatTurn]):
        raise LlmUnavailableError("connection refused")
        yield ""  # pragma: no cover


async def start(llm=None):
    server, port, _ = build_server("127.0.0.1:0", llm=llm)
    await server.start()
    return server, grpc.aio.insecure_channel(f"127.0.0.1:{port}")


@pytest.fixture
async def channel():
    server, ch = await start()
    yield ch
    await ch.close()
    await server.stop(grace=None)


async def test_reply_streams_deltas_then_feedback(channel):
    stub = conversation_pb2_grpc.ConversationStub(channel)
    request = C.ReplyRequest(
        kind=C.SESSION_KIND_CONVERSATION,
        context="Remote work",
        history=[C.Turn(role=C.ROLE_ASSISTANT, text="Hi! Let's talk about remote work.")],
        user_text="i like it",
    )
    chunks = [c async for c in stub.Reply(request)]
    deltas = [c.delta for c in chunks if c.WhichOneof("payload") == "delta"]
    assert len(deltas) > 3
    assert "".join(deltas).startswith("Thanks for sharing.")
    last = chunks[-1]
    assert last.WhichOneof("payload") == "feedback"
    assert [i.suggestion for i in last.feedback.grammar_issues] == ["I", "it."]
    assert last.feedback.model_version == "fake-llm-v1/conv-v1"


async def test_interview_reply_uses_next_question(channel):
    stub = conversation_pb2_grpc.ConversationStub(channel)
    request = C.ReplyRequest(
        kind=C.SESSION_KIND_INTERVIEW, user_text="I build APIs.", next_question="Why us?"
    )
    text = "".join([c.delta async for c in stub.Reply(request) if c.WhichOneof("payload") == "delta"])
    assert text.endswith("Next question: Why us?")


async def test_empty_user_text_is_invalid(channel):
    stub = conversation_pb2_grpc.ConversationStub(channel)
    with pytest.raises(grpc.aio.AioRpcError) as err:
        [c async for c in stub.Reply(C.ReplyRequest(user_text="  "))]
    assert err.value.code() == grpc.StatusCode.INVALID_ARGUMENT


async def test_summarize(channel):
    stub = conversation_pb2_grpc.ConversationStub(channel)
    resp = await stub.Summarize(
        C.SummarizeRequest(
            kind=C.SESSION_KIND_INTERVIEW,
            context="Backend",
            history=[
                C.Turn(role=C.ROLE_USER, text="I have built payment systems for five years in Jakarta.")
            ],
            avg_wpm=120,
        )
    )
    assert resp.comment
    assert "Kecepatan bicara sudah alami (120 WPM)" in resp.strengths
    assert resp.model_version == "fake-llm-v1/conv-v1"


async def test_unavailable_llm_maps_to_unavailable():
    server, ch = await start(llm=DownProvider())
    try:
        stub = conversation_pb2_grpc.ConversationStub(ch)
        with pytest.raises(grpc.aio.AioRpcError) as err:
            [c async for c in stub.Reply(C.ReplyRequest(user_text="Hello."))]
        assert err.value.code() == grpc.StatusCode.UNAVAILABLE
    finally:
        await ch.close()
        await server.stop(grace=None)


async def test_transcribe(channel):
    stub = speech_pb2_grpc.SpeechStub(channel)
    audio = pronunciation_pb2.Audio(data=wav_bytes(tone(2000)), mime_type="audio/wav")
    resp = await stub.Transcribe(speech_pb2.TranscribeRequest(audio=audio, language="en-US"))
    assert resp.text and resp.words_per_minute > 0 and resp.model_version == "fake-stt-v1"
    quiet = pronunciation_pb2.Audio(data=wav_bytes(silence(800)), mime_type="audio/wav")
    assert (await stub.Transcribe(speech_pb2.TranscribeRequest(audio=quiet))).text == ""
    with pytest.raises(grpc.aio.AioRpcError) as err:
        await stub.Transcribe(speech_pb2.TranscribeRequest(audio=pronunciation_pb2.Audio(data=b"x")))
    assert err.value.code() == grpc.StatusCode.INVALID_ARGUMENT
