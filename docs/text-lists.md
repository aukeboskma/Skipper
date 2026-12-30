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

An attribute with a text list shows its text wherever its value is shown: on a display, a card or a faceplate. A number that
is not in the list shows as the number.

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
