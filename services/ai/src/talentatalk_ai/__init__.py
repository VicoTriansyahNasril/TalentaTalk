"""TalentaTalk AI service: stateless gRPC inference (pronunciation, speech, conversation)."""

import asyncio
import logging


def main() -> None:
    from talentatalk_ai.config import Settings
    from talentatalk_ai.server import serve

    logging.basicConfig(
        level=logging.INFO,
        format='{"ts":"%(asctime)s","level":"%(levelname)s","logger":"%(name)s","msg":"%(message)s"}',
    )
    asyncio.run(serve(Settings()))
