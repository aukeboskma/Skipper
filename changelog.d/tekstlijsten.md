### Toegevoegd
- Tekstlijsten (`/texts`): wat een nummer uit de PLC betekent, per taal, met import en export van CSV en JSON. Een attribuut
  verwijst ernaar met `text_list`; elk scherm toont dan de tekst.
- Interlocks en running faults via hun nummer: `IL1_Text` en `RF1_Text` geven het nummer van de tekst, 0 is niet in gebruik.
- Een object kan een eigen tekstlijst krijgen, voor dezelfde fase met andere stapnummers en teksten.
- De trend toont de tekst bij elk gelogd nummer met een tekstlijst, en de tekst van een interlock als omschrijving.
- Tekstlijsten komen mee uit een git-repository en bij de import in `/ide`.
- `sim_start`: beginwaarde van een attribuut in de gesimuleerde PLC.

### Gewijzigd
- Stapteksten en teksten van voorwaarden staan in het geheugen van elke server en van het scherm. Een scherm vraagt ze in één
  keer op, en daarna alleen of er iets gewijzigd is. Een gewijzigde tekst is binnen enkele seconden op elk scherm te zien.
