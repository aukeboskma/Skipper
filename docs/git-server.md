# De git-server

Een git-server in jullie eigen netwerk, op een eigen VM met de rol `git`. Er draait
[Forgejo](https://forgejo.org/) op: vrije software, met webpagina's zoals GitHub. Je hebt er twee dingen aan:

- **Een kopie van de configuratie na elke deploy.** Per deploy zie je wat er veranderde, door wie en wanneer.
- **Eigen repositories** die het netwerk van de fabriek niet uit gaan.

De VM is niet verplicht. Staat hij uit, dan werkt Skipper gewoon door.

## Toevoegen

Kies op de [beheerpagina](beheer-pagina.md) bij een Proxmox-server **Nieuwe VM** en dan de functie `git`. In de
terminal kan het ook:

```bash
sudo skipper-fleet create          # of zelf een kopie van het sjabloon, en dan:
sudo skipper-fleet add git-1 git 192.168.1.61
sudo skipper-fleet apply
```

Er kan er één zijn. Twee cores, 2 GB geheugen en 50 GB schijf is een ruim begin.

`git-1` haalt Forgejo zelf op, bij `code.forgejo.org`, en de sleutel om de handtekening te controleren bij
`keys.openpgp.org`. Klopt de handtekening niet, dan wordt er niets geïnstalleerd. Zonder internet loopt dat via
de [updateserver](updateserver.md); is die ouder dan de git-server, vernieuw hem dan eerst.

## Inloggen

Open `https://<adres van git-1>/`. De browser waarschuwt de eerste keer voor het certificaat, net als bij de
andere schermen van Skipper. De gebruiker is `beheerder`. Het beginwachtwoord staat op de beheerpagina onder
**Git-server**, of geef:

```bash
sudo skipper-fleet git show
```

Bij het inloggen kies je zelf een ander wachtwoord. Kwijt? `sudo skipper-fleet git password` geeft een nieuw
beginwachtwoord. Accounts voor collega's maak je in Forgejo, onder **Sitebeheer**. Zelf een account aanmaken kan
niet, en zonder inloggen is er niets te zien.

Het account `skipper` is van Skipper zelf. Daarmee komt de kopie erin.

## De kopie van de configuratie

Die staat in de repository `skipper/configuration`:

| Map | Wat |
|---|---|
| `templates` | Templates. De scripts staan als `.py` in een map met de naam van het template |
| `objects` | Objecten |
| `plcs` | PLC's en andere apparaten |
| `displays`, `symbols`, `faceplates`, ... | Wat operators zien: de vrijgegeven versie |
| `versions.json` | De versie van alles |

- Elke deploy is één commit, op naam van wie hem deed en met de opmerking die erbij stond. Ook alle deploys van
  vóór `git-1` komen erin.
- Een procesbeeld krijgt een commit als het wordt vrijgegeven. Skipper bewaart alleen wat nu vrijgegeven is, dus van
  vroeger staat er één versie van elk beeld in.
- De kopie komt binnen een minuut. Stond `git-1` uit, dan haalt hij het later in.
- Velden voor wachtwoorden worden weggelaten. Een wachtwoord dat iemand in de tekst van een script zet, komt er
  wel in; doe dat dus niet.
- Alleen de gewone omgeving gaat mee, geen [extra omgevingen](omgevingen.md).

**De database van Skipper blijft de baas.** Skipper leest nooit iets terug uit git. Wat je daar verandert, doet
niets en wordt bij de volgende deploy overschreven. Iets echt terugzetten doe je met de
[back-up van de configuratie](beheer-vm.md#7-back-up).

## Eigen repositories

Maak er een aan met het plusje rechtsboven. Git op je eigen pc moet het certificaat van Skipper kennen. Zet wat
`sudo skipper-fleet git show` onderaan toont in een bestand, bijvoorbeeld `skipper-ca.crt`, en geef één keer:

```bash
git config --global http.https://192.168.1.61/.sslCAInfo C:/Users/naam/skipper-ca.crt
```

Daarna werken `git clone`, `git pull` en `git push` met je gebruiker en wachtwoord van Forgejo. Alles gaat via
`https`, niet via SSH.

Een [omgeving](omgevingen.md) van Skipper kan zo'n repository [vergelijken en ophalen](repository.md). Gebruik daar het
adres met `https` en een token van Forgejo.

**Een kopie van een repository op GitHub:** kies bij het plusje **Nieuwe migratie** en zet *spiegel* aan. Daarvoor moet
`git-1` zelf bij GitHub kunnen; via de updateserver gaat dat niet.

## Back-up en terugzetten

Elke nacht gaat alles mee in de back-up op `manage-1`: repositories, gebruikers en instellingen. De laatste 7 blijven
bewaard. Forgejo staat daarvoor even stil, zo lang als het kopiëren duurt. Nu meteen, en de lijst bekijken:

```bash
sudo skipper-fleet git backup
sudo ls /var/lib/skipper-fleet/backups/git
```

De back-ups zijn even groot als de repositories. Zet je grote bestanden in git, geef `manage-1` dan meer schijf.

Terugzetten, ook op een nieuwe, lege `git-1` na `apply`:

```bash
sudo skipper-fleet git restore 2026-12-29_023000.tar
```

De wachtwoorden zijn daarna weer die van toen. Wat er stond, blijft op `git-1` bewaard in `/var/lib/forgejo.old`. Deploys van na de back-up komen er vanzelf weer in.

## Bijwerken

Een nieuwe versie van Forgejo komt mee met een nieuwe versie van Skipper, via **Bijwerken** op de beheerpagina.
Skipper gebruikt de versie met lange ondersteuning (nu 15, tot juli 2027). `skipper-fleet os-update` werkt alleen
Ubuntu bij.

## Als het niet werkt

| Wat je ziet | Kijk hier |
|---|---|
| `de kopie van de configuratie in git loopt niet` | De reden staat erachter. Meer op `git-1`: `journalctl -u skipper-git-copy -n 50` |
| De pagina opent niet | Staat er `https://` voor het adres? Op `git-1`: `journalctl -u forgejo -n 50` |
| `cannot download Forgejo` | Laat de firewall `code.forgejo.org` en `keys.openpgp.org` toe, voor `git-1` of voor de updateserver |
| `git` op je pc weigert het certificaat | Zie [Eigen repositories](#eigen-repositories) |
