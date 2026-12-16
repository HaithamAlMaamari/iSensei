import base64

import pytest

from isensei_sidecar.brain import AdapterError, ImagePart, TextPart
from isensei_sidecar.brain.types import MAX_IMAGE_BYTES, parse_request
from tests.conftest import PNG_1PX


def test_parse_text_and_image() -> None:
    request = parse_request(
        {
            "system": "s",
            "max_tokens": 100,
            "messages": [
                {
                    "role": "user",
                    "content": [
                        {"type": "image", "data": PNG_1PX, "media_type": "image/png"},
                        {"type": "text", "text": "أين زر الحفظ؟"},
                    ],
                }
            ],
        }
    )
    assert request.system == "s" and request.max_tokens == 100
    image, text = request.messages[0].parts
    assert isinstance(image, ImagePart) and image.raw().startswith(b"\x89PNG")
    assert text == TextPart("أين زر الحفظ؟")


def test_string_content_is_one_text_part() -> None:
    request = parse_request({"messages": [{"role": "user", "content": "hi"}]})
    assert request.messages[0].parts == (TextPart("hi"),)


@pytest.mark.parametrize(
    "bad",
    [
        None,
        {},
        {"messages": []},
        {"messages": [{"role": "assistant", "content": "hi"}]},
        {"messages": [{"role": "system", "content": "hi"}]},
        {"messages": [{"role": "user", "content": []}]},
        {"messages": [{"role": "user", "content": [{"type": "audio"}]}]},
        {"messages": [{"role": "user", "content": [{"type": "image", "data": "!!"}]}]},
        {
            "messages": [
                {
                    "role": "user",
                    "content": [{"type": "image", "data": PNG_1PX, "media_type": "image/gif"}],
                }
            ]
        },
        {"messages": [{"role": "user", "content": "hi"}], "max_tokens": 0},
        {"messages": [{"role": "user", "content": "hi"}], "max_tokens": True},
        {"messages": [{"role": "user", "content": "hi"}], "json_schema": "x"},
        {"messages": [{"role": "user", "content": "hi"}], "cache_system": "yes"},
        {"messages": [{"role": "user", "content": [{"type": "text", "text": "hi", "cache": 1}]}]},
    ],
)
def test_bad_requests(bad: object) -> None:
    with pytest.raises(AdapterError) as info:
        parse_request(bad)
    assert info.value.code == "bad_request"


def test_too_many_or_too_big_images() -> None:
    image = {"type": "image", "data": PNG_1PX}
    with pytest.raises(AdapterError):
        parse_request({"messages": [{"role": "user", "content": [image] * 6}]})
    big = base64.b64encode(b"\0" * (MAX_IMAGE_BYTES + 1)).decode()
    with pytest.raises(AdapterError):
        parse_request({"messages": [{"role": "user", "content": [{"type": "image", "data": big}]}]})


def test_cache_points_parse() -> None:
    request = parse_request(
        {
            "system": "s",
            "cache_system": True,
            "messages": [
                {
                    "role": "user",
                    "content": [
                        {"type": "image", "data": PNG_1PX, "cache": True},
                        {"type": "text", "text": "q"},
                    ],
                }
            ],
        }
    )
    assert request.cache_system
    assert request.messages[0].parts == (ImagePart(PNG_1PX, cache=True), TextPart("q"))
