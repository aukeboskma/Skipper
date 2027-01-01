# De demofabriek

Een kleine verzonnen zuivelfabriek om Skipper mee uit te proberen. Hij draait op twee gesimuleerde
PLC's, dus niets wat je daar doet komt bij een echte machine.

![Overzicht van de demofabriek](../../images/demo-overview.png)

## Wat zit erin

| Deel | Wat je ziet |
|---|---|
| Ontvangst | twee losplaatsen, die elk naar elke tank kunnen, en drie tanks met rauwe melk |
| Pasteur | `WW150100`: verhitten, een houderbuis, koelen, en terug naar de voorloopbak als het te koud is |
| Scheiden | een separator met een roomtank |
| Opslag en aflevering | drie tanks met gepasteuriseerde melk en een afleverplaats |
| Reiniging | een CIP-station met twee circuits |
| Hulpstoffen | ijswater, stoom en perslucht |

De fabriek draait vanzelf rond: lossen, vullen, roeren, koelen, een kwaliteitscontrole, pasteuriseren,
opslaan, afleveren en reinigen. Elke tank heeft fases met voorwaarden, storingen en instellingen.

## Openen

Open *Procesbeelden* (`/hmi`). Een nieuwe Skipper begint met het stroomschema. Klik op een unit
voor de P&ID of op een knooppunt voor de route. Met het menu bovenaan ga je naar elk deel, en van daar
naar *Trends en alarmen*.

Zie je je eigen beelden? Open dan `/hmi?layout=Demo&d=Demo%20flow`.

![P&ID van de pasteur](../../images/demo-pasteuriser.png)

## Inloggen

Voor elke rol is er een account. Het wachtwoord is hetzelfde als de naam.

| Naam | Rol | Probeer dit |
|---|---|---|
| `kijker` | kijker | rondkijken; geen enkele knop werkt |
| `operator` | operator | kleppen, fases en routes bedienen; instellingen op *Parameters* zie je alleen |
| `ontvangst` | Operator ontvangst (eigen rol) | de ontvangst bedienen en daar alarmen accepteren; de rest alleen bekijken |
| `onderhoud` | onderhoud | een storing resetten, de alarmen van een klep onderdrukken |
| `teamleider` | teamleider | een instelling wijzigen, of een wijzigingsset maken onder *Recepten* |
| `engineer` | engineer | alles |

> Iedereen kan deze wachtwoorden raden. Verwijder de accounts op *Gebruikers* (`/users`) voordat je een
> echte PLC aansluit. Is die er al, dan worden ze niet toegevoegd.

## Probeer dit eens

Log in als `operator` of `engineer`.

1. **Bedien een klep.** Open de P&ID van de ontvangst en klik op een klep, zoals `PV100101`. Zet
   hem op het tabblad *Bediening* eerst op **Hand** en stuur hem daarna open of dicht. Zet hem na afloop
   terug op **Automaat**.
2. **Laat de melk omkeren.** Klik in de P&ID van de pasteur op de meting `TT150160`, kies **Hand** en vul
   65 °C in. De klep `PV150190` stuurt de melk terug naar de voorloopbak en er komt een alarm. Zet de meting
   daarna terug op **Automaat**.
3. **Pauzeer het vullen van een tank.** Klik op een tank, open *Fasen* en kies **Hold** bij de fase die
   loopt. De losplaats wacht mee. Met **Restart** gaat hij verder.
4. **Vul een monster in.** Staat een tank op *Kwaliteitscontrole*, vul dan op *Monster* zelf een uitslag in.
   Buiten de grenzen wordt de tank afgekeurd en mag hij niet leeg. Doe je niets, dan vult de demo zelf iets in.
5. **Bekijk de stappen.** Klik op de **i** bij een tank of andere unit. Je ziet alle stappen per fase, en welke nu loopt, met de
   kleppen en motoren die per stap aan zijn.
6. **Zoek een storing.** Elke 15 minuten valt er een apparaat uit. De fase gaat op *Held* en laat zien
   waarom. De storing verdwijnt na anderhalve minuut, of als je hem reset in de faceplate.
7. **Bekijk een batch.** Open *Batches* (`/batches`) voor de stappen, trends en alarmen, ook als pdf.

![Batch van de pasteur](../../images/demo-batch.png)

Meer over deze schermen: [Procesbeelden en bedienen](displays.md) · [Alarmen](alarms.md) ·
[Batches](batches.md).

## Zelf proberen met één opdracht

Alles komt op één machine: de databases, Skipper en de twee gesimuleerde PLC's. Dit is om uit te
proberen, niet voor productie.

**Met Proxmox** (versie 8 of nieuwer, met internet). Klik links op je server, kies **Shell** en plak:

```bash
bash -c "$(curl -fsSL https://raw.githubusercontent.com/aukeboskma/Skipper/main/deploy/proxmox/skipper-vm.sh)" skipper-vm demo
```

Het script vraagt een vrij adres in je netwerk, een gebruikersnaam en een wachtwoord voor de VM. Het laat
zien wat het gaat maken en begint pas als je `ja` typt. Daarna maakt het de VM `demo-1` met Ubuntu, 4 cores,
8 GB geheugen en 40 GB schijf. Je andere VM's blijven zoals ze zijn.

**Zonder Proxmox**: maak zelf een lege VM met Ubuntu Server 24.04, met dezelfde grootte. Log in en geef:

```bash
curl -fsSL https://raw.githubusercontent.com/aukeboskma/Skipper/main/deploy/demo.sh | sudo bash
```

Skipper wordt op de machine zelf gebouwd, dus het duurt een tijd. Aan het eind staat het webadres er:
`https://<adres van de VM>:8443/hmi`. De browser waarschuwt voor het zelfgemaakte certificaat; kies
*Geavanceerd* en ga door. Log in met `engineer` / `engineer`, of met een ander account van hierboven.

- Ging er iets mis, geef dan op de VM de opdracht van *Zonder Proxmox* nog een keer. Zo werk je de demo
  later ook bij. Wat je in de demofabriek hebt veranderd, blijft staan.
- Zet deze VM niet open naar internet en sluit er geen echte PLC op aan.
- De pagina *Systeem* blijft leeg: de bewaking van de servers zit niet in deze kleine opstelling.
- Klaar? Verwijder de VM in Proxmox.

## In een installatie met meer servers

Dit doet wie de servers beheert, op de beheer-VM.

- **Nieuwe installatie:** de demofabriek komt vanzelf mee als er een VM met de rol `plc-sim` is en
  Skipper nog leeg is. Laat `plc-sim` weg om met een lege Skipper te beginnen.
- **Bestaande installatie:** [werk Skipper eerst bij](../../beheer-vm.md#6-onderhoud) en geef daarna:

  ```bash
  sudo skipper-fleet demo
  ```

  Alleen wat er nog niet is, komt erbij. Wat je zelf hebt gemaakt of aangepast, blijft zoals het is. De
  VM `plc-sim` is nodig, en de opdracht stopt zonder iets te doen als er wijzigingen klaarstaan die nog
  niet gedeployd zijn. Staat de eerste demofabriek er nog in, met zes tanks, dan wordt die vervangen. Doe
  dit na een update meteen: de gesimuleerde PLC's horen dan al bij de nieuwe fabriek.

## De demo weer verwijderen

- **Beheerpagina:** kies bij *Onderhoud* voor **Demofabriek verwijderen**.
- **Op de beheer-VM:** `sudo skipper-fleet demo --remove`
- **Alles op één machine:** in de map van Skipper `sudo deploy/setup-demo-screen.sh --remove-demo`

De objecten, templates, beelden en teksten van de demo gaan weg, en ook de accounts waarvan het wachtwoord
nog de naam is. Dit blijft staan:

- je eigen objecten en beelden, en wat die van de demo gebruiken. Stond een eigen object in een gebied van
  de demo, dan komt het bovenaan te staan;
- een demobeeld dat je zelf hebt veranderd;
- de historie, de alarmen en de batches van de demo;
- het account `engineer`, als er geen andere engineer is. Geef het dan een nieuw wachtwoord.

Staan er wijzigingen klaar die nog niet gedeployd zijn, dan stopt het zonder iets te doen. De objecten en
beelden van de demo kun je later opnieuw toevoegen.

Meer: [Servers en updates](../../beheer-vm.md#3-inrichten) ·
[Hoe de demofabriek is gemaakt, en hem op één machine draaien](../../../deploy/examples/demo-plant/README.md)
(Engels).
