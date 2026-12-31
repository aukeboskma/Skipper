"""Generate demo-displays.json. All positions are in sheet coordinates, in pixels."""

from common import nl
from faceplates import PLATES
from controls import caption, label
from model import INSTANCES, UNIT_PHASES, TEXT_LISTS, write

OBJECTS = {obj["name"]: obj for obj in INSTANCES}
FACEPLATE = {t: name for name, doc in PLATES.items() for t in doc["appliesTo"]}
LAYERS = [("back", "Sheet", "Blad"), ("pipes", "Pipes", "Leidingen"), ("live", "Flow", "Stroming"),
          ("eq", "Equipment", "Apparaten"), ("val", "Values", "Waarden"), ("tags", "Tags", "Tags"),
          ("marks", "Modes", "Bedrijf")]
RAW, CIP, WATER = "@product", "@cip", "@water"
AXES = (920, 1296, 1672)
CIP_RETURN_OFFSET = 84
INLET, SECOND, OUTLET = "PU100010.Fwd_FB", "PU100011.Fwd_FB", "PU100050.Fwd_FB"
ELEMENTS = []


def add(uid, kind, layer, **fields):
    ELEMENTS.append({"id": uid, "type": kind, "layer": layer, **fields})


def text(uid, x, y, en, dutch=None, size=14, anchor="start", bold=False, color="@text", layer="val", **more):
    add(uid, "text", layer, x=x, y=y, **caption(en, dutch or en), size=size, anchor=anchor,
        color=color, bold=bold, **more)


def tag(obj, x, y, anchor="middle"):
    text("tag_" + obj, x, y, obj, size=13, anchor=anchor, layer="tags", color="@muted")


def line(uid, *points, sw=1.5, stroke="@line", layer="back", **more):
    add(uid, "line", layer, points=points, stroke=stroke, sw=sw, **more)


def pipe(uid, points, medium, flow, when="", sw=5, running=True):
    """Continuous grey pipe with a second, moving stroke on the selected route only."""
    line(uid, *points, sw=sw, stroke="@level", layer="pipes", pipe=True)
    visible = [{"tag": flow, "op": "==", "value": running}]
    if when:
        visible.append({"expr": when})
    line(uid + "_flow", *points, sw=sw, stroke=medium, layer="live", pipe=True, flowTag=flow, flowValue=running, visibleWhen=visible)


def signal(uid, *points):
    line(uid, *points, stroke="@signal", dash="5 4")


def sym(uid, name, x, y, w, h, obj=None, **more):
    if obj:
        more.update(object=obj, faceplate=FACEPLATE[OBJECTS[obj]["template"]])
    add(uid, "symbol", "eq", x=x, y=y, w=w, h=h, symbol=name, label={"show": False}, **more)


def info(obj, x, y):
    """The button i: the steps of a unit, with the one that runs now."""
    add(obj + "_info", "symbol", "val", x=x, y=y, w=24, h=24, symbol="Info", label={"show": False},
        action={"type": "info", "object": obj})


def modes(obj, x, y):
    for i, (field, letter, fill, ink) in enumerate((
        ("Hand", "H", "@manual", "@inactive"), ("Simulatie", "S", "@inactive", "@text"),
        ("Onderdrukt", "U", "@line", "@inactive"),
    )):
        uid = obj + "_" + field
        when = [{"tag": obj + "." + field, "op": "==", "value": True}]
        dx = x + 19 * i
        add(uid, "rect", "marks", x=dx, y=y, w=17, h=18, rx=2, fill=fill, stroke="@line", sw=1, visibleWhen=when)
        text(uid + "_key", dx + 8.5, y + 14, letter, size=12, bold=True, color=ink,
             anchor="middle", layer="marks", visibleWhen=when)


def valve(obj, x, y, vertical=False, left=False):
    if vertical:
        if OBJECTS[obj]["template"] == "Demo_Mixproof":
            sym(obj, "Mixproofklep", x - 10, y - 29, 32, 58, obj, rot=90)
        else:
            sym(obj, "Klep pneumatisch", x - 11, y - 22, 40, 44, obj, rot=90)
        tx = x - (32 if OBJECTS[obj]["template"] == "Demo_Mixproof" else 24) if left else x + 40
        tag(obj, tx, y + 5, "end" if left else "start")
        modes(obj, tx - 56 if left else tx, y - 28)
    else:
        sym(obj, "Klep pneumatisch", x - 20, y - 31, 40, 44, obj)
        tag(obj, x, y + 34)
        modes(obj, x + 20, y - 42)


def pump(obj, x, y):
    sym(obj, "Centrifugaalpomp", x - 6, y - 26, 48, 50, obj)
    tag(obj, x + 18, y + 44)
    if obj in ("PU100010", "PU100011"):
        modes(obj, x - 10, y - 50)
    else:
        modes(obj, x - 76, y + 29)


def value(uid, x, y, w, field, decimals=1, size=15, **more):
    add(uid, "value", "val", x=x, y=y, w=w, h=30, tag=field, decimals=decimals, size=size, **more)


def port(uid, x, y, w, en, dutch, incoming=False, reverse=False, visible=None):
    target = SHEETS[int(en[:2])][0]
    action = {"type": "display", "target": target}
    options = {"visibleWhen": visible} if visible else {}
    sym(uid, "Van ander beeld" if incoming else "Naar ander beeld", x, y - 17, w, 34, flip=reverse, action=action, **options)
    text(uid + "_text", x + w / 2 + (9 if incoming or reverse else -9), y + 5, en, dutch, 13, "middle", True, action=action, **options)


def instrument(panel=False):
    shapes = [
        {"id": "ring", "type": "ellipse", "x": 0, "y": 0, "w": 64, "h": 64,
         "stroke": "@line", "sw": 1.5, "fill": "state"},
        {"id": "letters", "type": "text", "x": 32, "y": 26, "size": 14, "anchor": "middle",
         "bold": True, "text": "{letters}", "color": "state-inv"},
        {"id": "number", "type": "text", "x": 32, "y": 46, "size": 12, "anchor": "middle",
         "text": "{number}", "color": "state-inv"},
    ]
    if panel:
        shapes.insert(0, {"id": "panel", "type": "rect", "x": 0, "y": 0, "w": 64, "h": 64,
                          "stroke": "@line", "sw": 1.5, "fill": "@equipment"})
        shapes.append({"id": "split", "type": "line", "points": [[0, 32], [64, 32]], "stroke": "@line", "sw": 1})
    return {"w": 64, "h": 64, "shapes": shapes, "states": [
        {"name": "fault", "when": [{"attr": "Storing", "op": "==", "value": True}], "fill": "@fault"},
        {"name": "normal", "when": [], "fill": "@inactive"}]}


def card(name, x):
    # Phase is a separate expression because card rows take attributes. Held wins over running.
    keys = list(UNIT_PHASES[OBJECTS[name]["template"][5:]])
    expr = "0"
    for status in (1152, 4224):
        for i, key in reversed(list(enumerate(keys, 1))):
            expr = f"if({key}_State == {status}, {i}, {expr})"
    states = [caption("No phase", "Geen fase", value=0)]
    for i, key in enumerate(keys, 1):
        p = UNIT_PHASES[OBJECTS[name]["template"][5:]][key]
        states.append(caption(p["description"], p["description_i18n"]["nl"], value=i))
    left = x - 104
    action = {"type": "faceplate", "object": name}
    add(name + "_card", "card", "val", x=left, y=24, w=336, object=name,
        action=action, faceplate="Demo tank", title="{object}   {description}", size=14, rowH=25,
        headValue={"attr": "Level", "decimals": 1}, statusAttr="AnyPhaseRunning",
        statusMap=[caption("Running", "Loopt", value=True, color="@active")],
        rows=[label("Batch", "Batch", attr="BatchID", decimals=0, split=0.36),
              label("Quality", "Kwaliteit", attr="Quality", split=0.36)])
    info(name, left - 30, 24)
    add(name + "_phase", "value", "val", x=left, y=112, w=198, h=32, object=name, expr=expr,
        map=states, align="middle", size=14, bold=True, unit="", action=action)
    add(name + "_activity", "value", "val", x=left + 202, y=112, w=134, h=32, object=name,
        expr="if(AnyPhaseHeld, 2, if(AnyPhaseRunning, 1, 0))", size=14, align="middle", unit="",
        map=[caption("Idle", "Rust", value=0), caption("Running", "Loopt", value=1),
             caption("Held", "Gepauzeerd", value=2)], action=action,
        anim=[{"type": "color", "target": "fill", "rules": [
            {"when": [{"expr": "AnyPhaseHeld"}], "color": "@paused"},
            {"when": [{"expr": "AnyPhaseRunning"}], "color": "@active"}], "else": "@field"}])


def jacket(stem, x):
    """Local supply and return connectors to sheet 45. The jacket is 57/116 of the width from the axis."""
    obj = f"PV{stem}09"
    edge = x - 57 * 136 / 116
    port(obj + "_supply", x - 148, 584, 48, "45", "45", True)
    port(obj + "_return", x - 148, 432, 48, "45", "45", reverse=True)
    pipe(obj + "_in", [(x - 100, 584), (x - 88, 584), (x - 88, 496), (edge, 496)],
         WATER, obj + ".IsOpen", sw=3)
    pipe(obj + "_out", [(edge, 432), (x - 100, 432)],
         WATER, obj + ".IsOpen", sw=3)
    sym(obj, "Klep pneumatisch", x - 117, 518, 40, 44, obj, rot=270)
    tag(obj, x - 112, 488)
    modes(obj, x - 140, 454)


def instruments(n, stem, name, x):
    for i, (prefix, y) in enumerate((("LSHH", 380), ("LSH", 410), ("LSL", 578)), 6):
        obj = f"{prefix}{stem}0{i}"
        sym(obj, "Niveauvork", x + 44, y - 9, 34, 18, obj, flip=True)
        tag(obj, x + 86, y + 5, "start")
        modes(obj, x + 164, y - 9)
    for obj, y, uid, field in ((f"LT{stem}10", 456, f"e{2*n}", "Level"),
                               (f"TT{stem}11", 530, name + "_Temp", "Temp")):
        line(obj + "_tap", (x + 58, y), (x + 78, y))
        sym(obj, "Demo field", x + 78, y - 32, 64, 64, obj)
        modes(obj, x + 160, y - 30)
        # Keep the moving tank level and its readout together, even with generic simulator waves on PV.
        value(uid, x + 148, y - 4, 76, name + "." + field, 1, 15, bold=field == "Level",
              action={"type": "faceplate", "object": obj})
    value(name + "_Volume", x + 120, 598, 104, name + ".Volume", 0,
          action={"type": "faceplate", "object": name})


def tank(n, x, section=10):
    stem = f"{section}0{n}"
    name = "TA" + stem + "00"
    inlet, outlet, mixer, feed, drain = [f"{kind}{stem}0{i}" for i, kind in enumerate(("PV", "PV", "RW", "PV", "PV"), 1)]
    card(name, x)
    # Product and spray ball enter on opposite sides of the drive.
    if section == 10:
        other = f"PV{stem}12"
        pipe(inlet + "_line", [(x - 24, 224), (x - 24, 304)], RAW, INLET, inlet + ".IsOpen")
        pipe(other + "_line", [(x - 144, 196), (x - 144, 304), (x - 24, 304)], RAW, SECOND, other + ".IsOpen")
        for obj, pump_tag in ((inlet, INLET), (other, SECOND)):
            pipe(obj + "_socket", [(x - 24, 304), (x - 24, 362)], RAW, pump_tag, obj + ".IsOpen")
        valve(other, x - 144, 268, True, True)
    else:
        pipe(inlet + "_line", [(x - 24, 224), (x - 24, 362)], "@hot_water" if section == 16 else "@product_done", inlet + ".IsOpen")
    pipe(feed + "_line", [(x + 36, 168), (x + 36, 316), (x + 24, 316), (x + 24, 362)],
         CIP, feed + ".IsOpen", sw=3)
    valve(inlet, x - 24, 268, True, True)
    valve(feed, x + 36, 268, True)
    sym(f"e{2*n-1}", "Tank met mantel", x - 68, 360, 136, 252, name, attrMap={"Niveau": "Level"})
    sym(feed + "_ball", "Sproeibol", x + 4, 362, 40, 44)
    sym(mixer, "Propellerroerwerk", x - 24, 328, 48, 168, mixer)
    tag(mixer, x - 64, 346, "end")
    modes(mixer, x - 122, 311)
    sym(name + "_hatch", "Mangat", x - 52, 396, 34, 34, name, attrMap={"Signaal": "ManwayOpen"})
    jacket(stem, x)
    if section == 10:
        instruments(n, stem, name, x)
    else:
        for key, field, y in (("LT","Level",456),("TT","Temp",530)):
            obj = key+stem+("10" if key=="LT" else "11")
            line(obj+"_tap",(x+58,y),(x+78,y))
            sym(obj,"Demo field",x+78,y-32,64,64,obj)
            modes(obj,x+160,y-30)
            value(obj+"_read",x+148,y-4,76,name+"."+field,action={"type":"faceplate","object":obj})
        value(name+"_Volume",x+120,598,104,name+".Volume",0,action={"type":"faceplate","object":name})
    # Separate outlet and CIP return valves below a common tank socket.
    if section == 16:
        pipe(outlet+"_line",[(x,592.4),(x,712)],"@hot_water",outlet+".IsOpen")
    else:
        pipe(outlet + "_line", [(x, 592.4), (x, 712)], RAW if section == 10 else "@product_done",
             OUTLET if section == 10 else "PU200010.Fwd_FB", outlet + ".IsOpen")
    drain_x = x + CIP_RETURN_OFFSET
    pipe(drain + "_line", [(x, 592.4), (x, 616), (drain_x, 616), (drain_x, 768)], CIP, drain + ".IsOpen", sw=3)
    line(name + "_sample", (x, 616), (x - 112, 616), sw=3, stroke="@level")
    sym(name + "_tap", "Monsterkraan", x - 127, 615, 30, 44)
    valve(outlet, x, 664, True, True)
    valve(drain, drain_x, 664, True)


def reception():
    text("title", 32, 52, "10    Raw milk intake", "10    Ontvangst rauwe melk", 24, bold=True)
    text("subtitle", 32, 82, "Unloading   /   cooling   /   storage", "Lossen   /   koelen   /   opslag", 15, color="@muted")
    line("title_rule", (32, 104), (728, 104), stroke="@border")
    text("total_label", 360, 40, "Bay 1 total", "Totaal losplaats 1", 14, color="@muted")
    text("total_label_2", 556, 40, "Bay 2 total", "Totaal losplaats 2", 14, color="@muted")
    value("total_2", 556, 52, 180, "FT100021.Totaal", 1, 18, bold=True)
    value("total", 360, 52, 180, "FT100020.Totaal", 1, 18, bold=True)
    for n, y in enumerate((192, 336), 1):
        key = f"bay{n}"
        obj = f"PV10000{n}"
        text(key + "_title", 32, y - 56, f"Bay 0{n}", f"Losplaats 0{n}", 15, bold=True)
        info(f"PL10000{n}", 136, y - 73)
        sym(key + "_truck", "Tankwagen", 32, y - 44, 144, 59.4, flip=True)
        if n == 1:
            pipe(key, [(176, y), (352, y), (352, 264)], RAW, INLET, obj + ".IsOpen")
        else:
            pipe(key, [(176, y), (368, y), (368, 157.5), (468, 157.5)], RAW, SECOND, obj + ".IsOpen")
        sym(key + "_hand", "Handklep", 196, y - 27, 40, 40)
        valve(obj, 272, y)
        sym(key + "_check", "Terugslagklep", 304, y - 13, 40, 26)
    # Independent second lane crosses the first lane without a junction.
    pump("PU100011", 468, 157.5)
    pipe("lane2", [(510, 144), (612, 144), (612, 196),
                   (AXES[0] - 144, 196)], RAW, SECOND)
    line("flow_tap_2", (572, 144), (572, 168))
    sym("FT100021", "Demo field", 540, 168, 64, 64, "FT100021")
    modes("FT100021", 548, 240)
    value("flow_2", 460, 216, 76, "FT100021.PV")
    pipe("suction", [(352, 264), (392, 264), (392, 400), (456, 400)], RAW, INLET)
    pump("PU100010", 456, 400)
    pipe("filter_pipe", [(498, 386.5), (592, 386.5)], RAW, INLET)
    sym("filter", "Zeef", 504, 376.5, 40, 40)
    text("strainer", 532, 446, "Filter", anchor="middle")
    sym("cooler", "Platenwarmtewisselaar", 592, 350.5, 72, 72)
    text("cooler_name", 628, 336, "Cooler", "Koeler", anchor="middle")
    pipe("cold", [(664, 386.5), (720, 386.5)], RAW, INLET)
    pipe("riser", [(720, 386.5), (720, 312), (664, 312), (664, 224), (AXES[0] - 24, 224)], RAW, INLET, "not PV100040.IsOpen")
    pipe("drain", [(720, 386.5), (720, 600)], RAW, INLET, "PV100040.IsOpen", 3)
    sym("PV100040", "Klep pneumatisch", 709, 418, 40, 44, "PV100040", rot=90)
    tag("PV100040", 736, 514, "start")
    modes("PV100040", 736, 526)
    sym("sewer", "Afvoer", 705, 600, 30, 28)
    text("sewer_label", 720, 650, "Drain", "Riool", anchor="middle")
    line("flow_tap", (572, 386.5), (572, 340))
    sym("FT100020", "Demo field", 540, 276, 64, 64, "FT100020")
    modes("FT100020", 472, 272)
    value("flow", 460, 296, 76, "FT100020.PV")
    line("temp_tap", (680, 386.5), (680, 480))
    sym("TT100030", "Demo field", 648, 480, 64, 64, "TT100030")
    modes("TT100030", 584, 528)
    value("temperature", 584, 560, 120, "TT100030.PV")
    # Two-position cooling loop, with a temperature switch driving the ice water valve.
    signal("temp_input", (648, 512), (440, 512))
    sym("TS100031", "Demo panel", 376, 480, 64, 64, "TS100031")
    modes("TS100031", 304, 480)
    signal("temp_output", (408, 544), (408, 609))
    text("cooling", 32, 514, "Ice water control", "IJswaterregeling", 16, bold=True)
    text("cooling_mode", 32, 540, "Outlet temperature", "Uitlaattemperatuur", color="@muted")
    port("water_supply", 32, 640, 200, "45   Ice water", "45   IJswater", True)
    port("water_return", 32, 720, 200, "45   Return", "45   Retour", reverse=True)
    pipe("water_in", [(232, 640), (520, 640), (520, 456), (608, 456), (608, 416)], WATER, "PV100031.IsOpen", sw=3)
    valve("PV100031", 408, 640)
    pipe("water_out", [(648, 416), (648, 472), (568, 472), (568, 720), (232, 720)], WATER, "PV100031.IsOpen", sw=3)


def opened(indices, no):
    return " or ".join(f"PV100{n}0{no}.IsOpen" for n in indices)


def headers():
    port("cip_from", 632, 168, 160, "40   CIP in", "40   CIP aanvoer", True)
    for i, x in enumerate(AXES):
        later = range(i + 1, 4)
        earlier = range(1, i + 2)
        if i:
            pipe(f"feed_{i}", [(AXES[i-1] - 24, 224), (x - 24, 224)], RAW, INLET, opened(later, 1))
            pipe(f"lane2_{i}", [(AXES[i-1] - 144, 196), (x - 144, 196)], RAW, SECOND,
                 " or ".join(f"PV100{n}12.IsOpen" for n in later))
        end = AXES[i + 1] if i < 2 else 1696
        pipe(f"out_{i}", [(x, 712), (end, 712)], RAW, OUTLET, opened(earlier, 2))
        for n in later:
            pipe(f"cip_in_{i}_{n}", [(AXES[i-1] + 36 if i else 792, 168), (x + 36, 168)],
                 CIP, f"PV100{n}04.IsOpen", sw=3)
        for n in earlier:
            pipe(f"cip_out_{i}_{n}", [(x + CIP_RETURN_OFFSET, 768), (end + CIP_RETURN_OFFSET if i < 2 else 1776, 768)],
                 CIP, f"PV100{n}05.IsOpen", sw=3)
    pump("PU100050", 1696, 712)
    pipe("forward", [(1738, 698.5), (1776, 698.5)], RAW, OUTLET)
    port("product_to", 1776, 698.5, 120, "15   Pasteuriser", "15   Pasteur")
    port("cip_to", 1776, 768, 120, "40   CIP out", "40   CIP terug")


def legend(code=10):
    line("foot", (24, 800), (1896, 800), stroke="@border")
    milk = (RAW, "Raw milk", "Rauwe melk")
    product = ("@product_done", "Milk", "Melk")
    cream = ("@hot_water", "Cream", "Room")
    water = (WATER, "Ice water", "IJswater")
    steam = ("@steam", "Steam", "Stoom")
    wash = (CIP, "CIP", "CIP")
    media = {
        10: (milk, water, wash),
        15: (milk, product, water, ("@hot_water", "Hot water", "Heet water"), steam, wash),
        16: (product, cream, water, wash),
        20: (product, water, wash),
        40: (wash, (WATER, "Water", "Water"), steam),
        45: (water, steam, ("@signal", "Air", "Perslucht")),
    }[code]
    keys = (*media, ("@level", "No flow", "Geen stroming"), ("@signal", "Signal", "Signaal"))
    for i, (color, en, dutch) in enumerate(keys):
        if code == 10:
            x = (32, 232, 432, 584, 816)[i]
        elif code == 15:
            x = (32, 184, 288, 424, 584, 704, 808, 980)[i]
        else:
            x = 32 + i * 176
        # Preserve the original legend IDs when moving the pasteur labels.
        key = (32, 164, 272, 416, 576, 696, 800, 972)[i] if code == 15 else x
        line("key_" + str(key), (x, 828), (x + 40, 828), stroke=color,
             **({"sw": 1.5, "dash": "5 4"} if en == "Signal" else {"sw": 5}))
        text("key_label_" + str(key), x + 52, 833, en, dutch)
    for x, mark, en, dutch in ((1064 if code == 10 else 1104, "H", "Manual", "Hand"), (1240, "S", "Simulation", "Simulatie"),
                               (1432, "U", "Alarms suppressed", "Alarmen onderdrukt")):
        text("legend_" + mark, x, 833, mark, bold=True, color="@manual" if mark == "H" else "@text")
        text("explain_" + mark, x + 24, 833, en, dutch)


SHEETS = {
    10: ("Demo intake", "Intake", "Ontvangst", "Intake"),
    15: ("Demo pasteur", "Pasteuriser", "Pasteur", "Pasteurising"),
    16: ("Demo separator", "Separation", "Scheiden", "Separation"),
    20: ("Demo storage", "Storage and dispatch", "Opslag en aflevering", "Storage"),
    40: ("Demo cleaning", "Cleaning", "Reiniging", "Cleaning"),
    45: ("Demo utilities", "Utilities", "Hulpstoffen", "Utilities"),
}


def intake_sheet():
    ELEMENTS.clear()
    reception()
    headers()
    for i, x in enumerate(AXES, 1):
        tank(i, x)
    legend()
