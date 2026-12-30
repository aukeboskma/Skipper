# The demo plant

A small made-up dairy plant to try Skipper with. It runs on two simulated PLCs, so nothing you do there
reaches a real machine.

![Overview of the demo plant](../../images/demo-overview.png)

## What is in it

| Part | What you see |
|---|---|
| Intake | three tanks with raw milk, `TA100100` to `TA100300` |
| Pasteuriser | `WW150100`: heating to 72.5 °C, a holding tube and cooling |
| Storage | three tanks with pasteurised milk, `TA200100` to `TA200300` |

With valves, pumps, agitators, measurements, alarms, trends and batches. The tanks fill and empty by
themselves. The two PLCs calculate separately: closing a valve in the intake does not stop the pasteuriser.

## Opening it

Open *Process displays* (`/hmi`). A new Skipper starts with the overview. The menu at the top leads to
the P&ID of each part, and from there to *Trends and alarms*.

Do you see your own displays instead? Then open `/hmi?layout=Demo&d=Demo%20overview`.

![P&ID of the pasteuriser](../../images/demo-pasteuriser.png)

## Logging in

There is an account for every role. The password is the same as the name.

| Name | Role | Try this |
|---|---|---|
| `kijker` | viewer | look around; no button works |
| `operator` | operator | operate valves and phases; the setpoint of `TIC150160` is a parameter, so you only see it |
| `ontvangst` | Operator ontvangst (a role of its own) | operate the intake and acknowledge its alarms; only look at the rest |
| `onderhoud` | maintenance | reset a fault, suppress the alarms of a valve |
| `teamleider` | supervisor | change that setpoint, or make a change set under *Recipes* |
| `engineer` | engineer | everything |

> Everybody can guess these passwords. Delete the accounts on *Users* (`/users`) before you connect a
> real PLC. They are not added when there is already one.

## Try this

Log in as `teamleider` or `engineer`; as `operator` you can do everything except step 2.

1. **Operate a valve.** Open the P&ID of the intake and click a valve, such as `PV100101`. On
   the tab *Control*, switch it to **Manual** first, then open or close it. Put it back in **Automatic**
   afterwards.
2. **Cause an alarm.** Click the controller `TIC150160` in the P&ID of the pasteuriser and set the
   setpoint to 70 °C. Below 71.5 °C the milk goes back to the balance tank and an alarm appears. Set it
   back to 72.5 °C.
3. **Put the pasteuriser on hold.** Click the block `WW150100` and choose **Hold**. Its area gets a
   yellow frame in the menu. **Restart** makes it go on.
4. **Reset a fault.** Every 15 minutes a valve, pump or agitator goes into fault. It clears after a
   minute and a half, or when you reset it in its faceplate.
5. **Look at a batch.** The pasteuriser starts a batch every 15 minutes. Open *Batches* (`/batches`) for
   its steps, trends and alarms, also as a PDF.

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

More: [Servers and updates](../../beheer-vm.md#3-inrichten) (Dutch) ·
[How the demo plant is made, and running it on one machine](../../../deploy/examples/demo-plant/README.md).
