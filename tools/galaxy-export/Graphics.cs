// Graphics for SkipperGalaxyExport: exports Graphic Toolbox symbols (ArchestrA / Industrial
// Graphics) as XML, one file per symbol, into graphics\ in the output folder.
//
// GRAccess does not see the Graphic Toolbox, so the list of symbols comes from the galaxy
// database (SELECT only; `gobject.namespace_id` 3 holds the Graphic Toolbox and OMI
// elements). Each symbol is then exported with ExportGraphicToXml from
// ArchestrA.Visualization.GraphicAccess.dll, the same XML the IDE writes. That assembly is
// loaded at run time from the IDE's folders, so the tool also builds where it is missing.
//
// READ ONLY: no ImportGraphicFromXml, and the SQL only reads. Symbols owned by templates or
// instances are not in the Graphic Toolbox; GraphicAccess does not export them (see the
// documentation).

using System;
using System.Collections.Generic;
using System.Data.SqlClient;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Text;
using ArchestrA.GRAccess;

namespace Skipper.GalaxyExport
{
    static class Graphics
    {
        // Where the IDE keeps GraphicAccess and the assemblies it needs.
        static readonly string[] Folders =
        {
            @"ArchestrA\Framework\Bin",
            @"ArchestrA\Framework\Bin\ModernEditors",
            @"ArchestrA\Framework\Bin\ViewAppFramework",
            @"ArchestrA\SEditorsCommon",
            @"Common Files\ArchestrA",
        };

        const string AssemblyFile = "ArchestrA.Visualization.GraphicAccess.dll";
        const string TypeName = "ArchestrA.Visualization.GraphicAccess.GraphicAccess";

        // Graphic Toolbox and OMI elements whose name matches the pattern (SQL LIKE).
        const string ListQuery =
            "SELECT g.tag_name FROM dbo.gobject g " +
            "WHERE g.namespace_id = 3 AND g.is_template = 0 AND g.tag_name LIKE @pattern " +
            "ORDER BY g.tag_name";

        /// Exports the matching symbols, or the named ones (`given`, comma separated: also
        /// names the list does not hold, such as `$Valve.Faceplate` for a template's own
        /// symbol). Returns the number that failed.
        public static int Export(IGalaxy galaxy, string sqlServer, string pattern, string given, string outDir, Log log)
        {
            List<string> names;
            if (given.Length > 0)
            {
                names = new List<string>();
                foreach (string n in given.Split(','))
                    if (n.Trim().Length > 0)
                        names.Add(n.Trim());
                log.Line(names.Count + " graphic(s) named with -Symbol");
            }
            else
            {
                names = List(sqlServer, galaxy.Name, pattern);
                log.Line(names.Count + " graphic(s) in the Graphic Toolbox matching '" + pattern + "'");
            }
            if (names.Count == 0)
                return 0;

            object access = CreateAccess(log);
            MethodInfo export = FindExport(access.GetType());
            string dir = Path.Combine(outDir, "graphics");
            Directory.CreateDirectory(dir);

            int failed = 0, done = 0;
            foreach (string name in names)
            {
                string file = Path.Combine(dir, SafeFileName(name) + ".xml");
                Stopwatch clock = Stopwatch.StartNew();
                string problem;
                try
                {
                    object[] arguments = export.GetParameters().Length == 4
                        ? new object[] { galaxy, name, file, true }
                        : new object[] { galaxy, name, file };
                    object result = export.Invoke(access, arguments);
                    problem = Problem(access, result);
                }
                catch (TargetInvocationException ex)
                {
                    problem = (ex.InnerException ?? ex).Message;
                }
                bool written = File.Exists(file) && new FileInfo(file).Length > 0;
                if (problem == null && !written)
                    problem = "no file written";
                if (problem == null)
                    log.Line("  graphic " + name + ": " + new FileInfo(file).Length.ToString("N0")
                        + " bytes, " + clock.Elapsed.TotalSeconds.ToString("0.0") + " s");
                else
                {
                    failed++;
                    log.Line("  graphic " + name + ": NOT exported (" + problem + ")");
                }
                if (++done % 20 == 0)
                {
                    GC.Collect();
                    GC.WaitForPendingFinalizers();
                    Console.WriteLine("  " + done + " / " + names.Count + " graphics");
                }
            }
            log.Line("graphics\\: " + (names.Count - failed) + " exported, " + failed + " failed");
            return failed;
        }

        static List<string> List(string sqlServer, string database, string pattern)
        {
            List<string> names = new List<string>();
            SqlConnectionStringBuilder cs = new SqlConnectionStringBuilder();
            cs.DataSource = sqlServer;
            cs.InitialCatalog = database;
            cs.IntegratedSecurity = true;
            cs.ApplicationIntent = ApplicationIntent.ReadOnly;
            cs.ConnectTimeout = 15;
            try
            {
                using (SqlConnection c = new SqlConnection(cs.ConnectionString))
                using (SqlCommand q = new SqlCommand(ListQuery, c))
                {
                    q.Parameters.AddWithValue("@pattern", pattern);
                    c.Open();
                    using (SqlDataReader r = q.ExecuteReader())
                        while (r.Read())
                            names.Add(r.GetString(0));
                }
            }
            catch (SqlException ex)
            {
                throw new ExportException("Could not read the list of graphics from database '" + database
                    + "' on SQL Server '" + sqlServer + "' with your Windows login: " + ex.Message
                    + " Give the SQL Server with -SqlServer, or ask for read access to that database.");
            }
            return names;
        }

        static object CreateAccess(Log log)
        {
            List<string> folders = new List<string>();
            foreach (string root in new[] {
                Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86),
                Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles) })
            {
                if (root.Length == 0)
                    continue;
                foreach (string f in Folders)
                {
                    string path = Path.Combine(root, f);
                    if (Directory.Exists(path) && !folders.Contains(path))
                        folders.Add(path);
                }
            }
            string dll = null;
            foreach (string f in folders)
                if (File.Exists(Path.Combine(f, AssemblyFile)))
                {
                    dll = Path.Combine(f, AssemblyFile);
                    break;
                }
            if (dll == null)
                throw new ExportException(AssemblyFile + " was not found in the IDE folders ("
                    + string.Join("; ", folders.ToArray()) + "). Run the tool on a computer with the IDE.");

            // GraphicAccess needs many ArchestrA assemblies that are not in this tool's folder.
            AppDomain.CurrentDomain.AssemblyResolve += delegate (object sender, ResolveEventArgs e)
            {
                string file = new AssemblyName(e.Name).Name + ".dll";
                foreach (string f in folders)
                {
                    string path = Path.Combine(f, file);
                    if (File.Exists(path))
                        return Assembly.LoadFrom(path);
                }
                return null;
            };
            log.Line("GraphicAccess: " + dll);
            Type type = Assembly.LoadFrom(dll).GetType(TypeName, true);
            ConstructorInfo make = type.GetConstructor(Type.EmptyTypes);
            if (make == null)
                throw new ExportException(TypeName + " cannot be made in this version.");
            return make.Invoke(null);
        }

        static MethodInfo FindExport(Type type)
        {
            MethodInfo withFlag = null;
            foreach (MethodInfo m in type.GetMethods())
            {
                if (m.Name != "ExportGraphicToXml")
                    continue;
                ParameterInfo[] p = m.GetParameters();
                if (p.Length == 3 && p[1].ParameterType == typeof(string) && p[2].ParameterType == typeof(string))
                    return m;
                if (p.Length == 4 && p[3].ParameterType == typeof(bool))
                    withFlag = m;
            }
            if (withFlag != null)
                return withFlag;
            throw new ExportException("This GraphicAccess has no ExportGraphicToXml(galaxy, name, file).");
        }

        // The result object differs between versions: look for a success flag and a message.
        static string Problem(object access, object result)
        {
            foreach (object r in new[] { result, Property(access, "CommandResult") })
            {
                if (r == null)
                    continue;
                object ok = Property(r, "Successful") ?? Property(r, "Success") ?? Property(r, "IsSuccessful");
                if (ok is bool && !(bool)ok)
                {
                    string text = string.Join(" - ", new[] {
                        Convert.ToString(Property(r, "Text")),
                        Convert.ToString(Property(r, "CustomMessage")),
                        Convert.ToString(Property(r, "Message")) });
                    return text.Trim(' ', '-').Length > 0 ? text.Trim(' ', '-') : "failed";
                }
            }
            return null;
        }

        static object Property(object o, string name)
        {
            PropertyInfo p = o.GetType().GetProperty(name);
            if (p == null)
                return null;
            try
            {
                return p.GetValue(o, null);
            }
            catch (TargetInvocationException)
            {
                return null;
            }
        }

        static string SafeFileName(string name)
        {
            StringBuilder b = new StringBuilder();
            foreach (char c in name)
                b.Append(Array.IndexOf(Path.GetInvalidFileNameChars(), c) >= 0 ? '_' : c);
            return b.ToString();
        }
    }
}
