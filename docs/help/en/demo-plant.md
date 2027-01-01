# The demo plant

A small made-up dairy plant to try Skipper with. It runs on two simulated PLCs, so nothing you do there
reaches a real machine.

![Overview of the demo plant](../../images/demo-overview.png)

## What is in it

| Part | What you see |
|---|---|
| Intake | two unloading bays, each to any tank, and three tanks of raw milk |
| Pasteuriser | `WW150100`: heating, a holding tube, cooling, and back to the balance tank when it is too cold |
| Separation | a separator with a cream tank |
| Storage and dispatch | three tanks of pasteurised milk and a dispatch bay |
| Cleaning | a CIP station with two circuits |
| Utilities | ice water, steam and compressed air |

The plant runs by itself: unloading, filling, stirring, cooling, a quality check, pasteurising, storing,
dispatch and cleaning. Every tank has phases with conditions, faults and settings.

## Opening it

Open *Process displays* (`/hmi`). A new Skipper starts with the overview. The menu at the top leads to
the P&ID of each part, and from there to *Trends and alarms*.

Do you see your own displays instead? Then open `/hmi?layout=Demo&d=Demo%20flow`.

![P&ID of the pasteuriser](../../images/demo-pasteuriser.png)

## Logging in

There is an account for every role. The password is the same as the name.

| Name | Role | Try this |
|---|---|---|
| `kijker` | viewer | look around; no button works |
| `operator` | operator | operate valves, phases and routes; settings on *Parameters* you only see |
| `ontvangst` | Operator ontvangst (a role of its own) | operate the intake and acknowledge its alarms; only look at the rest |
| `onderhoud` | maintenance | reset a fault, suppress the alarms of a valve |
| `teamleider` | supervisor | change a setting, or make a change set under *Recipes* |
| `engineer` | engineer | everything |

> Everybody can guess these passwords. Delete the accounts on *Users* (`/users`) before you connect a
> real PLC. They are not added when there is already one.

## Try this

Log in as `operator` or `engineer`.

1. **Operate a valve.** Open the P&ID of the intake and click a valve, such as `PV100101`. On
   the tab *Control*, switch it to **Manual** first, then open or close it. Put it back in **Automatic**
   afterwards.
2. **Divert the milk.** Click the measurement `TT150160` in the P&ID of the pasteuriser, choose **Manual**
   and enter 65 °C. The valve `PV150190` sends the milk back to the balance tank and an alarm appears. Put
   the measurement back in **Automatic**.
3. **Pause the filling of a tank.** Click a tank, open *Phases* and choose **Hold** at the phase that is
   running. The unloading bay waits too. **Restart** continues.
4. **Enter a sample.** When a tank is in *Quality check*, enter a result yourself on *Sample*. Outside the
   limits the tank is rejected and cannot be emptied. If you do nothing, the demo enters something itself.
5. **Look at the steps.** Click the **i** next to a tank or another unit. You see every step per phase, and which one runs now, with the
   valves and motors that are on in each step.
6. **Find a fault.** Every 15 minutes a device fails. The phase goes to *Held* and shows why. The fault
   disappears after a minute and a half, or when you reset it in the faceplate.
7. **Look at a batch.** Open *Batches* (`/batches`) for the steps, trends and alarms, also as a PDF.

![Batch of the pasteuriser](../../images/demo-batch.png)

More about these screens: [Process displays and operating](displays.md) · [Alarms](alarms.md) ·
[Batches](batches.md).

## Try it yourself with one command

Everything goes on one machine: the databases, Skipper and the two simulated PLCs. This is for trying it
out, not for production.

**With Proxmox** (version 8 or newer, with internet). Click your server on the left, choose **Shell** and paste:

```bash
bash -c "$(curl -fsSL https://raw.githubusercontent.com/aukeboskma/Skipper/main/deploy/proxmox/skipper-vm.sh)" skipper-vm demo
```

The script (in Dutch) asks for a free address in your network, and a user name and password for the VM. It
shows what it is going to make and only starts when you type `ja` (yes). It then makes the VM `demo-1` with
Ubuntu, 4 cores, 8 GB of memory and a 40 GB disk. Your other VMs stay as they are.

**Without Proxmox**: make an empty VM with Ubuntu Server 24.04 yourself, of the same size. Log in and run:

```bash
curl -fsSL https://raw.githubusercontent.com/aukeboskma/Skipper/main/deploy/demo.sh | sudo bash
```

Skipper is built on the machine itself, so this takes a while. At the end it shows the address:
`https://<address of the VM>:8443/hmi`. The browser warns about the self-made certificate; choose
*Advanced* and go on. Log in with `engineer` / `engineer`, or with another account from the list above.

- If something went wrong, run the command under *Without Proxmox* on the VM once more. That is also how you
  update the demo later. What you changed in the demo plant stays.
- Do not open this VM to the internet, and do not connect a real PLC to it.
- The page *System* stays empty: monitoring of the servers is not part of this small setup.
- Done? Remove the VM in Proxmox.

## In an installation with more servers

This is done by whoever manages the servers, on the management VM.

- **New installation:** the demo plant comes along when there is a VM with the role `plc-sim` and Skipper
  is still empty. Leave `plc-sim` out to start with an empty Skipper.
- **Existing installation:** [update Skipper](../../beheer-vm.md#6-onderhoud) first, then run:

  ```bash
  sudo skipper-fleet demo
  ```

  This only adds what is missing. What you made or changed yourself stays as it is. It needs the VM
  `plc-sim`, and it stops without doing anything when there are changes that are not deployed yet.
  If the first demo plant, with six tanks, is still in, it is replaced. Do this right after an update: the
  simulated PLCs then already belong to the new plant.

## Removing the demo

- **Management page:** choose **Remove the demo plant** under *Maintenance*.
- **On the management VM:** `sudo skipper-fleet demo --remove`
- **Everything on one machine:** `sudo deploy/setup-demo-screen.sh --remove-demo` in the folder of Skipper

The objects, templates, displays and texts of the demo go away, and so do the accounts whose password is
still their name. This stays:

- your own objects and displays, and what they use of the demo. An object of yours in an area of the demo
  moves to the top;
- a display of the demo that you changed;
- the history, alarms and batches of the demo;
- the account `engineer`, when there is no other engineer. Give it a new password.

When there are changes that are not deployed yet, it stops without doing anything. You can add the objects
and displays of the demo again later.

More: [Servers and updates](../../beheer-vm.md#3-inrichten) (Dutch) ·
[How the demo plant is made, and running it on one machine](../../../deploy/examples/demo-plant/README.md).
