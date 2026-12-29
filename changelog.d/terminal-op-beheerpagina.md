### Toegevoegd
- Beheerpagina: knop **Terminal** per VM. Een opdrachtregel in de browser, zonder SSH-sleutels op je eigen pc.
  Uit te zetten met `/etc/skipper-fleet/no-terminal`. In de terminal: `skipper-fleet ssh <naam>`.
- Beheerpagina: link **Omgevingen** naar de omgevingen van Skipper.
- De beheer-VM kent de andere VM's bij hun naam en vertrouwt het certificaat van hun schermen.

### Gewijzigd
- `skipper-fleet apply` geeft de databaserol het recht om databases te maken. Een nieuwe omgeving vraagt daardoor
  geen opdrachten meer op de databaseservers.

### Opgelost
- Een omgeving kopiëren mislukte zodra iemand referentiebatches had geopend (`batch_reference`).
