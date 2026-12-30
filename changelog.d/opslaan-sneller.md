### Gewijzigd
- Een object opslaan in de ontwikkelomgeving gaat veel sneller bij een grote fabriek. Skipper controleert alleen nog wat door de wijziging geraakt kan worden, en vindt dezelfde fouten als eerst. Met 12.000 objecten en 444.000 tags ging opslaan van 2,6 naar 0,4 seconde, een template met 2.700 objecten van 3,5 naar 1,0 seconde en deployen van 2,9 naar 0,6 seconde.
- Grote imports worden in blokken weggeschreven: dezelfde fabriek in één keer opslaan ging van 7,3 naar 3,9 seconden.
