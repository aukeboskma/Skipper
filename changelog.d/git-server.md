### Toegevoegd
- Een eigen git-server in het netwerk van de fabriek: de rol `git` in `skipper-fleet` zet op een eigen VM (`git-1`)
  Forgejo neer, met versleutelde verbinding, back-up elke nacht en terugzetten met `skipper-fleet git restore`.
- Na elke deploy en elk vrijgegeven procesbeeld komt daar vanzelf een kopie van templates, objecten, PLC's,
  schermen en scripts in, met wie het deed en wanneer. Eerdere deploys komen er ook in. Zie `docs/git-server.md`.
- Beheerpagina: link naar de git-server en het beginwachtwoord. De updateserver geeft ook Forgejo door.
