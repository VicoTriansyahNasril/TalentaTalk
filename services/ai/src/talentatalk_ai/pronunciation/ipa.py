"""IPA string → phoneme tokens.

Material IPA is written by people (`/ˈθɪŋk/`, `θ ɪ ŋ k`, `t͡ʃiːz`), model output is space separated.
Both end up as the same token list so they can be aligned.
"""

# Multi-character phonemes matched greedily (longest first). Length marks attach to the vowel.
_MULTI = sorted(
    ["tʃ", "dʒ", "aɪ", "aʊ", "eɪ", "oʊ", "ɔɪ", "əʊ", "ɪə", "eə", "ʊə", "ts", "dz"],
    key=len,
    reverse=True,
)
_DROP = set("/[]ˈˌ.|‖ˑ'\u0361\u035c\u0329\u032f")  # delimiters, stress, syllable marks, tie bars
_LENGTH = "ː"


def tokenize(text: str) -> list[str]:
    cleaned = "".join(ch for ch in text if ch not in _DROP).strip()
    if not cleaned:
        return []
    words = cleaned.split()
    # Already tokenized (model output or "θ ɪ ŋ k"): every chunk is one phoneme.
    if len(words) > 1 and all(len(w.replace(_LENGTH, "")) <= 2 for w in words):
        return words
    tokens: list[str] = []
    for word in words:
        i = 0
        while i < len(word):
            match = next((m for m in _MULTI if word.startswith(m, i)), word[i])
            i += len(match)
            if i < len(word) and word[i] == _LENGTH:
                match += _LENGTH
                i += 1
            tokens.append(match)
    return tokens
