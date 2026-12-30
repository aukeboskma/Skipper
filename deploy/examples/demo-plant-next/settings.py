"""Tank settings. Byte offsets are fixed, including for the two simpler tanks."""

from common import Setting as S

# Manual entry limits are wider than the acceptance window. A bad sample must be recordable.
# key, EN, NL, unit, entry range, nominal limits, decimals
SAMPLES = [
    ("Fat", "Fat", "Vet", "%", 0, 15, 3.2, 5.2, 2),
    ("Protein", "Protein", "Eiwit", "%", 0, 10, 2.8, 4.2, 2),
    ("PH", "pH", "pH", "", 0, 14, 6.6, 6.8, 2),
    ("Temp", "Sample temperature", "Monstertemperatuur", "°C", -5, 50, 1, 6, 1),
]

SETTINGS = {
    "Fill": [
        S("Fill_MaxLevel", 100, "Stop at", "Stop bij", "%", 90, 10, 95, 1),
        S("Fill_DrainTime", 104, "Time to drain", "Tijd naar riool", "s", 12, 0, 120),
        S("Fill_DrainAmount", 116, "Volume to drain", "Naar riool", "l", 80, 0, 1000),
        S("Fill_FlushTime", 120, "Rinse time", "Naspoeltijd", "s", 25, 0, 300),
        S("Fill_FlushAmount", 124, "Rinse volume", "Spoelvolume", "l", 120, 0, 1500),
        S("Fill_DripTime", 128, "Drip time", "Uitlektijd", "s", 15, 0, 300),
    ],
    "Empt": [
        S("Empt_EmptyDelay", 108, "Delay after low level", "Vertraging na laag niveau", "s", 20, 0, 300),
        S("Empt_Rinses", 132, "Rinses from above", "Spoelingen van boven", "", 2, 0, 8, 0, "INT"),
        S("Empt_RinseTime", 136, "Time per rinse", "Tijd per spoeling", "s", 15, 1, 180),
        S("Empt_FlushAmount", 112, "Push through line", "Naar de leiding", "l", 150, 0, 1000),
    ],
    "Agit": [
        S("Agit_Auto", 140, "Auto start (0/1)", "Autostart (0/1)", "", 1, 0, 1, 0, "INT"),
        S("Agit_OnTime", 144, "Run time", "Draaitijd", "s", 180, 5, 3600),
        S("Agit_OffTime", 148, "Pause", "Pauze", "s", 600, 0, 7200),
        S("Agit_LowLevel", 152, "Level for low speed", "Niveau voor laag toerental", "%", 12, 5, 60, 1),
        S("Agit_HighLevel", 156, "Level for high speed", "Niveau voor hoog toerental", "%", 35, 10, 95, 1),
        S("Agit_LowSpeed", 160, "Low speed", "Laag toerental", "rpm", 24, 5, 60),
        S("Agit_HighSpeed", 164, "High speed", "Hoog toerental", "rpm", 45, 10, 90),
    ],
    "Cool": [
        S("Cool_SP", 168, "Temperature", "Temperatuur", "°C", 4, 1, 10, 1),
        S("Cool_Hysteresis", 172, "Hysteresis", "Hysterese", "°C", 0.4, 0.1, 2, 1),
        S("Cool_MaxTime", 176, "Maximum cooling time", "Maximale koeltijd", "min", 90, 1, 360),
    ],
    "CIP": [
        S("CIP_Program", 180, "Program no.", "Programma", "", 1, 0, 2, 0, "INT", "Demo_Programs"),
        S("CIP_AgitSpeed", 184, "Agitator", "Roerwerk", "rpm", 30, 0, 90),
        S("CIP_ReturnSpeed", 188, "Return pump", "Retourpomp", "rpm", 1450, 300, 2900),
        S("CIP_DripTime", 192, "Drip time", "Uitlektijd", "s", 60, 0, 600),
    ],
    "QC": [
        S("QC_MixTime", 196, "Mix before sampling", "Roeren voor monstername", "s", 300, 30, 1800),
        S("QC_WaitTime", 200, "Result timeout", "Wachttijd op uitslag", "min", 45, 1, 240),
        *(S("QC_" + key + suffix, 204 + i * 8 + offset, en + label, ("Temperatuur" if key == "Temp" else nl) + label,
            unit, start, lo, hi, dec)
          for i, (key, en, nl, unit, lo, hi, low, high, dec) in enumerate(SAMPLES)
          for suffix, label, offset, start in (("Min", " min.", 0, low), ("Max", " max.", 4, high))),
    ],
    "Storage": [
        S("AgeWarning", 236, "Warn after", "Waarschuw na", "min", 1080, 1, 4320, 0, "INT"),
        S("AgeLimit", 240, "Maximum product age", "Maximale producttijd", "min", 1440, 1, 5760, 0, "INT"),
    ],
}
