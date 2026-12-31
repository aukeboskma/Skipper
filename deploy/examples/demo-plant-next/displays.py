"""Build the released displays, fixed menu and layout."""

from common import nl
from controls import caption
from drawing import ELEMENTS, LAYERS, SHEETS, add, intake_sheet, instrument, text
from faceplates import PLATES
from model import INSTANCES, TEXT_LISTS, write
from overview import overview

PENS = {
    10: ("TA100100.Level", "TA100200.Level", "TA100300.Level", "TA100100.Fill_StepNo"),
    15: ("TT150160.PV", "TIC150160.SP", "PDT150211.PV", "WW150100.Prod_StepNo"),
    16: ("AT160110.PV", "AIC160110.SP", "TT160120.PV", "SE160100.Separate_StepNo"),
    20: ("TA200100.Level", "TA200200.Level", "TA200300.Level", "DL200100.Deliver_StepNo"),
    40: ("TT400504.PV", "TT400604.PV", "CI400100.Temp", "CI400100.Circuit1_StepNo"),
    45: ("TT450102.PV", "PT450202.PV", "PT450302.PV", "UT450100.Ice_StepNo"),
}


def diagnosis(section):
    name, en, dutch, area = SHEETS[section]
    text("title",32,50,f"{section}   {en}",f"{section}   {dutch}",24,bold=True)
    text("subtitle",32,80,"Trends and alarms","Trends en alarmen",15)
    add("back_to_process","button","val",x=32,y=102,w=200,h=40,**caption("P&ID","P&ID"),
        action={"type":"display","target":name})
    add("time","time_range","val",x=520,y=28,w=1368,h=64,span_s=28800)
    add("trend","trend","val",x=32,y=162,w=1856,h=350,tags=list(PENS[section][:-1]),step=PENS[section][-1],
        period=True,live=True,span_s=28800)
    text("history_title",32,552,"Alarm history","Alarmhistorie",18,bold=True)
    add("history","alarm_history","val",x=32,y=572,w=1856,h=252,object=area,size=14)


def menu():
    items = [caption("Plant","Fabriek",id="plant",target="Demo flow")]
    for code,(name,en,dutch,area) in SHEETS.items():
        units = [o["name"] for o in INSTANCES if o.get("parent")==area]
        items.append(caption(f"{code}   {en}",f"{code}   {dutch}",id=f"area{code}",items=[
            caption("P&ID","P&ID",id=f"pid{code}",target=name,objects=units),
            caption("Trends and alarms","Trends en alarmen",id=f"history{code}",target=name+" history")]))
    add("navigation","menu","val",x=0,y=0,w=1920,h=144,items=items,**{"title":"Demo","title_i18n":nl("Demo")})


def documents():
    from sheets import DRAW
    docs = [
        {"kind":"symbol","name":"Demo field","doc":instrument()},
        {"kind":"symbol","name":"Demo panel","doc":instrument(True)},
        *({"kind":"faceplate","name":n,"doc":doc} for n,doc in PLATES.items()),
    ]

    def sheet(name,en,dutch,area,draw,height=856):
        ELEMENTS.clear()
        draw()
        doc = {"title":en,"title_i18n":nl(dutch),"area":area,"order":len(docs),"home":name=="Demo flow",
               "width":1920,"height":height,"background":"@sheet","crossings":"gap",
               "layers":[{"id":key,"name":label,"name_i18n":nl(translation),"operator":key=="tags"}
                         for key,label,translation in LAYERS],"elements":ELEMENTS.copy()}
        docs.append({"kind":"display","name":name,"doc":doc})

    sheet("Demo flow","Plant flow","Stroomschema","Demo",overview)
    for code,(name,en,dutch,area) in SHEETS.items():
        sheet(name,"P&ID "+en,"P&ID "+dutch,area,intake_sheet if code==10 else DRAW[code])
        sheet(name+" history",en+" · Trends and alarms",dutch+" · Trends en alarmen",area,lambda: diagnosis(code))
    sheet("Demo menu","Menu","Menu","Demo",menu,144)
    docs.append({"kind":"layout","name":"Demo","doc":{"title":"Demo plant","title_i18n":nl("Demofabriek"),
                 "default":True,"width":1920,"height":1000,"start":"Demo flow",
                 "areas":[{"id":"top","size":144,"display":"Demo menu"}]}})
    return docs


if __name__ == "__main__":
    write("demo-displays.json",{"documents":documents(),"text_lists":TEXT_LISTS})
