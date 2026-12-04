import json
from pathlib import Path


APP = Path(__file__).resolve().parents[2]
FIRST = "ARX native clipboard"
EXTERNAL = "External clipboard payload"


def envelope():
    def paragraph(text):
        return {"type": "paragraph", "content": [{"type": "text", "text": text}]}

    note = {
        "version": 1,
        "doc": {
            "type": "doc",
            "content": [
                paragraph(FIRST),
                {"type": "horizontal_rule"},
                paragraph("Second paragraph"),
            ],
        },
    }
    workbook = (APP.parent / "editor" / "fixtures" / "План.arxs").read_text()
    return json.dumps(
        {"note": json.dumps(note), "workbook": workbook, "sheets_enabled": True}
    )


def saved_text(raw):
    paragraph = json.loads(json.loads(raw)["note"])["doc"]["content"][0]
    return "".join(span["text"] for span in paragraph.get("content", []))
