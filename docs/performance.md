# Performance and heavy load

How to put a heavy load on Skipper, what was measured, and which part uses which core.

## Heavy load in a simulation

Open a simulation environment (see [omgevingen.md](omgevingen.md)) and go to `/simulation`, or
click *Load* next to the name of the environment. Everyone can look; an engineer can switch.

![Heavy load page](images/simulation-load.png)

- **Every value changes with each scan** of its scan class, in every simulated PLC. A lower
  percentage changes only part of the values.
- **Values with an alarm change once a minute,** otherwise nothing but alarms would be left.
  With *Alarm storm too* they change with each scan as well. Batch numbers and other identities
  always change once a minute.
- **Valves, motors and phases do not react** while the load runs, because their values are being
  overwritten.
- **It ends by itself,** after 8 hours at most. The memory of every PLC then goes back to what it
  was before the load started. A restart of the runtime also ends it.
- Start and stop are in the audit trail. Outside a simulation environment the runtime refuses.

The history really is written, at about 100 bytes per value before compression. 100,000 values
per second is about 36 GB per hour. Use a simulation environment whose databases you can miss.

The same is available as `GET` and `POST /api/simulation/load`
(`{"percent":100,"minutes":15,"alarms":false}`, or `null` to stop).

## What uses which core

| Part | Cores |
|---|---|
| PLC drivers | One task per PLC, spread over all cores. |
| History | One to four writers side by side (one per core), only as many as needed. |
| PostgreSQL | One process per connection, so per writer. |
| Web server | Every browser connection on any core. |
| Screens | **One core per browser window.** Each monitor with its own window has its own core. |

A browser draws one window on one core; no web page can change that. Panes within one window
share that core. So the way to use more cores on a client is a window per monitor, and the way to
keep one window fast is to draw less:

- Only what really changed is drawn again. Inside a large symbol, such as a display taken over
  from AVEVA with all its embedded graphics, that goes per shape: a valve that opens redraws the
  few shapes of that valve and not the thousand others.
- Drawing is spread over frames, so a click is handled in between. When more changes than fit,
  the screen skips intermediate values and shows the latest one.
- Hidden layers, and windows that are not visible, are not drawn until you look at them.
- All blinking runs on one clock.
- The alarm list stays sorted: a changed alarm is put in its place, the rest is not sorted again.

### Why values and formulas have no core of their own

A web page can move work to other cores (web workers), but not drawing. Measured under full load
on displays of 1,400 to 8,400 shapes: unpacking the values takes about 0.1 % of one core and all
conditions and formulas together about 1 %. Another core could take over no more than that, and
copying the values to it takes time as well. The browser already turns the drawing into pixels on
other threads. On the server, drivers, history, scripts and web connections are already spread, see
the table above.

## Opening the process displays

The viewer first reads what the first display needs: the list of displays (`/api/hmi/index`), the
small symbols, and the large symbols of that display only. All tags and objects of the plant come
behind it. What an operator clicks in that moment waits until they are there.

Measured with 12,279 objects, 157,626 tags, 188 displays and 163 large symbols, over a simulated
connection of 100 Mbit/s and a processor at half speed: the first display after 7.3 seconds before, and 0.6 now.

## Opening the other screens

A screen asks for what it shows, not for the whole plant:

| Screen | Asks for |
|---|---|
| Live tags | 200 tags at a time, the next ones while scrolling; the server searches |
| Objects | The objects, and the tags of the object that is opened |
| Alarms | The areas for the tree; the sections only when they are chosen |
| Manual entry | The tags for manual entry |
| Recipes | The phases of the unit, behind the recipe |
| Trend | The tags of the pens; the list to choose from comes behind the first trend |
| Display editor | The display and its symbols; tags and objects come behind it in pieces |

Values come over `/api/ws?scoped=true`, only of the tags on the screen
([live-subscriptions.md](live-subscriptions.md)). The parts of `GET /api/tags` and
`GET /api/objects` are described in `apps/skipper-runtime/src/tag_lists.rs`; a trend asks
`GET /api/trend/tags?names=`. A new screen must not read all tags before it shows something.

Measured on one machine, with 12,279 objects, 157,626 tags and 186 symbols of a plant:

| Screen | Shown, before | Shown, after | Usable, before | Usable, after |
|---|---|---|---|---|
| Live tags | 5.1 s | 0.2 s | 37 s | 0.2 s |
| Objects | 4.8 s | 0.2 s | 23 s | 0.2 s |
| Display editor | 3.9 s | 0.5 s | 5.0 s | 2 s |
| Manual entry | 0.9 s | 0.2 s | 0.9 s | 0.2 s |
| Trend with one pen | 0.8 s | 0.3 s | 0.8 s | 0.5 s |

### Pictures

A display or symbol is stored with its pictures inside, also when others have the same one. The
viewer asks for documents with `images=ref`: it then gets the address of a picture of 4 kB or more,
made from its content, and reads every picture once. The editor, exports and copies keep getting the
whole document. Screens without the option work as before.

Measured by opening 186 displays of a plant one after the other, over a simulated 100 Mbit/s with a
processor at half speed. They hold 598 pictures, 52 different ones:

| | Before | Now |
|---|---|---|
| Read from the server | 39.9 MB | 9.3 MB |
| Memory of the tab afterwards | 721 MB | 589 MB |
| Time to open a display, median | 0.13 s | 0.11 s |
| Display with 145 pictures (5 MB) | 0.59 s | 0.20 s |

Joining shapes that never change into one was not built: creating all shapes of a display takes 7 ms
(median) in that test, so there is little to gain, and shapes stay separate for the editor.

## Measured

On one machine with 4 cores, with the runtime, PostgreSQL and the load together. The PLCs are
simulated in the runtime, so network and PLC response times are not included.

| Load | Before | Now |
|---|---|---|
| 172,000 tags, 4 times per second: changes per second | 470,000 (all cores full, late scans) | 650,000 (no late scans) |
| The same: values stored per second | 120,000 | 400,000 |
| 344,000 tags, 4 times per second: changes per second | not measured | 1,300,000 with 1.9 cores |

Above about 400,000 values per second the database was the limit. The rest then waits on disk
(store-and-forward) and is stored later.

A screen on which every element changes every second (without a graphics card, so a normal
workstation should do better):

| Elements | Before | Now |
|---|---|---|
| 500, use of its core | 43% | 15% |
| 2,000 | 3 frames/s, blocked up to 0.4 s | 43 frames/s, blocked up to 0.08 s |
| 5,000 | 1 frame/s, blocked up to 2 s | 7 frames/s, blocked up to 0.24 s |

Displays taken over from AVEVA, in a simulation of a whole plant (157,626 tags, every value
changing, thousands of active alarms), with the load on the same 4 cores. *Longest* is the longest time that a
click had to wait:

| Display | Before: core, frames/s, longest | Now: core, frames/s, longest |
|---|---|---|
| 1,815 shapes, 838 follow values | 46%, 47, 123 ms | 24%, 59, below 50 ms |
| 1,357 shapes, 297 follow values | 40%, 51, 87 ms | 30%, 57, 66 ms |
| Six displays in one, 8,392 shapes, 2,558 follow values | 86%, 21, 357 ms | 33%, 54, 53 ms |

Without the heavy load all of these take 3% of a core.

A real display of about 100 elements takes 7% of one core. 5,000 changing elements on one screen
still is not smooth: split such a display.

## PostgreSQL

With the default settings PostgreSQL could not sustain 100,000 values per second: it wrote almost
1 GB per second to disk, because `max_wal_size` (1 GB) was full every second or so and every page
was then written in full again. With `deploy/tune-postgres.sh` the same load took 20 to 40 MB per
second and nothing was left waiting.

The installation scripts run it. For a server that already exists:

```bash
sudo deploy/tune-postgres.sh --dry-run   # shows what would change
sudo deploy/tune-postgres.sh             # changes it; restarts PostgreSQL if needed
```

It sets `max_wal_size` (a tenth of the disk, 16 GB at most), `checkpoint_timeout`,
`wal_compression`, `wal_buffers` and, only when nobody set it yet, `shared_buffers`. Values that
are already higher stay. After a crash PostgreSQL may need a few minutes longer to start.

### Connections

A PLC server keeps 12 to 14 connections to the databases open, an operator or engineering server
11 to 14, and every simulation environment on a server as many again. PostgreSQL allows 100 by
default, which about nine VMs use up. `skipper-fleet apply` therefore allows 100, plus 25 for every
server that runs Skipper and 5 for every VM, rounded up to a hundred and at least 300. PostgreSQL
restarts when the limit goes up, so not for every new VM. A higher value that is already there stays.

A new database pair starts with the same number. A pair that already exists keeps its limit of 200:
change `max_connections` with `patronictl -c /etc/patroni/config.yml edit-config` and restart both.

A system alarm warns from 80 % and becomes a fault at 95 %.
