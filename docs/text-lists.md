# Text lists: steps, interlocks and other numbers

A PLC sends a number: step 30, or reason 103 of an interlock. A **text list** says what the number means, in every
language. You manage the lists on *Engineering > Text lists* (`/texts`).

![The list with the reasons of interlocks](images/text-lists.png)

## Why it is fast

Looking a text up in SQL costs a query and a round trip per line, on every screen. Skipper does it like this:

| Where | What happens |
|---|---|
| Server | Keeps all texts in memory. It looks at one counter in the database every few seconds and reads the texts again only when that moved. |
| Screen | Gets all lists once, compressed and in the language of the user, and looks every text up itself. |
| Next screen | Asks whether anything changed. If not, the answer is empty (`304`). |
| A changed text | Every server tells its open screens, and they show it within a few seconds without reloading. |

So a faceplate with thirty conditions reads thirty numbers from the PLC, as it did, and asks for no text at all. When the
database is away, the texts stay.

## Which list belongs to what

| Name of the list | Is for |
|---|---|
| Any name, such as `Conditions` | Attributes that have it in the column **Text list** (`text_list`) of the template |
| The name of a template, such as `Tank_Fill` | The steps of every object of that template |
| The name of an object | The steps of that object only; it goes before the one of the template |
| `*` | Steps for which there is nothing else |

## The same phase with other steps

Two tanks can have the same phases while the steps are numbered differently. Give the second one its own list: open the object
in `/ide`, and fill in the name of the list at `StepNo` in the column **Text list** (`overrides` in a file). Objects with the same
program can share a list. Does the unit itself also show the step, such as `Fill_StepNo` on the tank? Then fill it in there too. For that object **only** this list counts. A step that is not in it shows as a number, never as the
text that the number has on another tank.

A list with the name of the object works too, for a single text that differs: numbers that are not in it get the text of the
template.

## On screens and in the trend

An attribute with a text list shows its text wherever its value is shown: on a display, a card or a faceplate. A number that
is not in the list shows as the number.

The [trend](trend-in-beelden.md) uses the same lists. A logged number with a text list is drawn as a bar with *number · text*, also
under the mouse and in the legend. A logged condition such as `IL1` has the text that belongs to it now as its description, so
you can search for *tank is empty*. Batch reports use the list of the step attribute of the unit.

## Interlocks and running faults

The conditions of a phase are pairs of attributes:

| Attribute | Type | |
|---|---|---|
| `IL1`, `IL2`, … and `RF1`, `RF2`, … | BOOL | True = blocks |
| `IL1_Text`, … and `RF1_Text`, … | INT or DINT | Number of the text; `text_list` says in which list |

- `0` means that the position is not in use: the line is left out. So one template with sixteen positions fits every phase,
  and the PLC program decides what is on them.
- A number without a text shows as *No text for number 103*, so you can see what is missing. `/texts` also lists the numbers
  that the PLC sends now and that have no text.
- Without `IL1_Text` the text is the description of `IL1`, which is what [the STEP 7 import](units-and-phases.md) makes.
- Number them from 1 without a gap. `Reason` works the same: its number is looked up in its own `text_list`.
- Without a `text_list`, the list is `TextID`.

## From and to a file

**CSV**, for Excel or a query on an existing table. One row per number, one column per language; the separator is `;`, `,`
or a tab:

```text
list;number;en;nl
Conditions;102;Tank is full;Tank is vol
Conditions;103;Tank is empty;Tank is leeg
```

Without the column `list`, everything goes into the list that you choose. You see what will be added, changed and removed
before anything is saved. A column `phase en` groups steps in the [trend](trend-in-beelden.md).

**JSON**, for git and between environments:

```json
{"text_lists": [
  {"name": "Conditions", "texts": {
    "102": {"en": "Tank is full", "nl": "Tank is vol"},
    "103": {"en": "Tank is empty", "nl": "Tank is leeg"}}}
]}
```

A list in a file replaces the whole list. `text_lists` may be in the same file as templates or displays. It works on `/texts`,
with the import of `/ide`, and in a [git repository](repository.md).

## In a simulation

A simulated PLC has no program that fills in the numbers. Give the attribute a value under **Start in simulation**
(`sim_start`), or an object its own one with `overrides`. It is set once, when the simulated PLC gets the attribute; what is
written later stays. A real PLC never gets it. It is also handy for settings, which are 0 otherwise.

## Technical

- `src/texts.rs` (memory, routes, files), `src/steptext.rs` (table `step_text`, one row per list, number and language) and
  `web/texts.js` (looking up in the browser). Triggers raise `step_text_change` with every change, also one made with SQL.
- Limits: 200 characters per text and 50,000 texts per list.
- Changing needs the role *engineer* and is in the audit trail. Two people who change the same list: the second one is told.
