import asyncio
import logging
import signal

import grpc
from grpc_health.v1 import health, health_pb2, health_pb2_grpc

from talentatalk_ai.config import Settings
from talentatalk_ai.proto.ai.v1 import (
    conversation_pb2_grpc,
    pronunciation_pb2_grpc,
    speech_pb2_grpc,
)
from talentatalk_ai.services.stubs import ConversationService, PronunciationService, SpeechService

log = logging.getLogger("talentatalk_ai")

SERVICE_NAMES = ("ai.v1.Pronunciation", "ai.v1.Speech", "ai.v1.Conversation")
MAX_MESSAGE_BYTES = 8 * 1024 * 1024  # audio clips are small; reject anything larger


def build_server(address: str) -> tuple[grpc.aio.Server, int, health.aio.HealthServicer]:
    server = grpc.aio.server(
        options=[
            ("grpc.max_receive_message_length", MAX_MESSAGE_BYTES),
            ("grpc.max_send_message_length", MAX_MESSAGE_BYTES),
        ]
    )
    pronunciation_pb2_grpc.add_PronunciationServicer_to_server(PronunciationService(), server)
    speech_pb2_grpc.add_SpeechServicer_to_server(SpeechService(), server)
    conversation_pb2_grpc.add_ConversationServicer_to_server(ConversationService(), server)

    health_servicer = health.aio.HealthServicer()
    health_pb2_grpc.add_HealthServicer_to_server(health_servicer, server)

    port = server.add_insecure_port(address)
    return server, port, health_servicer


async def mark_serving(health_servicer: health.aio.HealthServicer) -> None:
    serving = health_pb2.HealthCheckResponse.SERVING
    await health_servicer.set("", serving)
    for name in SERVICE_NAMES:
        await health_servicer.set(name, serving)


async def serve(settings: Settings) -> None:
    server, port, health_servicer = build_server(settings.ai_grpc_addr)
    await server.start()
    # Models will be loaded here (once, before reporting SERVING) from M3 on.
    await mark_serving(health_servicer)
    log.info(
        "talentatalk-ai listening on %s (port %d, llm=%s)", settings.ai_grpc_addr, port, settings.llm_provider
    )

    stop = asyncio.Event()
    loop = asyncio.get_running_loop()
    for sig in (signal.SIGINT, signal.SIGTERM):
        loop.add_signal_handler(sig, stop.set)
    await stop.wait()

    log.info("shutting down")
    await health_servicer.enter_graceful_shutdown()
    await server.stop(grace=10)
