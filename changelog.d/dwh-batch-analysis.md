### Toegevoegd
- DWH: metingen over de volledige batchduur, datadekking per tag en `rpt.batch_summary` met berekeningsstatus en alarmaantallen.
- DWH: `rpt.compare_batches` vergelijkt twee uitvoeringen op dezelfde unit met een referentiebatch, inclusief datadekking en verschillen in gemiddelde, piek en verbruik.

### Opgelost
- DWH: overlappende fasen en stappen tellen niet meer dubbel mee in batchtotalen; hergebruikte batchnummers blijven aparte uitvoeringen.
- DWH: laat binnengekomen waarden corrigeren ook de volgende uren en batches waarin de waarde nog geldig is.
- DWH: verlopen of op de tijdvakgrens vervangen waarden veroorzaken geen onterechte minima of pieken meer.

### Gewijzigd
- Rapportcontract 1.3.0: `rpt.batch_tag` gebruikt volledige, afgesloten batches en krijgt aanvullende sleutel- en kwaliteitskolommen. Bestaande batches worden opnieuw uit bewaarde brondata berekend; tijdens inhalen zijn resultaten nog niet compleet. Zie `docs/dwh-batch-analysis.md` voor de migratie en beperkingen.
- DWH: na deze migratie start een oudere `skipper-dwh` niet meer op hetzelfde datawarehouse; zet bij terugdraaien ook de reservekopie van het datawarehouse terug.
