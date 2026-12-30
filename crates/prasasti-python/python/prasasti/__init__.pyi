from os import PathLike
from typing import Literal, TypedDict, Union

Source = Union[str, PathLike[str], bytes, bytearray]
Order = Literal["auto", "geometry", "tags"]
Rect = tuple[float, float, float, float]
Point = tuple[float, float]

class TextOp(TypedDict):
    stream: tuple[int, int] | None
    start: int
    end: int

class Span(TypedDict):
    text: str
    bbox: Rect
    origin: Point
    end: Point
    dir: Point
    ascent: float
    descent: float
    size: float
    font: str
    font_flags: int
    bold: bool
    italic: bool
    serif: bool
    mono: bool
    color: int
    rise: float
    render_mode: int
    invisible: bool
    op: TextOp

class Line(TypedDict):
    text: str
    bbox: Rect
    dir: Point
    spans: list[Span]

class PageBox(TypedDict):
    media_box: Rect
    crop_box: Rect
    rotate: int
    width: float
    height: float

__version__: str

class Document:
    def __init__(self, source: Source, password: str | None = None) -> None: ...
    @property
    def format(self) -> str: ...
    @property
    def page_count(self) -> int: ...
    @property
    def is_encrypted(self) -> bool: ...
    @property
    def was_recovered(self) -> bool: ...
    @property
    def is_tagged(self) -> bool: ...
    @property
    def metadata(self) -> dict[str, str]: ...
    def extract_text(self, threads: int = 1, order: Order = "auto") -> list[str]: ...
    def text(self, threads: int = 1, order: Order = "auto") -> str: ...
    def page_text(self, index: int, order: Order = "auto") -> str: ...
    def spans(self, index: int) -> list[Line]: ...
    def page_box(self, index: int) -> PageBox: ...
    def page_size(self, index: int) -> tuple[float, float]: ...
    def __len__(self) -> int: ...

def extract_text(source: Source, password: str | None = None, threads: int = 1, order: Order = "auto") -> str: ...
def page_count(source: Source, password: str | None = None) -> int: ...
