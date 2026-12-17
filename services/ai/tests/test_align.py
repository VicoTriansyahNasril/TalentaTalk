from talentatalk_ai.pronunciation.align import Aligned, Status, align, score


def test_identical_is_all_correct():
    result = align(["θ", "ɪ", "ŋ", "k"], ["θ", "ɪ", "ŋ", "k"])
    assert all(a.status is Status.CORRECT for a in result)
    assert score(result) == 100.0


def test_substitution():
    result = align(["θ", "ɪ", "ŋ", "k"], ["s", "ɪ", "ŋ", "k"])
    assert result[0] == Aligned("θ", "s", Status.SUBSTITUTED)
    assert score(result) == 75.0


def test_missing_and_extra():
    result = align(["θ", "ɪ", "ŋ", "k"], ["θ", "ɪ", "k", "ə"])
    assert result == [
        Aligned("θ", "θ", Status.CORRECT),
        Aligned("ɪ", "ɪ", Status.CORRECT),
        Aligned("ŋ", "", Status.MISSING),
        Aligned("k", "k", Status.CORRECT),
        Aligned("", "ə", Status.EXTRA),
    ]
    # 3 correct out of 4 target + 1 extra.
    assert score(result) == 60.0


def test_empty_spoken_is_all_missing():
    result = align(["ʃ", "ɪ", "p"], [])
    assert [a.status for a in result] == [Status.MISSING] * 3
    assert score(result) == 0.0


def test_deterministic_and_order_preserving():
    target = ["a", "b", "c", "d"]
    spoken = ["b", "x", "d", "e"]
    assert align(target, spoken) == align(target, spoken)
    assert [a.expected for a in align(target, spoken) if a.expected] == target
    assert [a.spoken for a in align(target, spoken) if a.spoken] == spoken


def test_score_rounds_to_one_decimal():
    result = align(["a", "b", "c"], ["a", "x", "y"])
    assert score(result) == 33.3
