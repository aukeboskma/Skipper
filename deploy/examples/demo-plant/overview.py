"""Plant overview. The grey pipe is drawn once per segment. Each route owns its moving stroke."""

from drawing import SHEETS, add, info, line, text, value, RAW, CIP
from controls import caption
from model import UNIT_PHASES
from transfers import STORE, RAW as TANKS

Y = (192, 352, 512)
CREAM = "@hot_water"
DONE = "@product_done"


def block(name, x, y, w=280):
    target = SHEETS[int(name[2:4])][0]
    action = {"type": "display", "target": target}
    phases = UNIT_PHASES[{"PL": "Bay", "WW": "Pasteuriser", "SE": "Separator", "TA": "Tank",
                          "DL": "Dispatch", "CI": "Station", "UT": "Utilities"}[name[:2]]]
    tank = name.startswith("TA")
    add(name, "card", "eq", x=x, y=y-64, w=w, h=128, object=name, action=action,
        title="{description}", size=15, statusAttr="AnyPhaseRunning",
        statusMap=[caption("Running", "Loopt", value=True, color="@active")],
        **({"headValue": {"attr": "Level", "decimals": 1}} if tank else {}))
    text(name+"_tag", x+16, y-24, name, size=13, action=action)
    info(name, *((x+96, y-41) if tank else (x+w-31, y-62)))
    text(name+"_alarm", x+w-104, y-24, "Alarms", "Alarmen", 13, action=action)
    value(name+"_count", x+w-48, y-43, 40, name+".AlarmCount", 0, 13, action=action, box=False, bold=True,
          anim=[{"type":"color","target":"color","rules":[
              {"when":[{"tag":name+".AlarmCount","op":">","value":0}],"color":"@fault"}],"else":"@text"}])
    if tank:
        value(name+"_quality", x+8, y+1, w-16, name+".Quality", 0, 13, action=action, align="middle")
    else:
        keys = {"PL": ["Flow"], "WW": ["Temp", "Flow"], "SE": ["Fat"], "DL": ["Flow"],
                "CI": ["Temp", "Conductivity"], "UT": ["Temp", "SteamPressure", "AirPressure"]}[name[:2]]
        for i, key in enumerate(keys):
            width = (w-16)//len(keys)
            value(name+"_"+key, x+8+i*width, y+1, width-2, name+"."+key, 1, 14, action=action, align="middle")
    # Held takes precedence. The same selection controls the step and the colour.
    choices = [(key, code) for code in (4224, 1152) for key in phases]
    prior = []
    for key, code in choices:
        condition = f"{name}.{key}_State == {code}"
        expr = " and ".join([condition, *("not ("+p+")" for p in prior)])
        prior.append(condition)
        visible = [{"expr": expr}]
        uid = name+"_"+key+str(code)
        color = "@paused" if code == 4224 else CIP if key.startswith(("CIP", "Circuit")) else "@active"
        phase = phases[key]
        add(uid, "rect", "val", x=x+8, y=y-16, w=w-16, h=16, rx=2, fill=color, action=action, visibleWhen=visible)
        text(uid+"_text", x+w/2, y-3, phase["description"], phase["description_i18n"]["nl"],
             12, "middle", True, action=action, visibleWhen=visible)
        value(uid+"_step", x+8, y+32, w-16, name+"."+key+"_StepNo", 0, 13, action=action,
              visibleWhen=visible, align="middle")
    text(name+"_idle", x+w/2, y-3, "Idle", "Rust", 12, "middle", action=action,
         visibleWhen=[{"expr": f"not {name}.AnyPhaseRunning and not {name}.AnyPhaseHeld"}])
    if name == "CI400100":
        for i in (1, 2):
            value(name+"_target"+str(i), 432, 676+32*(i-1), 128, name+f".Circuit{i}_Target", 0, 13,
                  action=action, box=False, align="start",
                  visibleWhen=[{"tag":f"CI400100.Circuit{i}_Target","op":"!=","value":""}])


def route(src, dst, points, node, medium):
    obj = f"{src}_{dst}_Xfer"
    tag = obj+".Actief"
    line(obj+"_flow", *points, stroke=medium, sw=5, layer="live", pipe=True, flowTag=tag,
         visibleWhen=[{"tag": tag, "op": "==", "value": True}])
    x, y = node
    add(obj, "ellipse", "eq", x=x-12, y=y-12, w=24, h=24, stroke="@level", sw=3, fill="@sheet",
        action={"type": "faceplate", "object": obj},
        anim=[{"type": "color", "target": "fill", "rules": [
            {"when": [{"tag": obj+".Geselecteerd", "op": "==", "value": True}], "color": medium},
            {"when": [{"tag": tag, "op": "==", "value": True}], "color": medium}], "else": "@sheet"}])


def overview():
    text("title", 32, 48, "Plant flow", "Stroomschema fabriek", 24, bold=True)
    text("hint", 32, 78, "Open a unit for its P&ID or a node for the route", "Klik op een unit voor het P&ID of op een knooppunt voor de route", 15)
    for x, code in ((32,10),(360,10),(792,15),(1240,20),(1640,20)):
        en, nl = SHEETS[code][1:3]
        if x == 360:
            en, nl = "Raw milk", "Rauwe melk"
        if x == 1240:
            en, nl = "Storage", "Opslag"
        if x == 1640:
            en, nl = "Dispatch", "Aflevering"
        text("section"+str(x),x,112,f"{code}   {en}",f"{code}   {nl}",bold=True)
    def grey(uid, *points):
        line(uid,*points,stroke="@level",sw=5,layer="pipes",pipe=True)
    for i, x in enumerate((256,304)):
        y = Y[2*i]
        src = f"PL10000{i+1}"
        block(src,32,y,192)
        grey(src+"_feed",(224,y),(x,y))
        grey(src+"_bus",(x,Y[0]),(x,Y[2]))
        for dst, row in zip(TANKS,Y):
            route(src,dst,[(224,y),(x,y),(x,row),(360,row)],(x,row),RAW)
    for i, y in enumerate(Y):
        block(TANKS[i],360,y)
        block(STORE[i],1240,y)
        grey("row"+str(i),(256,y),(360,y))
        for j,(src,dst,a,b,mid,medium) in enumerate((
            (TANKS[i],"WW150100",640,792,704,RAW),
            ("WW150100",STORE[i],1080,1240,1168,DONE),
            (STORE[i],"DL200100",1520,1640,1584,DONE))):
            points = [(a,y),(mid,y),(mid,352),(b,352)]
            if j == 1:
                points = [(a,352),(mid,352),(mid,y),(b,y)]
            route(src,dst,points,(mid,y),medium)
            grey(f"arm{j}_{i}",(a if j!=1 else b,y),(mid,y))
    for j,(x,end) in enumerate(((704,792),(1168,1080),(1584,1640))):
        grey(f"trunk{j}",(x,192),(x,512))
        grey(f"join{j}",(x,352),(end,352))
    block("WW150100",792,352,288)
    block("SE160100",792,544,288)
    block("DL200100",1640,352,248)
    block("TA160200",1240,672)
    block("CI400100",32,720,304)
    block("UT450100",1552,720,336)
    grey("cream",(1080,544),(1120,544),(1120,672),(1240,672))
    route("SE160100","TA160200",[(1080,544),(1120,544),(1120,672),(1240,672)],(1120,608),CREAM)
    grey("separator",(936,416),(936,480))
    line("separator_flow",(936,416),(936,480),stroke=DONE,sw=5,layer="live",flowTag="SE160100.Separate_State",
         flowValue=1152,visibleWhen=[{"tag":"SE160100.Separate_State","op":"==","value":1152}])
    for n in (1,2):
        y = 704+32*(n-1)
        key = f"CI400100.Circuit{n}"
        text("cip"+str(n),352,y-8,f"Circuit {n}",f"Circuit {n}",13)
        grey("cip_line"+str(n),(336,y),(1200,y))
        for target,x,end in [(t,720,r) for t,r in zip(TANKS,Y)]+[(t,1200,r) for t,r in zip(STORE,Y)]+[
                ("WW150100",752,352),("SE160100",752,544),("TA160200",1200,672)]:
            end += 40 if target != "TA160200" else 0
            if target.startswith("TA100"):
                x = 672
            if n == 1:
                grey("clean_"+target,(x,end),(640 if target in TANKS else 792 if x==752 else 1240,end))
                if target in (TANKS[0],STORE[0],"WW150100"):
                    grey("trunk_"+target,(x,end),(x,736))
            points = [(336,y),(x,y),(x,end),(640 if target in TANKS else 792 if x==752 else 1240,end)]
            line("clean"+str(n)+target,*points,layer="live",stroke=CIP,sw=3,flowTag=key+"_State",flowValue=1152,
                 visibleWhen=[{"tag":key+"_State","op":"==","value":1152},{"tag":key+"_Target","op":"==","value":target}])
    for i,(color,en,nl) in enumerate(((RAW,"Raw milk","Rauwe melk"),(DONE,"Pasteurised milk","Gepasteuriseerde melk"),
                                          (CREAM,"Cream","Room"),(CIP,"Cleaning","Reiniging"),("@level","No flow","Geen stroming"))):
        x=32+i*300
        line("key"+str(i),(x,824),(x+40,824),stroke=color,sw=5)
        text("caption"+str(i),x+52,829,en,nl)
    text("node_info",1532,829,"Filled node · selected","Gevuld knooppunt · geselecteerd")
