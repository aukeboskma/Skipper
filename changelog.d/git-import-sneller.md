### Gewijzigd
- Omgeving en git-repository (`/repository`): vergelijken en ophalen gebruiken nu meer cores. Bestanden worden met
  meerdere tegelijk gelezen, beelden met meerdere tegelijk opgeslagen (eerst de symbolen), en de repository wordt bij
  het ophalen nog maar één keer gelezen. Is er geen enkel object anders, dan slaat Skipper de controle van de hele
  fabriek over.
