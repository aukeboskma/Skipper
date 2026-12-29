// Package for SkipperGalaxyExport: -Package writes package.aaPKG with the named templates and
// instances, the same file as Export > Object(s) in the IDE. A template's own symbols (its
// Graphics tab) travel in the package, also where ExportGraphicToXml cannot reach them.
//
// READ ONLY: ExportObjects only writes a file; nothing is checked out or changed.

using System;
using System.Collections.Generic;
using System.IO;
using ArchestrA.GRAccess;

namespace Skipper.GalaxyExport
{
    static partial class Program
    {
        static void ExportPackage(IGalaxy galaxy, string tagnames, string outDir, Log log)
        {
            List<string> wanted = new List<string>();
            foreach (string n in tagnames.Split(','))
                if (n.Trim().Length > 0)
                    wanted.Add(n.Trim());
            if (wanted.Count == 0)
                throw new ExportException("-Package needs one or more tagnames.");

            IgObjects selection = galaxy.CreategObjectCollection();
            Check(galaxy.CommandResult, "Create an object collection");
            List<string> found = new List<string>();
            foreach (EgObjectIsTemplateOrInstance kind in new[] {
                EgObjectIsTemplateOrInstance.gObjectIsTemplate, EgObjectIsTemplateOrInstance.gObjectIsInstance })
            {
                string[] names = wanted.ToArray();
                IgObjects objects = galaxy.QueryObjectsByName(kind, ref names);
                if (objects == null)
                    continue;
                foreach (IgObject o in objects)
                {
                    if (found.Contains(o.Tagname))
                        continue;
                    found.Add(o.Tagname);
                    selection.Add(o);
                }
            }
            List<string> missing = wanted.FindAll(n => !found.Exists(f => string.Equals(f, n, StringComparison.OrdinalIgnoreCase)));
            if (missing.Count > 0)
                log.Line("Not found: " + string.Join(", ", missing.ToArray()));
            if (found.Count == 0)
                throw new ExportException("None of the objects for -Package was found.");

            string file = Path.Combine(outDir, "package.aaPKG");
            log.Line("Writing " + file + " with " + string.Join(", ", found.ToArray()) + " ...");
            selection.ExportObjects(EExportType.exportAsPDF, file);
            CheckAll(selection.CommandResults, "Package export");
            if (!File.Exists(file))
                throw new ExportException("The package export reported success, but " + file + " was not written.");
            log.Line("package.aaPKG: " + new FileInfo(file).Length.ToString("N0") + " bytes");
        }
    }
}
