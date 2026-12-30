#!/usr/bin/env bash
# Skipper met de demofabriek op een lege Ubuntu 24.04, met één opdracht. Zie docs/help/nl/demo-plant.md.
#
#   curl -fsSL https://raw.githubusercontent.com/aukeboskma/Skipper/main/deploy/demo.sh | sudo bash
#
# Het haalt Skipper op in ~/Skipper, installeert en bouwt alles op deze ene machine, en start twee
# gesimuleerde PLC's met de beelden en een account per rol. Er is geen PLC nodig en het stelt geen
# vragen. Gaat er iets mis, geef dan dezelfde opdracht nog een keer. Zo werk je de demo ook bij.
#
# Vanuit een gekloonde repository kan het ook: sudo deploy/demo.sh. Dan blijft die zoals hij is.
set -euo pipefail

die() { echo "FOUT: $*" >&2; exit 1; }

# In a function, so that bash has read all of it before anything starts.
main() {
    local url=https://github.com/aukeboskma/Skipper.git
    local conf=/etc/skipper/runtime.toml here="${BASH_SOURCE[0]:-}" user home repo began=$SECONDS
    [[ $EUID -eq 0 ]] || die "draai dit met sudo"
    [[ -d /run/systemd/system ]] || die "dit werkt alleen op een Ubuntu met systemd, zoals een VM"
    [[ "$(. /etc/os-release; echo "${ID:-}")" == ubuntu ]] || die "dit is geen Ubuntu"
    # Only an empty machine, or one that has this demo.
    if [[ -f /etc/skipper/node.json || -d /etc/ferrum ]] ||
        { grep -qs '^\[config_db\]' "$conf" && ! grep -q '^node = "demo"' "$conf"; }; then
        die "op deze machine draait al een andere Skipper; neem een lege VM voor de demo"
    fi
    (($(df --output=avail -m / | tail -1) > 15000)) || [[ -d /etc/skipper ]] || die "er is minstens 15 GB vrije schijfruimte nodig"
    user="${SUDO_USER:-root}"
    home="$(getent passwd "$user" | cut -d: -f6)"

    if [[ -n $here && -f "$(dirname "$here")/../Cargo.toml" ]]; then
        repo="$(cd "$(dirname "$here")/.." && pwd)"
    else
        repo="$home/Skipper"
        if ! command -v git >/dev/null; then
            until apt-get -q -y update && apt-get -q -y -o DPkg::Lock::Timeout=600 install git; do
                ((SECONDS - began < 900)) || die "git installeren lukt niet; heeft deze machine internet?"
                sleep 10
            done
        fi
        if [[ -d $repo/.git ]]; then
            sudo -Hu "$user" git -C "$repo" pull -q --ff-only || die "$repo bijwerken lukt niet; kijk met: git -C $repo status"
        else
            sudo -Hu "$user" git clone -q "$url" "$repo" || die "Skipper ophalen van GitHub lukt niet"
        fi
    fi
    echo "Skipper bouwen duurt de eerste keer een tijd. Je hoeft niets te doen."
    SKIPPER_DEMO=1 "$repo/deploy/install-test-ubuntu.sh"
    "$repo/deploy/setup-demo-screen.sh" --demo
}

# Nothing may read the rest of this script when it comes from a pipe.
main "$@" </dev/null
