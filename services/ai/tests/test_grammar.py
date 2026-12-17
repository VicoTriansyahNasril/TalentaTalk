import json

from talentatalk_ai.conversation import check_grammar, parse_feedback, parse_summary


def messages(text):
    return [i.message for i in check_grammar(text)]


def test_clean_sentence_has_no_issues():
    assert check_grammar("I have worked as a backend developer for three years.") == []
    assert check_grammar("She doesn't have time, but it has been fine!") == []


def test_lowercase_i():
    issues = check_grammar("Yesterday i went to the office and i'm tired.")
    assert [i.suggestion for i in issues] == ["I", "I"]


def test_sentence_start_and_final_punctuation():
    issues = check_grammar("my team is great")
    assert issues[0].excerpt == "my" and issues[0].suggestion == "My"
    assert issues[-1].suggestion == "great."


def test_repeated_word():
    issues = check_grammar("I think the the plan works.")
    assert issues[0].excerpt == "the the" and issues[0].suggestion == "the"


def test_agree_and_third_person():
    assert [i.suggestion for i in check_grammar("I am agree with you.")] == ["agree"]
    assert [i.suggestion for i in check_grammar("He don't like meetings.")] == ["He doesn't"]
    assert [i.suggestion for i in check_grammar("She have two projects.")] == ["She has"]
    assert check_grammar("It have been a long week.") == []


def test_empty_text():
    assert check_grammar("   ") == []


def test_parse_feedback_is_defensive():
    raw = (
        '```json\n{"issues": [{"excerpt": "i", "message": "Kapital", "suggestion": "I"}, 5, {"message": ""}],'
        ' "comment": "Ok"}\n```'
    )
    parsed = parse_feedback(raw)
    assert [(i.excerpt, i.message, i.suggestion) for i in parsed.issues] == [("i", "Kapital", "I")]
    assert parsed.comment == "Ok"
    assert parse_feedback("not json").issues == []
    assert parse_feedback("[1, 2]").comment == ""


def test_parse_summary_caps_items():
    raw = json.dumps({"comment": "Bagus", "strengths": ["a", "b", "c", "d"], "improvements": "x"})
    parsed = parse_summary(raw)
    assert parsed.comment == "Bagus"
    assert parsed.strengths == ["a", "b", "c"]
    assert parsed.improvements == []
