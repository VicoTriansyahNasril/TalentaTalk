from talentatalk_ai.proto.ai.v1 import pronunciation_pb2 as _pronunciation_pb2
from google.protobuf import descriptor as _descriptor
from google.protobuf import message as _message
from collections.abc import Mapping as _Mapping
from typing import ClassVar as _ClassVar, Optional as _Optional, Union as _Union

DESCRIPTOR: _descriptor.FileDescriptor

class TranscribeRequest(_message.Message):
    __slots__ = ("audio", "language")
    AUDIO_FIELD_NUMBER: _ClassVar[int]
    LANGUAGE_FIELD_NUMBER: _ClassVar[int]
    audio: _pronunciation_pb2.Audio
    language: str
    def __init__(self, audio: _Optional[_Union[_pronunciation_pb2.Audio, _Mapping]] = ..., language: _Optional[str] = ...) -> None: ...

class TranscribeResponse(_message.Message):
    __slots__ = ("text", "speech_seconds", "words_per_minute", "model_version")
    TEXT_FIELD_NUMBER: _ClassVar[int]
    SPEECH_SECONDS_FIELD_NUMBER: _ClassVar[int]
    WORDS_PER_MINUTE_FIELD_NUMBER: _ClassVar[int]
    MODEL_VERSION_FIELD_NUMBER: _ClassVar[int]
    text: str
    speech_seconds: float
    words_per_minute: float
    model_version: str
    def __init__(self, text: _Optional[str] = ..., speech_seconds: _Optional[float] = ..., words_per_minute: _Optional[float] = ..., model_version: _Optional[str] = ...) -> None: ...
