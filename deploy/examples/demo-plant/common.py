"""Shared address and setting definitions for the demo generators."""

from typing import NamedTuple


def nl(text):
    return {"nl": text}


def attr(name, data_type, at, text, dutch, **more):
    """An attribute; `at` is the byte in the struct, or (byte, bit) for a BOOL."""
    letter = "B" if isinstance(data_type, dict) else {"BOOL": "X", "INT": "W", "D_INT": "D", "REAL": "D"}[data_type]
    byte, bit = at if isinstance(at, tuple) else (at, None)
    place = "{base}" if byte == 0 else f"{{base+{byte}}}"
    io = f"DB{{db}}.DB{letter}{place}" + (f".{bit}" if bit is not None else "")
    return {"name": name, "data_type": data_type, "io": io, "description": text, "description_i18n": nl(dutch), **more}


def alarm(name, priority, message, dutch, condition=None):
    return {"name": name, "condition": condition or {"op": "equals", "value": True}, "priority": priority,
            "message": message, "message_i18n": nl(dutch)}  # fmt: skip


class Setting(NamedTuple):
    name: str
    byte: int
    en: str
    dutch: str
    unit: str
    start: float
    low: float
    high: float
    decimals: int = 0
    kind: str = "REAL"
    listing: str = ""

    def attribute(self):
        assert self.low <= self.start <= self.high
        return attr(self.name, self.kind, self.byte, self.en, self.dutch, unit=self.unit, parameter=True,
                    access="read_write", operate={"function": "parameter.write", "confirm": "confirm",
                                                  "limits": {"min": self.low, "max": self.high}},
                    **({"text_list": self.listing} if self.listing else {}))


def starts(settings, **values):
    return {k: {"sim_start": str(v)} for k, v in ({s.name: s.start for s in settings} | values).items()}


CONDITIONS = "Demo_Conditions"


def condition_fields(name, interlocks, running_faults):
    conditions = []
    for kind, bit_at, text_at, numbers, en, nl_text in (
        ("IL", 20, 32, interlocks, "Interlock", "Vergrendeling"),
        ("RF", 24, 64, running_faults, "Running fault", "Bedrijfsstoring"),
    ):
        assert len(numbers) <= 16, f"{name}: there is room for 16"
        for n, number in enumerate(numbers):
            conditions += [
                attr(f"{kind}{n + 1}", "BOOL", (bit_at + n // 8, n % 8), f"{en} {n + 1}", f"{nl_text} {n + 1}", scan_group="fast", historize=True),
                attr(f"{kind}{n + 1}_Text", "INT", text_at + 2 * n, f"Text of {en.lower()} {n + 1}", f"Tekst van {nl_text.lower()} {n + 1}",
                     text_list=CONDITIONS, historize=True, sim_start=str(number)),
            ]  # fmt: skip
    return conditions
