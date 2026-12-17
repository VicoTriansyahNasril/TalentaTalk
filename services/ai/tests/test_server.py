import grpc
import pytest
from grpc_health.v1 import health_pb2, health_pb2_grpc

from talentatalk_ai.proto.ai.v1 import pronunciation_pb2, pronunciation_pb2_grpc
from talentatalk_ai.server import build_server, mark_serving


@pytest.fixture
async def channel():
    server, port, health_servicer = build_server("127.0.0.1:0")
    await server.start()
    await mark_serving(health_servicer)
    async with grpc.aio.insecure_channel(f"127.0.0.1:{port}") as ch:
        yield ch
    await server.stop(grace=None)


async def test_health_reports_serving(channel):
    stub = health_pb2_grpc.HealthStub(channel)
    resp = await stub.Check(health_pb2.HealthCheckRequest(service=""))
    assert resp.status == health_pb2.HealthCheckResponse.SERVING
    resp = await stub.Check(health_pb2.HealthCheckRequest(service="ai.v1.Pronunciation"))
    assert resp.status == health_pb2.HealthCheckResponse.SERVING


async def test_score_without_target_is_invalid_argument(channel):
    stub = pronunciation_pb2_grpc.PronunciationStub(channel)
    with pytest.raises(grpc.aio.AioRpcError) as err:
        await stub.Score(pronunciation_pb2.ScoreRequest(target_text="think"))
    assert err.value.code() == grpc.StatusCode.INVALID_ARGUMENT
