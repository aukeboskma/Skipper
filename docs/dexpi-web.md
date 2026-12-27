# Import DEXPI in the browser

Proposes objects from a DEXPI 2.0 P&ID: equipment, instruments and valves. The command line
does the same with `skipper dexpi`; see the [manual](handleiding.md) (Dutch).

Open **Import DEXPI** in the development environment (`/ide`), or **Import** and then
**DEXPI (P&ID)** in the object editor (`/eng`). You need the role *engineer* and a configuration
database.

1. Choose a DEXPI 2.0 XML file of at most 32 MB. Proteus XML (DEXPI 1.x) is refused.
2. Optionally choose a mapping file (TOML or JSON, at most 256 KB), such as
   `deploy/examples/dexpi-mapping.toml`. Without one, Skipper uses that example and leaves out
   the templates that do not exist here.
3. Click **Read / refresh preview** and choose a template for each class, or **Skip**. Refresh
   the preview after a change.
4. Check the objects, missing templates, double names and skipped classes. The table shows the
   first 200 objects.
5. A P&ID has no PLC addresses, and an object without them cannot be saved. So choose one:
   - **Download CSV**, fill in `device` and the parameters with Excel, save it as CSV and load it
     in `/eng` with **Import**. There is a column for every parameter of the templates. This is
     the way for a whole plant.
   - **Add to editor** and complete the objects there. This suits a few objects.
6. Check the pending changes and save. Deploying is a separate step.

Objects that exist, or that are already in the pending changes of this tab, are skipped, so you
can import again when P&IDs are added. The CSV leaves out only what is already saved. The DEXPI id is kept as
parameter `dexpi_id`.

If the templates for areas and lines are missing, the objects are proposed without a place in the
plant; the screen names those templates.

The import does not draw process displays and does not read pipes or PLC addresses.

## API

`POST /api/eng/import/dexpi` takes `xml` and optionally `mapping` (JSON object) or `mapping_text`
(TOML or JSON text), not both. It returns the classes, templates, mapping, proposed objects, CSV
and warnings, and stores nothing. One file is read at a time.
