### Toegevoegd
- De demofabriek met één opdracht: `deploy/demo.sh` zet alles op een lege Ubuntu 24.04, zonder vragen. `skipper-vm.sh` met `demo` erachter maakt op Proxmox ook de VM.
- `setup-demo-screen.sh --demo`: twee gesimuleerde PLC's, de beelden en een account per rol op één machine.

### Opgelost
- `install-test-ubuntu.sh` stopte op een nieuwe VM die net zijn eigen updates ophaalde; nu wacht het.
