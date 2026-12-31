# The demo plant

A made-up dairy on two simulated PLCs. New installations get it (`docs/beheer-vm.md`), and it can be
[taken out again](../../../docs/help/en/demo-plant.md#removing-the-demo). The assignment, in Dutch, is in
[OPDRACHT.md](OPDRACHT.md). The one before it is in [`demo-plant-old`](../demo-plant-old/README.md).

It opens on the plant flow diagram. Click a block to open a process sheet or a node to open its transfer.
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
   `deploy/examples/demo-plant`.
2. Compare, tick everything, tick *then deploy*, and pull.
3. Open `/hmi?layout=Demo`.

Or run `python3 -B check.py --bundle /tmp/demo.json` and import that file with the import button of `/ide`.

## Run the demo PLC

From the repository root, with both generated JSON files in the same directory, run

```sh
cargo run -p skipper-runtime --example units_demo_plc -- deploy/examples/demo-plant/demo-plant.json 0.0.0.0:10103 0.0.0.0:10104
```

Connect PLC1 to `127.0.0.1:10103` and PLC2 to `127.0.0.1:10104`. Both listeners share one process image.
For a local-only demo use `127.0.0.1` for both bind addresses. A single address still works for the original demo.
The PLC reads initial values from the plant file and step numbers from the companion display file.

## Review in simulation

- Watch the two bays on the overview. Open a transfer to see its queue position and amount.
  A selected route reserves the endpoints until completion, including during Hold.
- On a tank, check the sample during QC. A manual entry takes priority over the automatic result.
  Release is required before emptying. A new fill invalidates the previous result.
- During production, lower the measured holding temperature in manual mode. Check the diversion valve
  and the flow to storage. Return the measurement to automatic to resume.
- On CI400100, watch the two targets and the return temperatures. A third request waits for a free circuit.
- Hold a phase and use Restart to resume the same step. Stop requires Reset before automatic operation
  can resume. A simulated equipment fault clears on reset or after 90 seconds.

Run `cargo test -p skipper-runtime --example units_demo_plc` to exercise the in-memory simulation.
