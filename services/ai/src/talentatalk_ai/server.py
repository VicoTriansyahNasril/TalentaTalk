import asyncio
import logging
import signal
from concurrent.futures import ThreadPoolExecutor

import grpc
from grpc_health.v1 import health, health_pb2, health_pb2_grpc

from talentatalk_ai.config import Settings
from talentatalk_ai.pronunciation import (
    HeuristicRecognizer,
    PhonemeRecognizer,
    PhonemeScorer,
    build_recognizer,
)
from talentatalk_ai.proto.ai.v1 import (
    conversation_pb2_grpc,
    pronunciation_pb2_grpc,
    speech_pb2_grpc,
)
from talentatalk_ai.services.pronunciation import PronunciationService
from talentatalk_ai.services.stubs import ConversationService, SpeechService

log = logging.getLogger("talentatalk_ai")

SERVICE_NAMES = ("ai.v1.Pronunciation", "ai.v1.Speech", "ai.v1.Conversation")
MAX_MESSAGE_BYTES = 8 * 1024 * 1024  # audio clips are small; reject anything larger


def build_server(
    address: str,
    recognizer: PhonemeRecognizer | None = None,
    max_workers: int = 4,
) -> tuple[grpc.aio.Server, int, health.aio.HealthServicer]:
    """`recognizer` must already be loaded; defaults to the heuristic one (tests)."""
    # Inference is CPU bound: it runs in a bounded pool, never on the event loop.
    executor = ThreadPoolExecutor(max_workers=max_workers, thread_name_prefix="inference")
    scorer = PhonemeScorer(recognizer or HeuristicRecognizer())
    server = grpc.aio.server(
        options=[
            ("grpc.max_receive_message_length", MAX_MESSAGE_BYTES),
            ("grpc.max_send_message_length", MAX_MESSAGE_BYTES),
        ]
    )
    pronunciation_pb2_grpc.add_PronunciationServicer_to_server(PronunciationService(scorer, executor), server)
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
    # Models are loaded once, before the server reports SERVING.
    recognizer = build_recognizer(settings)
    await asyncio.to_thread(recognizer.load)
    server, port, health_servicer = build_server(settings.ai_grpc_addr, recognizer, settings.max_workers)
    await server.start()
    await mark_serving(health_servicer)
    log.info(
        "talentatalk-ai listening on %s (port %d, scorer=%s, llm=%s)",
        settings.ai_grpc_addr,
        port,
        recognizer.model_version,
        settings.llm_provider,
    )

    stop = asyncio.Event()
    loop = asyncio.get_running_loop()
    for sig in (signal.SIGINT, signal.SIGTERM):
        loop.add_signal_handler(sig, stop.set)
    await stop.wait()

    log.info("shutting down")
    await health_servicer.enter_graceful_shutdown()
    await server.stop(grace=10)
