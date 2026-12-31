"""Process sheets. Coordinates are centres of instrument bubbles and pipe connections."""

from drawing import (SHEETS, RAW, WATER, CIP, add, info, legend, line, modes, pipe,
                     port, pump, signal, sym, tag, tank, text, value, valve)
from controls import caption, label

MILK = "@product_done"
STEAM = "@steam"
HOT = "@hot_water"


def header(code, en, dutch):
    _, title, nl, _ = SHEETS[code]
    if code == 20:
        title, nl = "Storage", "Opslag"
    text("title",32,52,f"{code}    {title}",f"{code}    {nl}",24,bold=True)
    text("subtitle",32,82,en,dutch,15,color="@muted")
    line("title_rule",(32,104),(320 if code==20 else 584,104),stroke="@border")
    legend(code)


def unit(name, x, fields):
    rows = []
    for key, en, nl, dec in fields:
        row = label(en, nl, attr=key, decimals=dec, split=0.46)
        if key.endswith("_StepNo"):
            row["map"] = [caption("Idle", "Rust", value=0)]
        rows.append(row)
    add(name+"_card","card","val",x=x,y=24,w=336,object=name,title="{object}   {description}",size=14,rowH=25,
        statusAttr="AnyPhaseRunning",statusMap=[caption("Running","Loopt",value=True,color="@active")],rows=rows)
    info(name,x+342,24)


def meter(obj, x, y, field="PV", panel=False, left=False):
    sym(obj,"Demo panel" if panel else "Demo field",x-32,y-32,64,64,obj)
    dx = x-148 if left else x+40
    value(obj+"_value",dx,y-4,108,obj+"."+field,1,14,action={"type":"faceplate","object":obj})
    modes(obj,dx+24,y-30)


def exchanger(uid,x,y,en,nl):
    sym(uid,"Platenwarmtewisselaar",x-36,y-36,72,72)
    text(uid+"_name",x,y-52,en,nl,15,"middle",True)


def modulating(obj,x,y):
    valve(obj,x,y)
    value(obj+"_position",x-48,y+44,96,obj+".PV",1,14,action={"type":"faceplate","object":obj})


def vessel(name,x,y):
    sym(name,"Tank bolle bodem",x-60,y-108,120,216,name,attrMap={"Niveau":"Level"})
    tag(name,x,y-124)
    info(name,x+40,y-141)
    value(name+"_level",x+76,y-36,112,name+".Level",1,15,action={"type":"faceplate","object":name})
    value(name+"_temp",x+76,y+4,112,name+".Temp",1,15,action={"type":"faceplate","object":name})


def pasteur():
    header(15,"Regeneration / heating / holding / cooling","Regeneratie / verhitten / warmhouden / koelen")
    unit("TA150100",800,[("Level","Level","Niveau",1),("Temp","Temperature","Temperatuur",1)])
    unit("WW150100",1200,[("BatchID","Batch","Batch",0),("Prod_StepNo","Production","Productie",0)])
    flow = "PU150120.Fwd_FB"
    port("raw",32,288,160,"10   Intake","10   Ontvangst",True)
    pipe("raw_line",[(192,288),(292,288),(292,320)],RAW,"PU100050.Fwd_FB")
    sym("TA150100","Open bak",236,320,112,98,"TA150100",attrMap={"Niveau":"Level"})
    tag("TA150100",200,448,"end")
    line("level_tap",(348,368),(384,368))
    meter("LT150110",416,368)
    pipe("balance",[(292,418),(292,480),(456,480)],RAW,flow)
    pump("PU150120",456,480)
    pipe("feed",[(498,466.5),(628,466.5),(628,328),(752,328)],RAW,flow)
    line("flow_tap",(620,466.5),(620,560))
    meter("FT150130",620,592,left=True)
    # Cold milk crosses the upper ports from left to right. The forward
    # stream crosses the lower ports in the opposite direction.
    sym("regen","Platenwarmtewisselaar",752,304,96,96)
    text("regen_name",800,424,"Regeneration","Regeneratie",15,"middle",True)
    pipe("warm",[(848,328),(1020,328),(1020,352)],RAW,flow)
    line("temp_tap",(984,328),(984,264))
    meter("TT150150",984,232)
    line("pressure",(704,328),(704,264))
    meter("PT150210",704,232,left=True)
    line("dp",(800,304),(800,264))
    meter("PDT150211",800,232)
    exchanger("heat",1056,352,"Heating","Verhitting")
    pipe("hot",[(1092,352),(1336,352)],MILK,flow)
    sym("hold","Houderbuis",1336,346,110,50)
    text("hold_label",1392,326,"Holding tube","Houderbuis",15,"middle",True)
    pipe("held",[(1336,394),(1280,394),(1280,448),(1160,448)],MILK,flow)
    line("hold_tap",(1248,448),(1248,552))
    meter("TT150160",1248,584)
    sym("PV150190","Driewegklep",1140,416,40,58,"PV150190")
    tag("PV150190",1160,400)
    modes("PV150190",1192,408)
    forward = "PV150190.IsOpen"
    pipe("forward",[(1160,448),(888,448),(888,376),(848,376)],MILK,flow,forward)
    pipe("divert",[(1160,474),(1160,768),(220,768),(220,368),(236,368)],MILK,flow,"PV150190.IsDicht")
    text("diversion",384,748,"Diversion","Omloop",15)
    pipe("regenerated",[(752,376),(712,376),(712,512),(1440,512)],MILK,flow,forward)
    exchanger("cool",1476,512,"Cooling","Koeling")
    pipe("cooled",[(1512,512),(1744,512)],MILK,flow,forward)
    meter("TT150170",1536,352)
    line("outlet_tap",(1536,384),(1536,512))
    port("storage",1744,512,144,"20   Storage","20   Opslag")
    port("separation",1744,336,144,"16   Separator","16   Separator")
    pipe("separator_feed",[(1712,512),(1712,336),(1744,336)],MILK,"SE160100.Separate_State",
         forward,running=1152)
    port("cold",1712,624,176,"45   Ice water","45   IJswater",True,True)
    pipe("ice",[(1712,624),(1476,624),(1476,548)],WATER,flow,forward,sw=3)
    # Steam heats a separate water circuit. The temperature loop controls
    # the steam valve from the measurement at the end of the holding tube.
    signal("loop",(1216,584),(1096,584))
    meter("TIC150160",1064,584,"CV",True,True)
    signal("control",(1064,616),(1064,632),(752,632),(752,649))
    port("steam",32,680,160,"45   Steam","45   Stoom",True)
    pipe("steam_line",[(192,680),(884,680)],STEAM,"PU150200.Fwd_FB","CV150180.PV > 0",sw=3)
    modulating("CV150180",752,680)
    sym("water_heater","Platenwarmtewisselaar",884,644,72,72)
    text("water_heater_name",920,740,"Water heater","Waterverwarmer",15,"middle",True)
    water = "PU150200.Fwd_FB"
    pipe("hot_loop",[(920,644),(920,616),(880,616),(880,536),(1024,536),(1024,388)],HOT,water,sw=3)
    pipe("hot_return",[(1080,388),(1080,536),(1122,536),(1122,680)],HOT,water,sw=3)
    sym("PU150200","Centrifugaalpomp",1080,654,48,50,"PU150200",flip=True)
    tag("PU150200",1104,724)
    modes("PU150200",992,728)
    pipe("water_in",[(1080,666.5),(1016,666.5),(1016,716),(920,716)],HOT,water,sw=3)
    port("cip",32,568,160,"40   CIP","40   CIP",True)
    pipe("wash",[(192,568),(368,568),(368,480)],CIP,"PV150220.IsOpen",sw=3)
    sym("PV150220","Mixproofklep",348,510,40,72,"PV150220")
    tag("PV150220",400,588,"start")
    modes("PV150220",400,556)


def separator():
    header(16,"Separation / fat control / cream cooling","Scheiden / vetregeling / roomkoeling")
    unit("SE160100",624,[("BatchID","Batch","Batch",0),("Separate_StepNo","Separation","Scheiden",0)])
    flow = "MO160101.Fwd_FB"
    port("milk",32,300,160,"15   Pasteuriser","15   Pasteur",True)
    pipe("feed",[(192,300),(360,300),(360,352)],MILK,flow)
    sym("MO160101","Separator",320,352,80,78,"MO160101")
    tag("MO160101",360,464)
    modes("MO160101",304,476)
    value("speed",416,404,120,"MO160101.Toerental",0)
    pipe("skim",[(392,386),(624,386),(624,300),(1104,300)],MILK,flow)
    port("out",1104,300,144,"20   Storage","20   Opslag")
    line("fat_tap",(896,300),(896,240))
    meter("AT160110",896,208)
    meter("AIC160110",896,452,"CV",True)
    signal("measured",(896,240),(896,420))
    signal("output",(864,452),(800,452),(800,476),(776,476),(776,520))
    pipe("cream",[(328,386),(272,386),(272,580),(784,580)],HOT,flow)
    pipe("blend",[(744,580),(744,300)],HOT,flow,"CV160111.PV > 0",sw=3)
    sym("CV160111","Klep pneumatisch",733,498,40,44,"CV160111",rot=90)
    tag("CV160111",788,516,"start")
    modes("CV160111",788,486)
    value("position",788,526,96,"CV160111.PV")
    exchanger("cool",984,580,"Cream cooler","Roomkoeler")
    pipe("cooler_in",[(784,580),(948,580)],HOT,flow)
    pipe("cream_out",[(1020,580),(1136,580)],HOT,"PU160130.Fwd_FB")
    pump("PU160130",1136,580)
    line("outlet_tap",(1080,580),(1080,496))
    meter("TT160120",1080,464)
    port("water",32,736,160,"45   Ice water","45   IJswater",True)
    pipe("cold",[(192,736),(984,736),(984,616)],WATER,"PV160121.IsOpen",sw=3)
    valve("PV160121",624,736)
    pipe("room",[(1178,566.5),(1304,566.5),(1304,224),(1504,224)],HOT,"PU160130.Fwd_FB")
    port("cip_in",1240,168,144,"40   CIP","40   CIP",True)
    pipe("cip_inlet",[(1384,168),(1564,168)],CIP,"PV160204.IsOpen",sw=3)
    tank(2,1528,16)
    port("cip_out",1776,768,112,"40   Return","40   Retour")
    pipe("return",[(1612,768),(1776,768)],CIP,"PV160205.IsOpen",sw=3)
    port("dispatch",1776,712,112,"20   Dispatch","20   Aflevering")
    pipe("dispatch_line",[(1528,712),(1776,712)],HOT,"PV160202.IsOpen")


def storage():
    header(20,"Storage / dispatch","Opslag / aflevering")
    axes = (432,808,1184)
    port("in",32,224,144,"15   Pasteuriser","15   Pasteur",True)
    port("cream_in",32,300,144,"16   Separator","16   Separator",True)
    pipe("separator_feed",[(176,300),(232,300),(232,224)],MILK,"SE160100.Separate_State",running=1152)
    port("cip",32,168,144,"40   CIP","40   CIP",True)
    for i,x in enumerate(axes,1):
        tank(i,x,20)
        for key, y, dx, color, suffix in (("fill",224,-24,MILK,"01"),("cip",168,36,CIP,"04")):
            start = axes[i-2]+dx if i>1 else 176
            for n in range(i,4):
                pipe(f"{key}{i}_{n}",[(start,y),(x+dx,y)],color,f"PV200{n}{suffix}.IsOpen",sw=3 if key=="cip" else 5)
        for j in range(1,i+1):
            end = axes[i] if i<3 else 1392
            pipe(f"out{i}_{j}",[(x,712),(end,712)],MILK,"PU200010.Fwd_FB",f"PV200{j}02.IsOpen")
            pipe(f"return{i}_{j}",[(x+84,768),(end+84 if i<3 else 1776,768)],CIP,f"PV200{j}05.IsOpen",sw=3)
    port("return_port",1776,768,112,"40   Return","40   Retour")
    unit("DL200100",1520,[("BatchID","Batch","Batch",0),("Deliver_StepNo","Dispatch","Aflevering",0)])
    pump("PU200010",1392,712)
    pipe("dispatch",[(1434,698.5),(1752,698.5)],MILK,"PU200010.Fwd_FB")
    sym("HV200040","Handklep",1560,671.5,40,40,"HV200040")
    tag("HV200040",1580,732)
    modes("HV200040",1604,656)
    sym("truck","Tankwagen",1752,659,144,59.4)
    line("flow_tap",(1472,698.5),(1472,592))
    meter("FT200020",1472,560)
    line("temp_tap",(1640,698.5),(1640,464))
    meter("TT200030",1640,432)
    meter("FQ200021",1472,264,"Totaal",True)
    signal("total",(1472,296),(1472,528))
    value("batch",1512,308,108,"FQ200021.BatchTotal",0)
    text("batch_label",1512,304,"Batch","Batch",13)
    sym("sample","Monsterkraan",1680,698,30,44)


def cleaning():
    header(40,"Solutions / heating / two circuits","Reinigingsmiddelen / verwarming / twee circuits")
    unit("CI400100",760,[("Circuit1_Target","Circuit 1","Circuit 1",0),("Circuit2_Target","Circuit 2","Circuit 2",0)])
    for i,(name,en,nl) in enumerate((("TA400200","Caustic","Loog"),("TA400300","Acid","Zuur"),("TA400400","Water","Water"))):
        x=128+i*312
        vessel(name,x,316)
        text(name+"_name",x,156,en,nl,16,"middle",True)
        if i<2:
            obj=f"PU400{i+2}01"
            pipe(name+"_dose",[(x,415.2),(x,488),(x+80,488)],CIP,obj+".Fwd_FB",sw=3)
            pump(obj,x+80,488)
            pipe(name+"_out",[(x+122,474.5),(x+144,474.5),(x+144,604),(880,604)],CIP,obj+".Fwd_FB",sw=3)
        else:
            pipe(name+"_water",[(x,415.2),(x,604),(880,604)],WATER,"TA400400.Empt_State",sw=3,running=1152)
    exchanger("heater",916,604,"Heater","Verwarmer")
    port("steam",32,704,160,"45   Steam","45   Stoom",True)
    pipe("steam_in",[(192,704),(916,704),(916,640)],STEAM,"CI400100.AnyPhaseRunning",sw=3)
    valve("CV400110",696,704)
    value("steam_position",740,716,100,"CV400110.PV")
    meter("TIC400110",916,448,"CV",True)
    signal("regulate",(884,448),(816,448),(816,656),(696,656),(696,673))
    line("sensor",(916,480),(916,504),(972,504),(972,568),(936,568))
    for n,y in ((1,216),(2,544)):
        stem=f"400{n+4}"
        supply="PU"+stem+"01"
        back="PU"+stem+"02"
        text("circuit"+str(n),1120,y-76,f"Circuit {n}",f"Circuit {n}",18,bold=True)
        value("target"+str(n),1120,y-64,136,f"CI400100.Circuit{n}_Target",0)
        pipe("supply"+str(n),[(952,604),(1104,604),(1104,y),(1200,y)],CIP,supply+".Fwd_FB",sw=3)
        pump(supply,1200,y)
        pipe("send"+str(n),[(1242,y-13.5),(1720,y-13.5)],CIP,supply+".Fwd_FB",sw=3)
        line("tap"+str(n),(1376,y-13.5),(1376,y-44))
        meter("FT"+stem+"03",1376,y-76)
        for code, targets in ((10,["TA100100","TA100200","TA100300"]),(15,["WW150100","TA150100"]),
                              (16,["SE160100","TA160200"]),(20,["TA200100","TA200200","TA200300"])):
            condition = " or ".join(f"CI400100.Circuit{n}_Target == '{target}'" for target in targets)
            for direction, height, en, dutch, reverse in (("out",y-13.5,"Supply","Aanvoer",False),
                                                         ("back",y+128,"Return","Retour",True)):
                port(f"{direction}{n}_{code}",1720,height,168,f"{code}   {en}",f"{code}   {dutch}",
                     reverse=reverse, visible=[{"expr":condition}])
        for direction, height in (("out",y-13.5),("back",y+128)):
            text(f"{direction}{n}_free",1804,height+5,"Free","Vrij",14,"middle",
                 visibleWhen=[{"tag":f"CI400100.Circuit{n}_Target","op":"==","value":""}])
        pipe("return"+str(n),[(1720,y+128),(1504,y+128),(1504,y+96),(1206,y+96)],CIP,back+".Fwd_FB",sw=3)
        sym(back,"Centrifugaalpomp",1158,y+70,48,50,back,flip=True)
        tag(back,1182,y+144)
        modes(back,1224,y+128)
        pipe("recover"+str(n),[(1158,y+82.5),(1080,y+82.5),(1080,768),(240,768),(240,772)],CIP,back+".Fwd_FB",sw=3)
        for i,k in enumerate(("TT"+stem+"04","AT"+stem+"05")):
            x=1320+i*232
            top=y+96 if i==0 else y+128
            line(k+"_tap",(x,top),(x,top+36))
            meter(k,x,top+68)
    sym("sewer","Afvoer",225,772,30,28)
    text("return_label",240,750,"Drain","Riool",15,"middle",True)


def utilities():
    header(45,"Ice water / steam / compressed air","IJswater / stoom / perslucht")
    unit("UT450100",1200,[("Temp","Ice water","IJswater",1),("SteamPressure","Steam","Stoom",1),
                          ("AirPressure","Air","Perslucht",1)])
    for i,(en,nl,medium,obj,point) in enumerate((
        ("Ice water","IJswater",WATER,"PU450101","TT450102"),
        ("Steam","Stoom",STEAM,"CV450201","PT450202"),
        ("Compressed air","Perslucht","@signal","MO450301","PT450302"))):
        y=248+i*224
        text("title"+str(i),32,y-64,en,nl,18,bold=True)
        flow = obj+".Fwd_FB" if i!=1 else "UT450100.AnyPhaseRunning"
        pipe("feed"+str(i),[(144,y),(520,y)],medium,flow)
        if i==0:
            exchanger("chiller",300,y,"Chiller","Koeler")
            pump(obj,520,y)
            start=(562,y-13.5)
            port("return",1720,y+128,168,"10   Return","10   Retour",False,True)
            pipe("return_line",[(1720,y+128),(300,y+128),(300,y+36)],WATER,flow,sw=3)
        elif i==1:
            modulating(obj,520,y)
            start=(520,y)
        else:
            sym(obj,"Compressor",500,y-20,40,40,obj)
            tag(obj,520,y+44)
            modes(obj,548,y-36)
            start=(540,y)
        pipe("supply"+str(i),[start,(1720,start[1])],medium,flow)
        center = y-44 if i==1 else y-96
        line("tap"+str(i),(832,start[1]),(832,center+32))
        meter(point,832,center)
        sym("check"+str(i),"Terugslagklep",1080,start[1]-13,40,26)
        sym("manual"+str(i),"Handklep",1240,start[1]-27,40,40)
        destinations = ((10,15,16,20),(15,40),(15,16,20,40))[i]
        for j, code in enumerate(destinations):
            outlet = start[1]+(j-1)*40
            if j != 1:
                pipe(f"branch{i}_{j}",[(1520,start[1]),(1520,outlet),(1720,outlet)],medium,flow,sw=3)
            _, en, dutch, _ = SHEETS[code]
            if code == 20:
                en,dutch = "Storage","Opslag"
            port(f"port{i}_{j}",1720,outlet,168,f"{code}   {en}",f"{code}   {dutch}")


DRAW = {15:pasteur,16:separator,20:storage,40:cleaning,45:utilities}
