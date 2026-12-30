### Gewijzigd
- Ontwikkelomgeving: na de eerste keer laden haalt de pagina alleen op wat er veranderd is. Uitchecken, inchecken, opslaan en een object openen laden niet meer telkens de hele fabriek. **Vernieuwen** haalt wel alles opnieuw op.
- De server stuurt pagina's en gegevens gecomprimeerd (gzip). Het model van een fabriek met 12.000 objecten gaat van 24 MB naar 1,5 MB.
- Opslaan is sneller: objecten waarvan de template niet veranderde, worden niet meer vergeleken.
