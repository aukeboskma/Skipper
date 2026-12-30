# Screen variables

A screen variable is a value that lives only in one browser window, like a local tag in InTouch.
A click or a display script sets it. Conditions, formulas, colours and other animations read it
as `screen.<name>`, the same way they read a tag. It is meant for things such as showing a
submenu, a tab or a detail panel on a display, without a tag in the PLC or in Skipper.

- **Only this window.** A screen variable is not stored, not sent to the server, not in the
  audit trail, and other windows or other operators do not see it.
- **It stays while you navigate.** It keeps its value when the operator opens other displays
  in the same window. A menu in the header of a [screen layout](screen-layout.md) therefore
  keeps its choice. After a reload it is gone.
- **Never set, no value.** A condition on a variable that was never set is false.

## Setting it

In the display editor choose the click action *Set a screen variable*, fill in the name (without
`screen.`) and the value. In JSON:

```json
{ "type": "set", "var": "Menu", "value": 2 }
{ "type": "set", "values": { "Menu": 2, "SubMenu": 0 } }
```

The second form sets several variables with one click, for example a main menu button that
chooses its menu and closes the submenu.

In a [display script](procesbeelden.md#scripts):

```
screen.Menu := 2
if screen.Menu == 2 then message('Menu 2 is open') end
```

## Reading it

Everywhere a tag or a formula can go, for example:

```json
{ "type": "button", "text": "Tanks", "visibleWhen": [{ "expr": "screen.Menu == 2" }],
  "action": { "type": "set", "var": "SubMenu", "value": 21 } }
```

```json
"anim": [{ "type": "color", "target": "fill", "rules": [{ "when": [{ "expr": "screen.SubMenu == 21" }], "color": "@active" }] }]
```

A symbol parameter can also pass a screen variable on: a parameter with the value
`screen.Menu` turns `{Menu} == 2` in the symbol into `screen.Menu == 2`. The display builder of
the AVEVA import uses this for headers with a main menu and a submenu
(`Navigatie_L1`, `Navigatie_L2`).
