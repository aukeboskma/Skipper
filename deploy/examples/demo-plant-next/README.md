# The next demo plant (draft)

A larger demo plant that is still being made. Nothing installs it: the demo that people get is in
[`demo-plant`](../demo-plant/README.md) until this one is approved. The assignment, in Dutch, is in
[OPDRACHT.md](OPDRACHT.md).

What is here now is a starting point that works: one tank with two phases, their interlocks and running faults, a
tab with settings per phase, and the display it stands on.

| File | What |
|---|---|
| `model.py` | Makes `demo-plant.json` (templates, objects, PLCs) and `start-values.json` |
| `displays.py` | Makes `demo-displays.json` (displays, symbols, faceplates, layout, step texts) |
| `check.py` | Checks all of it, without Skipper |

```bash
python3 -B model.py && python3 -B displays.py && python3 -B check.py
cargo test -p skipper-runtime hmi_load
```

## Trying it

In an empty environment of the kind *simulation* (`/environments`):

1. *Development > Git* (`/repository`): address `https://github.com/aukeboskma/Skipper.git`, the branch, and the folder
   `deploy/examples/demo-plant-next`.
2. Compare, tick everything, tick *then deploy*, and pull.
3. Open `/hmi?layout=Demo`.

Step texts do not come along that way. To get them too, run `python3 -B check.py --bundle /tmp/demo.json` and import that
file with the import button of `/ide`.

The simulation moves valves, motors, phases and the level of a tank after a command. It knows no interlocks between
devices, and settings start at 0; `start-values.json` is for the PLC program of the demo, which comes last.
