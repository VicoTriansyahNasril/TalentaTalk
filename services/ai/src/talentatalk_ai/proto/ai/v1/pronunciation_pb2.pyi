from google.protobuf.internal import containers as _containers
from google.protobuf.internal import enum_type_wrapper as _enum_type_wrapper
from google.protobuf import descriptor as _descriptor
from google.protobuf import message as _message
from collections.abc import Iterable as _Iterable, Mapping as _Mapping
from typing import ClassVar as _ClassVar, Optional as _Optional, Union as _Union

DESCRIPTOR: _descriptor.FileDescriptor

class PhonemeStatus(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    PHONEME_STATUS_UNSPECIFIED: _ClassVar[PhonemeStatus]
    PHONEME_STATUS_CORRECT: _ClassVar[PhonemeStatus]
    PHONEME_STATUS_SUBSTITUTED: _ClassVar[PhonemeStatus]
    PHONEME_STATUS_MISSING: _ClassVar[PhonemeStatus]
    PHONEME_STATUS_EXTRA: _ClassVar[PhonemeStatus]
PHONEME_STATUS_UNSPECIFIED: PhonemeStatus
PHONEME_STATUS_CORRECT: PhonemeStatus
PHONEME_STATUS_SUBSTITUTED: PhonemeStatus
PHONEME_STATUS_MISSING: PhonemeStatus
PHONEME_STATUS_EXTRA: PhonemeStatus

class Audio(_message.Message):
    __slots__ = ("data", "mime_type")
    DATA_FIELD_NUMBER: _ClassVar[int]
    MIME_TYPE_FIELD_NUMBER: _ClassVar[int]
    data: bytes
    mime_type: str
    def __init__(self, data: _Optional[bytes] = ..., mime_type: _Optional[str] = ...) -> None: ...

class ScoreRequest(_message.Message):
    __slots__ = ("audio", "target_text", "target_ipa", "language")
    AUDIO_FIELD_NUMBER: _ClassVar[int]
    TARGET_TEXT_FIELD_NUMBER: _ClassVar[int]
    TARGET_IPA_FIELD_NUMBER: _ClassVar[int]
    LANGUAGE_FIELD_NUMBER: _ClassVar[int]
    audio: Audio
    target_text: str
    target_ipa: str
    language: str
    def __init__(self, audio: _Optional[_Union[Audio, _Mapping]] = ..., target_text: _Optional[str] = ..., target_ipa: _Optional[str] = ..., language: _Optional[str] = ...) -> None: ...

class PhonemeResult(_message.Message):
    __slots__ = ("expected", "spoken", "status")
    EXPECTED_FIELD_NUMBER: _ClassVar[int]
    SPOKEN_FIELD_NUMBER: _ClassVar[int]
    STATUS_FIELD_NUMBER: _ClassVar[int]
    expected: str
    spoken: str
    status: PhonemeStatus
    def __init__(self, expected: _Optional[str] = ..., spoken: _Optional[str] = ..., status: _Optional[_Union[PhonemeStatus, str]] = ...) -> None: ...

class ScoreResponse(_message.Message):
    __slots__ = ("score", "spoken_ipa", "target_ipa", "phonemes", "model_version")
    SCORE_FIELD_NUMBER: _ClassVar[int]
    SPOKEN_IPA_FIELD_NUMBER: _ClassVar[int]
    TARGET_IPA_FIELD_NUMBER: _ClassVar[int]
    PHONEMES_FIELD_NUMBER: _ClassVar[int]
    MODEL_VERSION_FIELD_NUMBER: _ClassVar[int]
    score: float
    spoken_ipa: str
    target_ipa: str
    phonemes: _containers.RepeatedCompositeFieldContainer[PhonemeResult]
    model_version: str
    def __init__(self, score: _Optional[float] = ..., spoken_ipa: _Optional[str] = ..., target_ipa: _Optional[str] = ..., phonemes: _Optional[_Iterable[_Union[PhonemeResult, _Mapping]]] = ..., model_version: _Optional[str] = ...) -> None: ...
