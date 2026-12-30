### Toegevoegd
- Schermvariabelen: een klik (actie `set`) of een beeldscript (`screen.Menu := 2`) zet een waarde
  die alleen in dat browservenster bestaat; voorwaarden, formules en animaties lezen hem als
  `screen.<naam>`. Zo toont een header een submenu zonder een tag of een kopie per keuze
  ([docs/screen-variables.md](docs/screen-variables.md)).

### Opgelost
- Een symbool met voorwaarden, formules of animaties per vorm (zoals een geïmporteerd AVEVA-beeld)
  tekende zich niet opnieuw als alleen een waarde veranderde; nu wel.
