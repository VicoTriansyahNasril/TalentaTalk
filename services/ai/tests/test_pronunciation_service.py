import grpc
import pytest
from wavs import silence, tone, wav_bytes

from talentatalk_ai.proto.ai.v1 import pronunciation_pb2 as pb
from talentatalk_ai.proto.ai.v1 import pronunciation_pb2_grpc
from talentatalk_ai.server import build_server, mark_serving


@pytest.fixture
async def stub():
    server, port, health_servicer = build_server("127.0.0.1:0")
    await server.start()
    await mark_serving(health_servicer)
    async with grpc.aio.insecure_channel(f"127.0.0.1:{port}") as ch:
        yield pronunciation_pb2_grpc.PronunciationStub(ch)
    await server.stop(grace=None)


def request(audio: bytes, ipa: str = "/ˈθɪŋk/", mime: str = "audio/wav") -> pb.ScoreRequest:
    return pb.ScoreRequest(
        audio=pb.Audio(data=audio, mime_type=mime), target_text="think", target_ipa=ipa, language="en-US"
    )


async def test_score_rpc_returns_per_phoneme_results(stub):
    resp = await stub.Score(request(wav_bytes(tone(600) + silence(200))))
    assert resp.target_ipa == "θ ɪ ŋ k"
    assert resp.spoken_ipa == "θ ɪ ŋ"
    assert resp.score == pytest.approx(75.0)
    assert resp.model_version == "heuristic-energy-v1"
    assert [p.status for p in resp.phonemes] == [
        pb.PHONEME_STATUS_CORRECT,
        pb.PHONEME_STATUS_CORRECT,
        pb.PHONEME_STATUS_CORRECT,
        pb.PHONEME_STATUS_MISSING,
    ]
    assert resp.phonemes[3].expected == "k" and resp.phonemes[3].spoken == ""


@pytest.mark.parametrize(
    "req",
    [
        request(b"definitely not a wav"),
        request(wav_bytes(tone(300)), ipa=""),
        request(wav_bytes(tone(300)), mime="audio/ogg"),
        request(wav_bytes(tone(300), width=1)),
    ],
)
async def test_score_rpc_rejects_bad_input(stub, req):
    with pytest.raises(grpc.aio.AioRpcError) as err:
        await stub.Score(req)
    assert err.value.code() == grpc.StatusCode.INVALID_ARGUMENT
