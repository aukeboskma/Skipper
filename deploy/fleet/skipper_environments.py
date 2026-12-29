"""Which VM belongs to which environment, for the management page and `skipper-fleet list`.

The first environment is spread over the VMs; an extra one runs whole on one server, the
engineering server or else a screen server, with databases of its own on the same database
servers. Every environment names the VMs it uses, so another division only changes `of`."""

SCREENS, DATABASES = ("hmi", "ide"), ("conf", "hist", "db")
RUNS = ("plc", "script", "dwh", "mqtt", "plc-sim")
SHARED = ("witness", "git")  # belong to none


def of(vms, told):
    """`vms`: name, role, address. `told`: per VM what `skipper-node status` says of environments."""

    def names(*roles):
        return [v["name"] for v in vms if v["role"] in roles]

    def screen(vm, port=8443):
        return {"vm": vm["name"], "url": f"https://{vm['address']}:{port}/"}

    if not names(*SCREENS, *RUNS):
        return None
    known = [told[n]["main"] for n in names("ide") + names("hmi") if (told.get(n) or {}).get("main", {}).get("name")]
    main = known[0] if known else {}
    out = [{"id": "main", "name": main.get("name"), "kind": main.get("kind"), "state": None,
            "screens": [screen(v) for v in vms if v["role"] in SCREENS], "runs": names(*RUNS), "databases": names(*DATABASES)}]  # fmt: skip
    for v in vms:
        for e in (told.get(v["name"]) or {}).get("extra", []):
            state = "ok" if e["runs"] else "problem" if e["enabled"] else "stopped"
            out.append({"id": e["id"], "name": e["name"], "kind": e["kind"], "state": state,
                        "screens": [screen(v, e["port"])], "runs": [v["name"]], "databases": names(*DATABASES)})  # fmt: skip
    return {"list": out, "shared": names(*SHARED), "unknown": [n for n in names(*SCREENS) if told.get(n) is None]}


def text(found):
    """For the terminal."""
    if not found or len(found["list"]) < 2:
        return ""
    lines = ["", "Omgevingen:"]
    for e in found["list"]:
        lines.append(f"  {e['name'] or 'eerste omgeving'}: {', '.join(dict.fromkeys([s['vm'] for s in e['screens']] + e['runs']))}"
                     + ("" if e["id"] == "main" else f"  {e['screens'][0]['url']}") + (" (uit)" if e["state"] == "stopped" else " (antwoordt niet)" if e["state"] == "problem" else ""))  # fmt: skip
    return "\n".join(lines)
