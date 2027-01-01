### Gewijzigd
- Een update van Skipper slaat een VM over die niet bereikbaar is, in plaats van daar te stoppen, en zegt
  welke achterloopt. Staat een database uit, dan begint de update niet. Staat de reserve van een paar uit, dan
  blijft de actieve server op de oude versie, tenzij je `skipper-fleet update --no-standby` geeft.
- **Demofabriek toevoegen** werkt ook als een PLC-server uit staat.
