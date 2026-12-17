import json

from talentatalk_ai.conversation import prompts
from talentatalk_ai.llm import ChatTurn, FakeLlmProvider


async def collect(provider, turns):
    return "".join([d async for d in provider.stream_reply(turns)])


async def test_conversation_reply_is_deterministic_and_mentions_topic():
    provider = FakeLlmProvider()
    turns = prompts.reply_messages("conversation", "Remote work", "intermediate", [], "I like it.", "")
    first = await collect(provider, turns)
    assert first == await collect(provider, turns)
    assert first == "Thanks for sharing. What do you find most interesting about Remote work?"
    history = [ChatTurn("assistant", "Hi"), ChatTurn("user", "I like it."), ChatTurn("assistant", first)]
    second = await collect(
        provider, prompts.reply_messages("conversation", "Remote work", "", history, "Yes.", "")
    )
    assert second.startswith("That makes sense. Can you give me a concrete example")


async def test_interview_asks_next_question_then_closes():
    provider = FakeLlmProvider()
    turns = prompts.reply_messages("interview", "Backend", "", [], "I am a developer.", "Why us?")
    assert (await collect(provider, turns)).endswith("Next question: Why us?")
    closing = await collect(provider, prompts.reply_messages("interview", "Backend", "", [], "Because.", ""))
    assert closing.startswith("Thank you, that was the last question.")


async def test_grammar_json_uses_rules():
    provider = FakeLlmProvider()
    raw = await provider.complete_json(prompts.grammar_messages("i am agree"), "grammar")
    data = json.loads(raw)
    assert [i["suggestion"] for i in data["issues"]] == ["I", "agree", "agree."]
    assert data["comment"] == "Ada 3 hal yang bisa diperbaiki."
    clean = json.loads(await provider.complete_json(prompts.grammar_messages("I agree."), "grammar"))
    assert clean["issues"] == []


async def test_summary_json_reflects_wpm_and_answers():
    provider = FakeLlmProvider()
    history = [ChatTurn("assistant", "Tell me about you."), ChatTurn("user", "i like code")]
    data = json.loads(
        await provider.complete_json(
            prompts.summary_messages("interview", "Backend", history, 80.0), "summary"
        )
    )
    assert data["strengths"] == ["Menyelesaikan 1 giliran bicara"]
    assert data["improvements"][0].startswith("Latih kelancaran: kecepatan bicara 80 WPM")
    assert any("tata bahasa" in i for i in data["improvements"])
    empty = json.loads(
        await provider.complete_json(prompts.summary_messages("conversation", "x", [], 0), "summary")
    )
    assert empty == {"comment": "Sesi selesai tanpa jawaban.", "strengths": [], "improvements": []}
