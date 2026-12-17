from google.protobuf.internal import containers as _containers
from google.protobuf.internal import enum_type_wrapper as _enum_type_wrapper
from google.protobuf import descriptor as _descriptor
from google.protobuf import message as _message
from collections.abc import Iterable as _Iterable, Mapping as _Mapping
from typing import ClassVar as _ClassVar, Optional as _Optional, Union as _Union

DESCRIPTOR: _descriptor.FileDescriptor

class SessionKind(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    SESSION_KIND_UNSPECIFIED: _ClassVar[SessionKind]
    SESSION_KIND_CONVERSATION: _ClassVar[SessionKind]
    SESSION_KIND_INTERVIEW: _ClassVar[SessionKind]

class Role(int, metaclass=_enum_type_wrapper.EnumTypeWrapper):
    __slots__ = ()
    ROLE_UNSPECIFIED: _ClassVar[Role]
    ROLE_USER: _ClassVar[Role]
    ROLE_ASSISTANT: _ClassVar[Role]
SESSION_KIND_UNSPECIFIED: SessionKind
SESSION_KIND_CONVERSATION: SessionKind
SESSION_KIND_INTERVIEW: SessionKind
ROLE_UNSPECIFIED: Role
ROLE_USER: Role
ROLE_ASSISTANT: Role

class Turn(_message.Message):
    __slots__ = ("role", "text")
    ROLE_FIELD_NUMBER: _ClassVar[int]
    TEXT_FIELD_NUMBER: _ClassVar[int]
    role: Role
    text: str
    def __init__(self, role: _Optional[_Union[Role, str]] = ..., text: _Optional[str] = ...) -> None: ...

class ReplyRequest(_message.Message):
    __slots__ = ("kind", "context", "history", "user_text")
    KIND_FIELD_NUMBER: _ClassVar[int]
    CONTEXT_FIELD_NUMBER: _ClassVar[int]
    HISTORY_FIELD_NUMBER: _ClassVar[int]
    USER_TEXT_FIELD_NUMBER: _ClassVar[int]
    kind: SessionKind
    context: str
    history: _containers.RepeatedCompositeFieldContainer[Turn]
    user_text: str
    def __init__(self, kind: _Optional[_Union[SessionKind, str]] = ..., context: _Optional[str] = ..., history: _Optional[_Iterable[_Union[Turn, _Mapping]]] = ..., user_text: _Optional[str] = ...) -> None: ...

class GrammarIssue(_message.Message):
    __slots__ = ("excerpt", "message", "suggestion")
    EXCERPT_FIELD_NUMBER: _ClassVar[int]
    MESSAGE_FIELD_NUMBER: _ClassVar[int]
    SUGGESTION_FIELD_NUMBER: _ClassVar[int]
    excerpt: str
    message: str
    suggestion: str
    def __init__(self, excerpt: _Optional[str] = ..., message: _Optional[str] = ..., suggestion: _Optional[str] = ...) -> None: ...

class ReplyChunk(_message.Message):
    __slots__ = ("delta", "feedback")
    DELTA_FIELD_NUMBER: _ClassVar[int]
    FEEDBACK_FIELD_NUMBER: _ClassVar[int]
    delta: str
    feedback: Feedback
    def __init__(self, delta: _Optional[str] = ..., feedback: _Optional[_Union[Feedback, _Mapping]] = ...) -> None: ...

class Feedback(_message.Message):
    __slots__ = ("grammar_issues", "comment", "model_version")
    GRAMMAR_ISSUES_FIELD_NUMBER: _ClassVar[int]
    COMMENT_FIELD_NUMBER: _ClassVar[int]
    MODEL_VERSION_FIELD_NUMBER: _ClassVar[int]
    grammar_issues: _containers.RepeatedCompositeFieldContainer[GrammarIssue]
    comment: str
    model_version: str
    def __init__(self, grammar_issues: _Optional[_Iterable[_Union[GrammarIssue, _Mapping]]] = ..., comment: _Optional[str] = ..., model_version: _Optional[str] = ...) -> None: ...
