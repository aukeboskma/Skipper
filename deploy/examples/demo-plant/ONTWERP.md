# Bedieningsbeelden van de demofabriek

## Van fabriek naar oorzaak

Binnen vijf seconden moet je de productweg kunnen volgen, de tank met een onderbroken fase
vinden en zien welke batch vrijgegeven is. Lees het blad van links naar rechts. Lees een
tankkolom van boven naar beneden, van batch en fase via inhoud naar bestemming.

| Laag | Eerste vraag | Verder |
|---|---|---|
| 1 · Fabriek | Welke sectie vraagt aandacht? | Het stroomschema toont de units en de actieve routes. Een blok opent het P&ID. Een knooppunt opent de transfer. De twee losplaatsen hebben elk een eigen leiding naar alle drie de tanks. |
| 2 · Sectie | Waar loopt product en wat staat stil? | Volg de bewegende lijn tot aan de klep. Klik op een symbool of unitkaart. |
| 3 · Bediening | Mag ik starten? | Bovenaan staan toestand en blokkering. Kies Fasen voor de betreffende fase, de actuele stap en de voorwaarden. Kies Monster voor de uitslag. |
| 4 · Diagnose | Wat veranderde er eerst? | Vergelijk PLC-opdracht, uitgang en veldsignaal. Leg in de trend stap en meting naast elkaar. Op het sectieblad delen trend en alarmhistorie één tijdvak. |

De sectienummers blijven 10, 15, 16, 20, 40 en 45. Het menu van 144 px blijft boven
het werkvlak van 1920 × 856. Het stroomschema opent als eerste. Bladpijlen tonen
sectienummer en bestemming en openen het doelblad. De tijdkiezer op het diagnoseblad
stuurt de trend en de alarmhistorie van de sectie.

## Blad en leesrichting

- Linksboven staan sectienummer, titel en procesfunctie. Rechts staan de unitkaarten op
  één hoogte boven hun apparatuur. De kop bevat de tag en het niveau. Daaronder staan
  batch, activiteit, fase en kwaliteit. Bij gelijktijdige fases heeft held voorrang in
  de samenvatting. Het fasebord toont alle fases afzonderlijk.
- De twee aanvoerleidingen liggen boven de tanks, de productafvoer onder de tanks en de CIP-retour
  daaronder. Korte verticale aftakkingen komen loodrecht op de aansluitingen.
  Een onderbreking betekent kruisen, een T betekent aansluiten. De legenda staat
  onderaan, met rechts ruimte voor de knoppen van de viewer.
- Elke tank heeft links een koelmantel met een eigen koelklep in de toevoer.
  De pijlen met 45 wijzen naar de ijswateraanvoer en -retour. Rechts openen de
  ISA-bollen LT en TT en hun waarden de bijbehorende meting. De H, S en U van
  het roerwerk staan boven de tag van het roerwerk.
- Raster 8 px, details op 4 px of de exacte poort van een symbool. Buitenmarge 24 px,
  minimaal 8 px tussen tekst en naastliggende onderdelen. Tankassen op 376 px afstand.
  Tank met mantel 136 × 252, klep 40 × 44, pomp 48 × 50, meetbol 64 × 64.
  Hoofdleiding 5 px, hulp en afvoer 3 px, instrumentaansluiting 1,5 px, signaal 1,5 px
  met streep 5 en tussenruimte 4. Eigen symbolen heten `Demo …` en volgen dezelfde
  ronde bollen, rechte stelen, driehoeken en contouren van 1,5 tot 2 px.
- Bladtitel 24 px, kernwaarde 18 px, overige waarden 15 px, bijschriften 13–14 px,
  tags minimaal 12 px. Meetbollen dragen letters boven het nummer. Meetvelden staan
  naast de bol. Eenheid rechts van het getal in hetzelfde veld. Verticale kleppen hebben
  hun tag naast de leiding. Horizontale apparaten hebben hem eronder.

## Betekenis en bediening

Rustige vlakken gebruiken `@sheet`, `@field` en `@equipment`. Niveau is `@level`.
Een leiding in rust is grijs. Alleen bij stroming verschijnt een bewegende lijn
in `@product`, `@product_done`, `@water`, `@cip`, `@hot_water` of `@steam`.
Signalen gebruiken `@signal`. Open en actief krijgen `@active`, aangevraagd
`@requested` en held `@paused`. Een onbetrouwbare meting of een monster buiten
de grenzen krijgt `@bad`. Alleen een storing krijgt `@fault`.
Hand heeft een blauwe H, simulatie een S en alarmonderdrukking een U.
De letters houden de drie afwijkingen ook samen leesbaar.

Bij apparaten staan stand of meetwaarde, bedrijf en storing boven de knoppen.
Daaronder staan toewijzing, blokkeerreden en losse signalen. Zonder vergrendeling
staat bij Blokkering altijd Geen, ook als de PLC het vorige nummer nog doorgeeft.
Diagnose toont oorzaken en tellers. Parameters hebben een eigen tab en grenzen.
Een toegewezen apparaat kan via deze bediening niet naar hand. De PLC bewaakt
de uiteindelijke toestemming. Bij tanks staat elke instelling onder de fasenaam.
Een interlock verhindert starten. Bij een bedrijfsstoring blijft de fase in held
tot de oorzaak weg is en de operator Restart kiest. Teksten horen bij het nummer
van de PLC, ook bij het terugzoeken in de trend. De tanktrend toont niveau,
temperatuur, kwaliteit en de stappen van Vullen en Legen. De overige stappen
zijn beschikbaar in de trendtool.
