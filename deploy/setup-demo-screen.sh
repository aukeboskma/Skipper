#!/usr/bin/env bash
# Skipper laten draaien met een gesimuleerde PLC en een eerste gebruiker, zonder echte PLC.
# Draai eerst deploy/install-test-ubuntu.sh.
#
# Wat het doet (veilig om opnieuw te draaien):
#   1. Vraagt een wachtwoord voor de eerste gebruiker en schrijft /etc/skipper/runtime.toml:
#      configuratiedatabase, HTTPS op poort 8443 en die gebruiker als engineer.
#      Een runtime.toml die al een [config_db] heeft blijft ongemoeid.
#   2. Start de gesimuleerde PLC als service (skipper-demo-plc, alleen lokaal bereikbaar).
#   3. Zet de objecten uit het importbestand in Skipper en deployt ze.
#   4. Start skipper-runtime en controleert of het scherm antwoordt.
#
# Gebruik, vanuit de gekloonde repository:
#   sudo deploy/setup-demo-screen.sh <import.json> [gebruikersnaam]
#   sudo deploy/setup-demo-screen.sh --empty [gebruikersnaam]
#   sudo deploy/setup-demo-screen.sh --demo
#   sudo deploy/setup-demo-screen.sh --remove-demo
#
# Met --empty krijg je een lege Skipper: geen gesimuleerde PLC en geen objecten (stap 2 en 3
# vervallen). Bedoeld voor een test met een echte PLC, zie docs/test-s7-300.md.
#
# Met --demo krijg je de demofabriek van deploy/examples/demo-plant, zonder vragen: twee
# gesimuleerde PLC's, de beelden, en een account per rol met de naam als wachtwoord. Opnieuw
# draaien laat de objecten en beelden staan zoals je ze hebt gemaakt. deploy/demo.sh doet dit.
# Met --remove-demo gaat de demofabriek weer weg; je eigen objecten en beelden blijven.
#
# <import.json> komt van `skipper step7 --units` (zie docs/plc-units.md). Het PLC-adres
# in dat bestand moet 127.0.0.1:10103 zijn. De gebruikersnaam is standaard wie sudo aanroept.

set -euo pipefail

say() { printf '\n\033[1m== %s\033[0m\n' "$*"; }
die() { echo "FOUT: $*" >&2; exit 1; }

case "${1:-}" in
    ""|-h|--help) sed -n '2,30p' "$0"; exit 0 ;;
esac
[[ $EUID -eq 0 ]] || die "draai dit met sudo"
EMPTY=0
DEMO=0
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ "$1" == "--empty" ]]; then
    EMPTY=1
elif [[ "$1" == "--demo" ]]; then
    DEMO=1
    JSON="$REPO/deploy/examples/demo-plant/demo-plant.json"
elif [[ "$1" == "--remove-demo" ]]; then
    set -a; . /etc/skipper/skipper.env; set +a
    RUST_LOG=warn skipper-runtime --remove-demo "$REPO"/deploy/examples/demo-plant{,-old}/demo-plant.json
    for u in skipper-demo-plc skipper-demo-plc2; do systemctl disable -q --now "$u" 2>/dev/null || true; done
    rm -f /etc/skipper/demo-plant-ready
    echo "De demofabriek is weg. Ververs de pagina in de browser."
    exit 0
else
    JSON="$(realpath "$1")"
    [[ -f "$JSON" ]] || die "bestand $1 bestaat niet"
fi
LOGIN="${2:-${SUDO_USER:-admin}}"
[[ "$LOGIN" =~ ^[A-Za-z0-9._-]+$ ]] || die "gebruikersnaam mag alleen letters, cijfers, punt, - en _ bevatten"
USER_NAME="${SUDO_USER:-root}"
USER_HOME="$(getent passwd "$USER_NAME" | cut -d: -f6)"
ENV=/etc/skipper/skipper.env
CONF=/etc/skipper/runtime.toml
READY=/etc/skipper/demo-plant-ready # the objects of the demo plant are in
NODE=demo
[[ $EMPTY -eq 0 ]] || NODE="test"
[[ -f "$ENV" && -x /usr/local/bin/skipper-runtime ]] || die "draai eerst: sudo deploy/install-test-ubuntu.sh"
[[ $EMPTY -eq 1 ]] || grep -q '"127.0.0.1:10103"' "$JSON" \
    || die "het PLC-adres in $1 is niet 127.0.0.1:10103; dan zou Skipper een echte PLC benaderen"

say "1. Configuratie en eerste gebruiker"
if grep -q '^\[config_db\]' "$CONF" 2>/dev/null; then
    NODE="$(sed -n '/^\[config_db\]/,/^\[[^c]/s/^node *= *"\(.*\)".*/\1/p' "$CONF" | head -1)"
    [[ -n "$NODE" ]] || die "geen node gevonden onder [config_db] in $CONF"
    echo "$CONF is al ingericht (node $NODE) en blijft zoals hij is."
else
    USERS=""
    if [[ $DEMO -eq 0 ]]; then
    echo "Kies een wachtwoord voor '$LOGIN' in het Skipper-scherm (minstens 8 tekens, je ziet niets tijdens het typen)."
    while true; do
        read -rsp "Wachtwoord: " PW; echo
        [[ ${#PW} -ge 8 ]] || { echo "Te kort."; continue; }
        read -rsp "Nog een keer: " PW2; echo
        [[ "$PW" == "$PW2" ]] && break
        echo "Niet gelijk, probeer opnieuw."
    done
    HASH="$(skipper-runtime --hash-password="$PW")"
    unset PW PW2
    USERS="
[[api.user]]
name = \"$LOGIN\"
password_hash = \"$HASH\"
role = \"engineer\"
language = \"nl\""
    fi
    # De adressen van deze machine, zodat het zelfgemaakte certificaat erbij past.
    NAMES="$(hostname -I | tr ' ' '\n' | grep -E '^[0-9.]+$' | sed 's/.*/"&"/' | paste -sd, || true)"
    [[ ! -f "$CONF" ]] || cp -p "$CONF" "$CONF.voor-demo"
    install -m 640 -g skipper /dev/null "$CONF"
    cat > "$CONF" <<CONFEOF
# Gemaakt door setup-demo-screen.sh. Alle opties: deploy/runtime.example.toml.
[historian]
conn = "host=127.0.0.1 user=skipper password=\${SKIPPER_DB_PASSWORD} dbname=skipper_history"

[storage]
spool_dir = "/var/lib/skipper/spool"

[audit]
conn = "host=127.0.0.1 user=skipper password=\${SKIPPER_DB_PASSWORD} dbname=skipper_audit"

[config_db]
conn = "host=127.0.0.1 user=skipper password=\${SKIPPER_DB_PASSWORD} dbname=skipper_config"
node = "$NODE"

[api]
bind = "0.0.0.0:8443"
tls = true
tls_names = [$NAMES]
$USERS
CONFEOF
fi

if [[ $DEMO -eq 1 ]]; then
    # Everybody can guess the demo passwords, so never next to a real PLC.
    (set -a; . "$ENV"; set +a; skipper export) | python3 -c '
import json, sys
sys.exit(any(not d["address"].startswith("127.0.0.1:") for d in json.load(sys.stdin)["devices"]))' \
        || die "in deze Skipper staat een PLC die niet gesimuleerd is; er is niets toegevoegd"
fi

if [[ $EMPTY -eq 0 ]]; then
say "2. Gesimuleerde PLC"
CARGO="$USER_HOME/.cargo/bin/cargo"
[[ -x "$CARGO" ]] || CARGO="$(sudo -u "$USER_NAME" bash -lc 'command -v cargo')"
sudo -u "$USER_NAME" bash -c "cd '$REPO' && '$CARGO' build --release -p skipper-runtime --example units_demo_plc"
systemctl stop skipper-demo-plc 2>/dev/null || true
install -m 755 "$REPO/target/release/examples/units_demo_plc" /usr/local/bin/skipper-demo-plc
install -m 640 -g skipper "$JSON" /etc/skipper/demo-plc.json
install -m 644 "$REPO/deploy/skipper-demo-plc.service" /etc/systemd/system/
if [[ $DEMO -eq 1 ]]; then
    # Both PLCs in one program, because they share the process. It reads the steps from the displays.
    install -m 640 -g skipper "${JSON%/*}/demo-displays.json" /etc/skipper/
    sed -i 's/ 127.0.0.1:10103$/ 127.0.0.1:10103 127.0.0.1:10104/' /etc/systemd/system/skipper-demo-plc.service
    systemctl disable -q --now skipper-demo-plc2 2>/dev/null || true
    rm -f /etc/systemd/system/skipper-demo-plc2.service
fi
systemctl daemon-reload
systemctl enable -q skipper-demo-plc
systemctl restart skipper-demo-plc

say "3. Objecten importeren en deployen"
if [[ $DEMO -eq 1 && -f "$READY" && "$(cat "$READY")" != 2 ]]; then
(
    echo "De eerste demofabriek maakt plaats voor de nieuwe."
    set -a; . "$ENV"; set +a
    RUST_LOG=warn skipper-runtime --keep-demo-users --remove-demo "$REPO/deploy/examples/demo-plant-old/demo-plant.json"
)
    rm "$READY"
fi
if [[ $DEMO -eq 1 && -f "$READY" ]]; then
    echo "De demofabriek staat er al en blijft zoals hij is."
else
(
    set -a; . "$ENV"; set +a
    export SKIPPER_USER="$LOGIN"
    skipper import "$JSON" --comment "Demo-PLC"
    skipper deploy --node "$NODE" --comment "Demo-PLC"
)
[[ $DEMO -eq 0 ]] || echo 2 > "$READY"
fi
if [[ $DEMO -eq 1 ]]; then
(
    set -a; . "$ENV"; set +a
    export RUST_LOG=warn
    skipper-runtime --load-displays "$REPO/deploy/examples/demo-plant/demo-displays.json"
    skipper-runtime --add-demo-users
)
fi
fi

say "4. Skipper starten"
systemctl enable -q skipper-runtime
systemctl restart skipper-runtime
for _ in $(seq 30); do
    curl -fsk --noproxy '*' -o /dev/null https://127.0.0.1:8443/login && break
    sleep 1
done
curl -fsk --noproxy '*' -o /dev/null https://127.0.0.1:8443/login \
    || die "het scherm antwoordt niet op poort 8443; kijk met: journalctl -u skipper-runtime -n 50"

say "Klaar"
WHO="gebruiker: $LOGIN" PAGE=""
[[ $DEMO -eq 0 ]] || WHO="log in als engineer, wachtwoord engineer" PAGE="hmi"
echo "Open in de browser op je eigen computer ($WHO):"
hostname -I | tr ' ' '\n' | grep -E '^[0-9.]+$' | sed "s|.*|  https://&:8443/$PAGE|" || true
echo "De browser waarschuwt de eerste keer voor het zelfgemaakte certificaat; dat klopt."
if [[ $DEMO -eq 1 ]]; then
    cat <<'DEMOEOF'

Andere accounts: kijker, operator, ontvangst, onderhoud, teamleider. Het wachtwoord is steeds de naam.
Iedereen kan die raden: zet deze machine niet open naar internet en sluit er geen echte PLC op aan.
Wat je kunt proberen: https://github.com/aukeboskma/Skipper/blob/main/docs/help/nl/demo-plant.md
DEMOEOF
fi
