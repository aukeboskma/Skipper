# DEXPI importeren in de webinterface

Open **Engineering → Ontwikkelomgeving** (`/ide`) en kies **DEXPI importeren**.
Dezelfde knop staat in de objecteditor (`/eng`). Hiervoor zijn engineer-rechten en
een configuratiedatabase nodig.

1. Kies een DEXPI 2.0 XML-bestand van maximaal 32 MB. Proteus XML/DEXPI 1.x wordt
   niet ondersteund; de importer geeft daarvoor een foutmelding.
2. Kies eventueel een bestaand mappingbestand (TOML of JSON, maximaal 256 KB).
   Zonder bestand worden alleen suggesties voor bestaande templates gedaan.
3. Klik **Inlezen / voorbeeld vernieuwen**. Kies per gevonden klasse de juiste
   template, of **Overslaan**. Templates moeten al in Skipper bestaan.
4. Vernieuw het voorbeeld na een wijziging. Controleer de nieuwe objecten,
   bovenliggende objecten, ontbrekende templates en overgeslagen tags.
5. Klik **Toevoegen aan editor**. Alle voorgestelde nieuwe objecten komen bij de
   openstaande wijzigingen; de tabel toont bij grote bestanden de eerste 200.
6. Vul device, PLC-adressen en templateparameters in de objecteditor aan.
   Controleer en bewaar daarna via de normale engineeringprocedure. Uitrollen
   blijft een afzonderlijke handeling.

De import bewaart het DEXPI-ID volgens de mapping. Bestaande objecten en objecten
die al bij de openstaande wijzigingen staan worden bij het toevoegen overgeslagen.
Dubbele namen worden gerapporteerd; de eerste gevonden definitie blijft behouden.
Onbekende templates moeten eerst worden aangemaakt of uit de mapping verwijderd.
Het sluitknopje annuleert het toevoegen. Een voorbeeld bekijken wijzigt de
configuratiedatabase niet.

Eventuele hiërarchieregels uit het mappingbestand blijven behouden. Zonder
mappingbestand wordt de voorbeeldhiërarchie alleen voorgesteld als de benodigde
templates bestaan. Controleer altijd of deze indeling bij je installatie past.

Dit importeert procesobjecten. Het tekent geen SCADA-procesbeelden en importeert
geen leidingtopologie of PLC-adressen.

## API

`POST /api/eng/import/dexpi` accepteert `xml` en optioneel `mapping` (JSON-object)
of `mapping_text` (TOML/JSON-tekst), nooit beide. Het antwoord bevat de gevonden
klassen, beschikbare templates, mapping, objectvoorstellen en waarschuwingen.
Alleen een engineer met configuratiedatabase kan deze route gebruiken.
XML-verwerking draait buiten de async runtime en maximaal één parser tegelijk.
De normale engineeringroutes verzorgen validatie, rechten, checkout, audit,
opslag en de afzonderlijke uitrol; deze route schrijft niets.
