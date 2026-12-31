# The next demo plant (draft)

A larger demo plant that is still being made. Nothing installs it: the demo that people get is in
[`demo-plant`](../demo-plant/README.md) until this one is approved. The assignment, in Dutch, is in
[OPDRACHT.md](OPDRACHT.md).

Round 3 opens on the plant flow diagram. Click a block to open a process sheet or a node to open its transfer.
The fixed menu opens each section and its trends and alarm history. The intake sheet has two
independent feeds. Click a tank or its card on the P&ID to open the phase board. See [ONTWERP.md](ONTWERP.md).
All seven product tanks have seven phases. TA100200 and TA160200 have local filling steps.
TA200100 has local dispatch steps. The balance and cleaning tanks have their own service phases.
Each product tank has its own ice water valve, level transmitter and temperature transmitter.
On the first vessel, try PV100109, LT100110 and TT100111. Click a bubble or its value to open the instrument.
The card and the readings on the sheet use the tank's level and temperature. The transmitters start with
the same values but have separate PLC addresses. The built-in simulator can vary them independently.

| File | What |
|---|---|
| `model.py` | Makes `demo-plant.json` (templates, objects, PLCs, start values), and holds the texts of conditions and steps |
| `common.py`, `devices.py`, `settings.py` | Address helpers, control modules, tank settings and sample limits |
| `units.py`, `process.py` | Units, process readings, phase programs and settings |
| `inventory.py`, `transfers.py` | Equipment and the 16 routes with fixed PLC slots |
| `faceplates.py`, `device_plates.py`, `controls.py` | Unit, phase, route, sample and equipment controls |
| `drawing.py`, `overview.py`, `sheets.py` | Shared symbols, plant flow and six process sheets |
| `displays.py` | Makes `demo-displays.json` (displays, symbols, faceplates, layout, [text lists](../../../docs/text-lists.md)) |
| `check.py` | Checks all of it, without Skipper |

```bash
python3 -B model.py && python3 -B displays.py && python3 -B check.py
# From the repository root
cargo test -p skipper-runtime hmi_load
```

## Trying it

In an empty environment of the kind *simulation* (`/environments`):

1. *Development > Git* (`/repository`): address `https://github.com/aukeboskma/Skipper.git`, the branch, and the folder
   `deploy/examples/demo-plant-next`.
2. Compare, tick everything, tick *then deploy*, and pull.
3. Open `/hmi?layout=Demo`.

Or run `python3 -B check.py --bundle /tmp/demo.json` and import that file with the import button of `/ide`.

## Review in simulation

- On TA100100 choose Phases → Empty. Condition 4 (106) blocks starting until release. In Sample, click a result
  for manual entry. The example temperature of 6.4 °C exceeds the 6.0 °C limit. Try 5.0 °C. Only the displayed
  comparison changes. The example values and limits serve this fictional demonstration only.
- Try Fill on TA100100 or Empty on the released TA100200. Check Hold, Restart and the level.
  The built-in simulator uses step 1 and the shared state, step, command, IL and RF addresses.
- Try manual operation of a free pump or valve. Check the output against the delayed feedback.
  A shared alarm reports a device fault. Diagnostics lists the causes.
- In Parameters, use the buttons for Auto start, Invert and CIP program. Try a value outside the
  range of a numeric setting. The template supplies the server limits.
- On PL100001 choose Routes and request TA100100. Open PL100001_TA100100_Xfer to see the request,
  selection, queue position and target. Start the selected transfer and check the amount. The simulator
  selects routes independently. Destination arbitration and equipment feedback belong to round 4.
- On WW150100 choose Routes to see the available sources and destinations. On CI400100, set each
  circuit separately. Try the two seat controls of PV200101 in manual with the valve closed.
- The area running and held flags and the transfer running and held flags use calculated tags.
  They update from history every second. Area alarm counts and priorities are PLC values.

The initial blocks on Empty, Clean and Maintenance are snapshots. The built-in simulator honours summary bits
but does not recalculate conditions. It also generates generic analogue waves. The demo PLC in round 4 will
drive routes, switches, input modes, batch changes, QC mixing via Agit, release and invalidation on a new fill.
Until then an entry cannot release a batch and a level change cannot clear a block. No physical PLC is required.
