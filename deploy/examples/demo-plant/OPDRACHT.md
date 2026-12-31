# Opdracht: de demofabriek uitbreiden

Je ontwerpt en bouwt de nieuwe demofabriek van Skipper, een SCADA-pakket voor de procesindustrie. De huidige demo
(`deploy/examples/demo-plant-old`) werkt, maar is te eenvoudig. De nieuwe moet voelen als een echte zuivelfabriek: apparaten met
alles wat een operator en een monteur nodig hebben, tanks met fases, vergrendelingen en instellingen, en P&ID's die
samen één ontwerp vormen.

Jij ontwerpt. Hieronder staat wat de objecten moeten kunnen, niet hoe ze eruitzien.

## 1. Afspraken

- **Aparte map.** Je werkt alleen in `deploy/examples/demo-plant/`. De bestaande demo, de code van Skipper en de tests
  blijven zoals ze zijn. Alleen ronde 4 heeft code buiten deze map nodig; die staat daar beschreven.
- **Claude controleert alles via git.** Lever per ronde één pull request op `main`, met een branch zoals
  `chatgpt/demo-ronde-1`. Claude importeert het in een lege Skipper, bekijkt elk scherm, bedient de fases en schrijft op
  wat beter moet. Begin pas aan de volgende ronde als de eigenaar zegt dat het goed is. Je voegt zelf niets samen.
- **Kun je geen pull request maken,** lever dan een zip met `changes.patch` (`git diff --binary`) en de hele map, en noem de
  commit waarop je begon.
- **Direct te importeren.** `demo-plant.json` en `demo-displays.json` moeten zonder handwerk in Skipper kunnen. Ze worden
  gemaakt door `model.py` en `displays.py`; bewerk de JSON nooit met de hand. Worden de scripts te lang, splits ze dan in
  meer `.py`-bestanden in deze map.
- **Verzin geen velden of functies.** Lees eerst de bronnen van hoofdstuk 2. Kan Skipper iets niet, laat het weg en meld het.
- **Geen namen** van leveranciers, klanten, fabrieken of hun producten, ook niet in branch, commit of plaatje. Siemens en
  open standaarden mogen. Alle tags zijn verzonnen. De repository is openbaar.
- **Talen.** Basistekst Engels, vertaling in `…_i18n.nl`, kort en zoals een operator het zegt.
- Voeg per pull request één bestand toe in `changelog.d/`. Wijzig `CHANGELOG.md` niet.

Voor je oplevert:

```bash
python3 -B model.py && python3 -B displays.py && python3 -B check.py
python3 scripts/names.py                       # vanuit de hoofdmap
node --test scripts/tests/theme.test.cjs       # idem
cargo test -p skipper-runtime hmi_load         # idem; GitHub draait deze ook
```

Pas `check.py` niet aan. Denk je dat het een fout heeft, meld dat dan. Kon je iets niet draaien of niet bekijken, zeg dat er
eerlijk bij: Claude kijkt het dan extra na.

## 2. Lees eerst

| Bron | Waarvoor |
|---|---|
| `model.py`, `displays.py` in deze map | **Begin hier.** Twee tanks met twee fases die in Skipper geprobeerd zijn: faceplate, fases starten, instellen |
| `deploy/examples/demo-plant-old/` | De huidige demo: tags, P&ID's, batches, menu, trends |
| `docs/procesbeelden.md` | Formaat van beelden, symbolen, faceplates, animaties |
| `docs/symbolen.md`, `apps/skipper-runtime/web/hmi-symbols.js` | Ingebouwde symbolen |
| `docs/theme-colours.md`, `docs/ui-style.md` | Kleuren met een vaste betekenis, stijl van de schermen |
| `docs/units-and-phases.md`, `docs/plc-units.md` | Fases, transfers, toestanden, commando's |
| `docs/text-lists.md` | Teksten van interlocks, running faults en stappen: de PLC stuurt een nummer |
| `docs/operating.md`, `docs/alarms.md`, `docs/menu.md`, `docs/screen-variables.md` | Bediening en rechten, alarmen, menu, schermvariabelen |
| `apps/skipper-runtime/src/simplc/behaviour.rs` | Waarop de ingebouwde simulatie reageert |
| `docs/images/demo-pasteuriser.png`, `docs/images/unit-faceplate.png` | Hoe het er nu uitziet |

## 3. De fabriek

Verzonnen zuivelfabriek. De bestaande tags en hun betekenis blijven; de rest vul je aan. Tags zijn 2–4 letters en 6 cijfers
zonder streepje; de eerste twee cijfers zijn de sectie.

| Sectie | Inhoud |
|---|---|
| 10 Ontvangst | Twee losplaatsen met elk een eigen leiding, pomp en debietmeting met teller; filter en koeler bij losplaats 1, drie rauwemelktanks |
| 15 Pasteur | Voorloopbak, regeneratie, verhitting, houderbuis, omloopklep, koeling, heetwaterkring, drukverschilbewaking |
| 16 Scheiden | Separator, vetstandaardisatie met regelklep, roomkoeler, roomtank |
| 20 Opslag | Drie tanks gepasteuriseerde melk, aflevering |
| 40 Reiniging (CIP) | Loog-, zuur- en watertank, verwarmer, doseerpompen, twee circuits met aanvoer en retour |
| 45 Hulpstoffen | IJswater, stoom, perslucht, op één overzichtelijk blad |

Vind je een andere indeling beter, stel die dan voor in ronde 1. Houd het onder ongeveer 250 objecten: het moet als demo op
één kleine machine draaien.

**Routes.** Elke route is een object van het type Transfer, met bron en bestemming. Deze moeten er zijn:

| Van | Naar | Aantal |
|---|---|---|
| Elke losplaats (2) | Elke rauwemelktank (3) | 6 |
| Elke rauwemelktank (3) | Pasteur | 3 |
| Pasteur | Elke opslagtank (3) | 3 |
| Separator | Roomtank | 1 |
| Elke opslagtank (3) | Aflevering | 3 |

Beide losplaatsen kunnen tegelijk lossen, elk naar een andere tank. Een tank krijgt van één bron tegelijk; een tweede aanvraag wacht in
de rij. De leidingen en kleppen op het P&ID moeten elke route ook echt mogelijk maken.

## 4. Apparaten

Dit is wat operators en monteurs in een bestaand, volwassen bedieningssysteem per apparaat gewend zijn. Maak templates
`Demo_…` met een gezamenlijke basis, zodat elk apparaat hetzelfde werkt.

**Voor elk apparaat gelijk**

- Bedrijf: automaat, hand, simulatie van de terugmelding, alarmen onderdrukt. Een blauw merkteken voor hand, een ander
  voor onderdrukt en simulatie, zichtbaar op het P&ID.
- Storing als verzamelbit met één alarm, en de afzonderlijke oorzaken in het faceplate. Niet bevestigde storing, hardware-
  of busstoring, resetknop.
- Gealloceerd: welke fase het apparaat nu gebruikt. Een apparaat dat een fase gebruikt, zet je niet per ongeluk in hand.
- Vergrendeling met reden: waarom het nu niet mag schakelen.

| Object | Functie | Wat het laat zien en doet | Instellingen |
|---|---|---|---|
| Klep, aan/uit | Leiding openen of sluiten | Sturing van de PLC en het echte stuursignaal apart, eindstand open en dicht, tussenstand, open/dicht in hand, aantal schakelingen, aantal storingen | Vertraging bij openen en sluiten, tijd tot storing bij openen, bij sluiten en bij onverwacht verliezen van de stand |
| Dubbelzittingsklep (mixproof) | Twee producten veilig langs elkaar | Als de klep, en apart: boven- en onderzitting lichten tijdens CIP met eigen terugmelding, storing en teller | De tijden per zitting |
| Regelklep | Doorlaat regelen | Gevraagde en gemeten stand, afwijking, hand-waarde | Bereik, grens en tijd voor afwijking |
| Handklep met melding | Stand bewaken die een mens zet | Stand, en de stand die een fase verwacht | – |
| Motor, pomp, roerwerk | Draaien | Sturing en terugmelding, laag/hoog of links/rechts waar dat past, bedrijfsuren, starts, thermische storing, werkschakelaar uit | Start- en stopvertraging, tijd tot storing |
| Motor met frequentieregelaar | Draaien op toerental | Daarnaast setpunt en werkelijk toerental, stroom, vermogen, foutcode als tekst | Minimum, maximum, hellingtijd |
| Analoge meting | Temperatuur, druk, niveau, debiet, geleidbaarheid | Waarde, ruwe waarde, buiten bereik, draadbreuk, hand-waarde | Bereik, filter, grenzen LL, L, H, HH met hysterese |
| Digitale melding | Niveauschakelaar, stand, drukschakelaar | Ingang van het veld en waarde na vertraging apart, hand-waarde, teller | Aan- en uitvertraging, omkeren |
| Regelaar (PID) | Waarde op setpunt houden | Setpunt, meetwaarde, uitsturing, automaat/hand, setpunt van fase of operator | P, I en D, grenzen van de uitsturing |
| Teller | Hoeveelheid optellen | Totaal, batchtotaal, debiet, reset | Eenheid per puls |
| Transfer | Route van bron naar bestemming | Gevraagd, geselecteerd, loopt, plaats in de rij, doel en werkelijke hoeveelheid, eigen voorwaarden | Doelhoeveelheid |
| Area | Deel van de fabriek | Hoogste alarm, of er een fase loopt of in held staat | – |

Gebruik de attribuutnamen die Skipper al kent, want symbolen en simulatie werken daarop: `Storing`, `UnAck_Fault`, `HW_Fault`,
`Hand`, `Simulatie`, `Onderdrukt`, `Alloc`; klep `Open`, `IsOpen`, `IsDicht`, `UppSeat`, `LowSeat`, `UppSeat_FB`, `LowSeat_FB`; motor
`Draait`, `Fwd_FB`, `Low`, `Rev`, `Toerental`; meting `PV`; regelaar `SP`, `PV`, `CV`, `Actief`; melding `Signaal`; teller `Totaal`;
commando's `ManMode`, `SimMode`, `AlarmSupressMode` (één p), `AlarmReset`, `ManMain1`, `ManMain2UppSeat`, `ManLowSeat`, `ManRun`,
`ManLow`, `ManRev`. Transfer: zie `docs/plc-units.md`. Nieuwe namen zijn Engels.

Commando's en instellingen krijgen `access: "read_write"` met een `operate.function` uit `docs/operating.md`. Elke instelling staat op
een faceplate, met grenzen, en heeft per object een beginwaarde (`sim_start`, zie `tank()` in `model.py`). Zet de grenzen van een getal
ook in de template (`"limits": { "min": …, "max": … }` in `operate`): dan controleert de server ze. Een keuze, zoals aan/uit of een
programma, krijgt knoppen in plaats van een getal om in te typen en houdt `parameter: true`.

## 5. Tanks

Een tank is een unit volgens ISA-88 met eigen fases. Zo is het in `model.py` begonnen: elke fase is een eigen object
`<tank>_<fase>` onder de tank, van een template dat afgeleid is van `Demo_Phase`. De tank heeft zelf `<fase>_State`, `_C` en `_StepNo` op
**hetzelfde adres**; daaraan herkent de simulatie dat hij het niveau moet bewegen (`Fill` en `Empt`, niet hernoemen).

**De tank zelf:** niveau, volume, gewicht, temperatuur; product en batch; niveauschakelaars laag, hoog en hoog-hoog; mangat.
Reinigingsstatus (vuil, reiniging loopt, schoon, verlopen) met resterende schoontijd. Hoe lang het product al in de tank zit, met
waarschuwing en grens. Kwaliteit: niet bemonsterd, wacht op uitslag, vrijgegeven, afgekeurd.

Interlock (IL) = voorwaarde om te **starten**. Running fault (RF) = tijdens het lopen; de fase gaat dan naar **held** en gaat pas verder
na *Restart*. Een bit is waar als hij blokkeert. Nummer ze vanaf 1 zonder gat.

**Teksten komen uit lijsten.** De PLC stuurt per voorwaarde een bit (`IL1`) en een nummer (`IL1_Text`); Skipper zoekt de tekst op in een
lijst. Alle redenen staan samen in `REASONS` in `model.py`, elk met een vast nummer: dezelfde reden heeft overal hetzelfde nummer en
dezelfde tekst. Kies een logische nummering per soort (tank, fases, apparaten, routes, CIP) en schrijf teksten die een operator meteen
begrijpt. De stappen staan per fase in `STEPS`, vanaf 1; de ingebouwde simulatie blijft op stap 1 staan.
Tanks hebben dezelfde fases, maar stapnummers en teksten kunnen per tank verschillen. Zo'n tank krijgt een eigen lijst met `steps` in
`tank()`; `TA100200` is het voorbeeld. Laat dat in de demo op een paar plekken zien, en log stappen en voorwaarden (`historize`): dan staan
de teksten ook in de trend. Gebruik zo'n lijst ook voor andere nummers, zoals de foutcode van een
frequentieregelaar, een CIP-programma of de status van een monster.

| Fase | Stappen, ongeveer | Interlocks | Running faults | Instellingen |
|---|---|---|---|---|
| `Fill` Vullen | Route openen, eerste product naar riool, vullen, leiding naspoelen, uitlekken | Tank niet schoon of schoontijd verlopen; reiniging, legen of onderhoud loopt; tank vol; ander product in de tank; mangat open | Klep- of pompstoring, hoog-hoog niveau, mangat open, bron weg, meting onbetrouwbaar, noodstop | Stop bij niveau, tijd en hoeveelheid naar riool, naspoeltijd en -hoeveelheid, uitlektijd |
| `Empt` Legen | Route openen, legen, naspoelen van bovenaf, leiding leegduwen, uitlekken | Reiniging of onderhoud loopt; tank leeg; niet vrijgegeven; bestemming niet beschikbaar | Klep- of pompstoring, bestemming weg, geen debiet, noodstop | Leegvertraging, aantal en duur van de spoelingen, hoeveelheid naar de leiding |
| `Agit` Roeren | Wachten op niveau, laag toerental, hoog toerental, pauze, nadraaien | Niveau te laag; mangat open; onderhoud | Motorstoring, mangat open, niveau te laag, toerental niet gehaald | Automatisch starten, tijd aan en uit, niveau voor laag en hoog toerental, beide toerentallen |
| `Cool` Koelen | Koelen, op temperatuur houden | Tank leeg; roerwerk niet beschikbaar; geen ijswater | Klepstoring, temperatuurmeting fout, maximale koeltijd voorbij | Setpunt, hysterese, maximale koeltijd |
| `CIP` Reinigen | Voorspoelen, loog, tussenspoelen, zuur, naspoelen, uitlekken | Tank niet leeg; andere fase loopt; geen programma gekozen; circuit bezet; mangat open | Temperatuur, geleidbaarheid of debiet te laag; klep- of pompstoring; circuit weg | Programma, toerental van roerwerk en retourpomp, uitlektijd |
| `QC` Kwaliteitscontrole | Homogeen roeren, monster nemen, wacht op uitslag, beoordelen, vrijgegeven of afgekeurd | Tank leeg; vullen, legen of reiniging loopt; roerwerk niet beschikbaar; monster van deze batch al vrijgegeven | Uitslag buiten de grenzen, uitslag te laat, roerwerkstoring | Roertijd voor het monster, wachttijd op de uitslag, grenzen voor vet, eiwit, zuurgraad en temperatuur |
| `Maint` Onderhoud | Vergrendeld | Tank niet leeg; andere fase loopt | – | – |

**Roeren en kwaliteitscontrole horen bij elkaar.** `QC` begint met roeren via `Agit`, zodat het monster klopt. De uitslag vult een mens in
(zie `docs/manual-entry.md`), naast de grenzen, met een duidelijk goed of fout per waarde. Pas na vrijgave mag `Empt` starten: dat is daar een
interlock met een eigen tekst. Nieuwe melk in de tank maakt de vrijgave ongeldig. Laat op de tank en op het P&ID zien of hij draait en wat de
kwaliteitsstatus is.

Vul de lijsten aan waar je iets mist. Geef de pasteur, separator en het CIP-station op dezelfde manier fases, zoals opstarten,
steriliseren, productie, watercirculatie en reinigen, elk met interlocks, running faults, stappen en instellingen.

**Faceplate van de tank,** in tabbladen: overzicht (hoe staat de tank ervoor en wat blokkeert hem), fases met commando's en
voorwaarden, **parameters gegroepeerd per fase**, alarmen, trend, notities. Bij veel instellingen: een kop per fase, geen lijst
met bitnamen. Pasteur en CIP krijgen hetzelfde patroon.

## 6. Het visuele ontwerp

Alles moet één geheel zijn: menu, overzicht, P&ID's, faceplates en trends. Bedenk eerst het systeem en teken daarna pas.
Leg het vast in `ONTWERP.md` (hoogstens twee pagina's):

- **Lagen van informatie,** naar ISA-101: stroomschema van de fabriek, bedieningsbeeld per sectie, faceplate, diagnose. Wat ziet een operator
  in vijf seconden, en waar klikt hij heen?
- **Vaste plekken** op elk blad: titelblok, legenda, kaart van de unit met fase en batch, verwijzingen naar andere bladen.
- **Raster en maten:** symboolmaten, lijndiktes voor hoofdleiding, hulpleiding en signaal, lettergroottes, afstanden.
- **Kleur** alleen uit het thema (`@active`, `@product`, `@cip`, …). Rust is grijs; kleur betekent iets. `@fault` alleen voor storing.
- **Eigen symbolen** `Demo …` waar de ingebouwde tekortschieten. Ze passen bij de ingebouwde in lijndikte en hoek.

**Het stroomschema** is het hoogste beeld en het startscherm: geen P&ID, maar de hele fabriek als blokken, lijnen en knooppunten. Zie
`schets-stroomschema.png` in deze map. De schets legt vast wat erop staat; de vormgeving volgt jouw eigen systeem.

- **Blok** per losplaats, tank, pasteur, separator, CIP-station en aflevering, plus één voor de hulpstoffen: naam, tag, fase met de kleur
  van zijn toestand, stap, niveau bij een tank, kwaliteitsstatus en aantal alarmen. Een klik opent het P&ID van dat onderdeel.
- **Lijn** alleen waar product, room of reiniging heen kan. Een route die loopt krijgt de kleur van het medium en beweegt; de rest is grijs.
- **Knooppunt** op elke plek waar een route gekozen wordt: gevuld als de route er openstaat, anders open. Tussen de losplaatsen en de
  rauwemelktanks is dat een matrix: een verticale leiding per losplaats, en een knooppunt waar die de inlaat van een tank kruist (2 × 3).
  Een klik op een knooppunt opent de transfer. Kruisen twee lijnen zonder knooppunt, onderbreek er dan één.
- Lijnen en knooppunten volgen de transfers uit hoofdstuk 3, niet losse kleppen. Kleppen, pompen en metingen staan hier niet op.

De P&ID's mogen duidelijk uitgebreider en mooier dan nu:

- Compleet als een echt P&ID: handkleppen, terugslagkleppen, monsterkranen, sproeibollen, meetpunten met ISA-5.1-bollen, regelkringen
  met signaallijnen, CIP-aanvoer en -retour, afvoer. Alleen wat klopt met het proces; geen versiering.
- Stroom van links naar rechts, zo min mogelijk kruisingen, leidingen recht op de aansluiting van het symbool, uitgelijnde
  rijen, lucht rond de tanks.
- Leidingen laten zien of er iets stroomt en wat (product, CIP, water), met `flowTag` en `visibleWhen`.
- Geen tekst over een lijn, symbool of andere tekst, ook niet in het Nederlands en bij grote waarden. Tekst minstens 12.
- Een blad is 1920 × 856 onder het menu van 144 hoog. Wordt het te vol, splits het dan.
- Waarde, eenheid en tagnaam staan bij elk type op dezelfde plek.

Beelden: stroomschema, een P&ID per sectie, een CIP-overzicht, een blad met trends en alarmen per sectie, en het menu. Kun je
beelden echt tekenen (Skipper met een browser), bekijk ze dan zelf en doe de plaatjes bij de pull request. Kan dat niet, zeg dat.

## 7. Techniek waar het vaak misgaat

- **Adressen.** Elk object een eigen stuk datablok, getallen op een even byte, geen overlap. Hetzelfde adres twee keer mag alleen voor
  de fase-attributen op de tank. Houd ruimte vrij voor uitbreiding.
- **Toestanden en commando's** van fases liggen vast: 512 Idle, 1152 Running, 2048 Complete, 4224 Held, 8192 Aborted,
  16384 Stopped. Commando's: Start 65536, Reset 131072, Hold 262144, Restart 524288, Abort 1048576, Finalize 2097152, Stop 4194304.
- **Het element `unitboard`** toont de fases onder een object. Het stopt bij het eerste ontbrekende nummer in `IL1`, `IL2`, ….
- **Tekstlijsten** (`text_lists`): een attribuut verwijst met `text_list` naar de lijst. De stappen van een fase staan in de lijst met de naam
  van de template van die fase. `sim_start` is het nummer dat de gesimuleerde PLC stuurt; 0 betekent dat de plek niet in gebruik is.
- **PLC-adressen** blijven `127.0.0.1:10103` (`PLC1`) en `127.0.0.1:10104` (`PLC2`). Nooit een ander adres.
- **`id`'s** zijn uniek per document en blijven hetzelfde bij een volgende ronde.
- De twee JSON-bestanden zijn de enige JSON in deze map: Skipper leest alles in de map in.
- Batches: neem `batch` over zoals in de huidige demo, zodat `/batches` blijft werken.

## 8. Rondes

1. **Ontwerp en één voorbeeld.** `ONTWERP.md`, de basis van de apparaten, klep, motor, meting en melding met faceplate, één complete
   rauwemelktank met alle zeven fases, en het P&ID van de ontvangst. Aan dit blad beoordelen we de stijl.
2. **Alle objecten.** De overige apparaten, alle tanks, pasteur, separator, CIP-station en hulpstoffen, met faceplates, stapteksten,
   alarmen en beginwaarden.
3. **Alle beelden.** Overzicht, overige P&ID's, trends en menu, in de goedgekeurde stijl.
4. **Gedrag.** De gesimuleerde PLC laat het hele verhaal lopen: fases sturen kleppen en pompen, interlocks en running faults volgen uit
   het proces, de beginwaarden (`sim_start`) komen uit `demo-plant.json`. Nieuw bestand in `apps/skipper-runtime/examples/demo_plc/`, met hooguit een paar
   regels in `units_demo_plc.rs`. De huidige demo moet blijven werken.

Zet in elke pull request: wat erin zit, wat je zelf bedacht hebt, wat je niet kon controleren, en wat je wilt laten beslissen.
