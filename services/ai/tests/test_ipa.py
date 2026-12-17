from talentatalk_ai.pronunciation.ipa import tokenize


def test_strips_delimiters_and_stress():
    assert tokenize("/ˈθɪŋk/") == ["θ", "ɪ", "ŋ", "k"]
    assert tokenize("[ʃɪp]") == ["ʃ", "ɪ", "p"]


def test_space_separated_input_is_taken_as_is():
    assert tokenize("tʃ ɜː tʃ") == ["tʃ", "ɜː", "tʃ"]


def test_multi_character_symbols():
    assert tokenize("tʃɜːtʃ") == ["tʃ", "ɜː", "tʃ"]
    assert tokenize("dʒʌdʒ") == ["dʒ", "ʌ", "dʒ"]
    assert tokenize("naɪs") == ["n", "aɪ", "s"]
    assert tokenize("ˈhoʊm") == ["h", "oʊ", "m"]
    assert tokenize("t͡ʃiːz") == ["tʃ", "iː", "z"]


def test_ignores_syllable_marks_and_sentence_spacing():
    assert tokenize("ˌwʌn.ˈtuː") == ["w", "ʌ", "n", "t", "uː"]
    assert tokenize("/aɪ ˈlaɪk ɪt/") == ["aɪ", "l", "aɪ", "k", "ɪ", "t"]


def test_empty():
    assert tokenize("  / /  ") == []
