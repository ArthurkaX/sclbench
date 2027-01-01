using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using Microsoft.Win32;

namespace S7Tia
{
    public sealed class OpennessBackend : ITiaBackend, ITagBackend
    {
        Assembly _eng;
        string _apiDir;
        object _portal;
        bool _resolverAdded;
        readonly List<string> _warnings = new List<string>();

        public List<string> GetWarnings() => new List<string>(_warnings);

        public List<OpennessVersion> FindOpennessVersions()
        {
            var found = new List<OpennessVersion>();
            var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

            try
            {
                using (var root = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Siemens\Automation\Openness"))
                {
                    if (root != null)
                    {
                        foreach (string ver in root.GetSubKeyNames().OrderByDescending(x => x))
                        {
                            using (var pub = root.OpenSubKey(ver + @"\PublicAPI"))
                            {
                                if (pub == null) continue;
                                foreach (string pv in pub.GetSubKeyNames().OrderByDescending(x => x))
                                {
                                    using (var sub = pub.OpenSubKey(pv))
                                    {
                                        string dllPath = sub == null ? null : sub.GetValue("Siemens.Engineering") as string;
                                        string dir = !string.IsNullOrEmpty(dllPath) ? Path.GetDirectoryName(dllPath) : null;
                                        if (!string.IsNullOrEmpty(dir) && File.Exists(Path.Combine(dir, "Siemens.Engineering.dll")) && seen.Add(dir))
                                            found.Add(new OpennessVersion { Version = pv, Path = dir });
                                    }
                                }
                            }
                        }
                    }
                }
            }
            catch (Exception ex)
            {
                _warnings.Add("registry scan: " + ex.Message);
            }

            try
            {
                string autoDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), @"Siemens\Automation");
                if (Directory.Exists(autoDir))
                {
                    foreach (string portalDir in Directory.GetDirectories(autoDir, "Portal V*").OrderByDescending(x => x))
                    {
                        string pubRoot = Path.Combine(portalDir, "PublicAPI");
                        if (!Directory.Exists(pubRoot)) continue;
                        foreach (string verDir in Directory.GetDirectories(pubRoot, "V*").OrderByDescending(x => x))
                        {
                            if (File.Exists(Path.Combine(verDir, "Siemens.Engineering.dll")) && seen.Add(verDir))
                                found.Add(new OpennessVersion { Version = Path.GetFileName(verDir), Path = verDir });
                        }
                    }
                }
            }
            catch (Exception ex)
            {
                _warnings.Add("folder scan: " + ex.Message);
            }

            return found;
        }

        string TryGetProcessPath(int pid)
        {
            try
            {
                using (var proc = Process.GetProcessById(pid))
                {
                    return proc.MainModule == null ? "" : proc.MainModule.FileName;
                }
            }
            catch (Exception ex)
            {
                _warnings.Add("process path pid " + pid + ": " + ex.Message);
                return "";
            }
        }

        void EnsureLoaded(string preferredProcessPath)
        {
            if (_eng != null) return;
            var vers = FindOpennessVersions();
            var picked = OpennessSelector.PickVersion(vers, preferredProcessPath);
            if (picked == null)
                throw new InvalidOperationException("Siemens.Engineering.dll not found on this PC");
            _apiDir = picked.Path;
            if (!_resolverAdded)
            {
                _resolverAdded = true;
                AppDomain.CurrentDomain.AssemblyResolve += (s, e) =>
                {
                    string p = Path.Combine(_apiDir, new AssemblyName(e.Name).Name + ".dll");
                    return File.Exists(p) ? Assembly.LoadFrom(p) : null;
                };
            }
            _eng = Assembly.LoadFrom(Path.Combine(_apiDir, "Siemens.Engineering.dll"));
        }

        /// <summary>A type an older Openness may lack; null then.</summary>
        public Type OptionalTiaType(string fullName) => _eng.GetType(fullName, false);

        public Type TiaType(string fullName)
        {
            var t = _eng.GetType(fullName, false);
            if (t == null) throw new InvalidOperationException("Openness type not found: " + fullName);
            return t;
        }


        public List<ProcessInfo> ListProcesses()
        {
            EnsureLoaded(null);
            var tiaPortal = TiaType("Siemens.Engineering.TiaPortal");
            var procs = (IEnumerable)tiaPortal.GetMethod("GetProcesses").Invoke(null, null);
            var list = new List<ProcessInfo>();
            foreach (object p in procs)
            {
                var projPath = TiaReflect.GetProp(p, "ProjectPath");
                list.Add(new ProcessInfo
                {
                    Pid = TiaReflect.GetInt(p, "Id"),
                    ProjectPath = projPath == null ? "" : projPath.ToString(),
                    Mode = TiaReflect.GetStr(p, "Mode")
                });
            }
            return list;
        }

        public void Attach(int pid)
        {
            string exe = TryGetProcessPath(pid);
            EnsureLoaded(exe);
            // An assembly cannot be unloaded: `processes` before this may have loaded another TIA's.
            var fit = OpennessSelector.PickVersion(FindOpennessVersions(), exe);
            if (fit != null && !string.Equals(fit.Path, _apiDir, StringComparison.OrdinalIgnoreCase))
                throw new InvalidOperationException("this helper holds the Openness of " + _apiDir + ", the process needs " + fit.Path + ": start a new helper and attach first");
            var tiaPortal = TiaType("Siemens.Engineering.TiaPortal");
            var procs = (IEnumerable)tiaPortal.GetMethod("GetProcesses").Invoke(null, null);
            object target = null;
            foreach (object p in procs)
            {
                if (TiaReflect.GetInt(p, "Id") == pid) { target = p; break; }
            }
            if (target == null) throw new InvalidOperationException("TIA process not found: " + pid);
            try
            {
                _portal = target.GetType().GetMethod("Attach").Invoke(target, null);
            }
            catch (TargetInvocationException tie)
            {
                var inner = tie.InnerException ?? tie;
                string name = inner.GetType().Name;
                if (name.IndexOf("Security", StringComparison.OrdinalIgnoreCase) >= 0 ||
                    inner.Message.IndexOf("denied", StringComparison.OrdinalIgnoreCase) >= 0 ||
                    inner.Message.IndexOf("refused", StringComparison.OrdinalIgnoreCase) >= 0)
                {
                    throw new AttachRefusedException(inner.Message);
                }
                throw inner;
            }
        }

        void RequireAttached()
        {
            if (_portal == null) throw new InvalidOperationException("not attached to a TIA Portal process");
        }

        IEnumerable<object> WalkDeviceGroup(object group)
        {
            if (group == null) yield break;
            var devs = TiaReflect.GetProp(group, "Devices") as IEnumerable;
            if (devs != null)
            {
                foreach (object d in devs) yield return d;
            }
            var subGroups = TiaReflect.GetProp(group, "Groups") as IEnumerable;
            if (subGroups != null)
            {
                foreach (object g in subGroups)
                {
                    foreach (object d in WalkDeviceGroup(g)) yield return d;
                }
            }
        }

        internal IEnumerable<KeyValuePair<object, ProgramInfo>> FindPlcs()
        {
            RequireAttached();
            var projects = TiaReflect.GetProp(_portal, "Projects") as IEnumerable;
            if (projects == null) yield break;
            var seenPlcs = new HashSet<object>();
            int idx = 0;
            foreach (object proj in projects)
            {
                foreach (var kv in FindPlcsInProject(proj, seenPlcs, idx))
                {
                    idx++;
                    yield return kv;
                }
            }
        }

        public IEnumerable<KeyValuePair<object, ProgramInfo>> FindPlcsInProject(object proj)
        {
            if (proj == null) yield break;
            var seenPlcs = new HashSet<object>();
            foreach (var kv in FindPlcsInProject(proj, seenPlcs, 0))
                yield return kv;
        }

        IEnumerable<KeyValuePair<object, ProgramInfo>> FindPlcsInProject(object proj, HashSet<object> seenPlcs, int idx)
        {
            var swContainerType = TiaType("Siemens.Engineering.HW.Features.SoftwareContainer");
            var plcSwType = TiaType("Siemens.Engineering.SW.PlcSoftware");
            string projName = TiaReflect.GetStr(proj, "Name");
            var devices = new List<object>();
            var topDevs = TiaReflect.GetProp(proj, "Devices") as IEnumerable;
            if (topDevs != null) foreach (object d in topDevs) devices.Add(d);
            var devGroups = TiaReflect.GetProp(proj, "DeviceGroups") as IEnumerable;
            if (devGroups != null) foreach (object g in devGroups) devices.AddRange(WalkDeviceGroup(g));
            devices.AddRange(WalkDeviceGroup(TiaReflect.GetProp(proj, "UngroupedDevicesGroup")));

            foreach (object dev in devices)
            {
                string devName = TiaReflect.GetStr(dev, "Name");
                string devType = TiaReflect.GetStr(dev, "TypeIdentifier");
                var items = TiaReflect.GetProp(dev, "DeviceItems") as IEnumerable;
                if (items == null) continue;
                foreach (object item in items)
                {
                    foreach (var found in WalkDeviceItem(item, swContainerType, plcSwType))
                    {
                        if (!seenPlcs.Add(found.Value)) continue;
                        var parsed = DeviceIds.Parse(TiaReflect.GetStr(found.Key, "TypeIdentifier"), devType);
                        string plcName = TiaReflect.GetStr(found.Value, "Name");
                        string id = projName + "/" + devName + "/" + plcName + "#" + idx;
                        idx++;
                        yield return new KeyValuePair<object, ProgramInfo>(
                            found.Value,
                            new ProgramInfo
                            {
                                Id = id,
                                Name = plcName,
                                OrderNumber = parsed.OrderNumber,
                                Firmware = parsed.Firmware,
                                Family = parsed.Family
                            }
                        );
                    }
                }
            }
        }

        static IEnumerable<KeyValuePair<object, object>> WalkDeviceItem(object item, Type swContainerType, Type plcSwType)
        {
            var mi = item.GetType().GetMethods().FirstOrDefault(m => m.Name == "GetService" && m.IsGenericMethodDefinition && m.GetParameters().Length == 0);
            if (mi != null)
            {
                object cont = mi.MakeGenericMethod(swContainerType).Invoke(item, null);
                if (cont != null)
                {
                    object sw = TiaReflect.GetProp(cont, "Software");
                    if (sw != null && plcSwType.IsInstanceOfType(sw))
                        yield return new KeyValuePair<object, object>(item, sw);
                }
            }
            var children = TiaReflect.GetProp(item, "DeviceItems") as IEnumerable;
            if (children != null)
            {
                foreach (object child in children)
                {
                    foreach (var r in WalkDeviceItem(child, swContainerType, plcSwType))
                        yield return r;
                }
            }
        }

        object PickPlc(string nameOrId)
        {
            var all = FindPlcs().ToList();
            var byId = all.FirstOrDefault(kv => string.Equals(kv.Value.Id, nameOrId, StringComparison.OrdinalIgnoreCase));
            if (byId.Key != null) return byId.Key;
            var byName = all.Where(kv => string.Equals(kv.Value.Name, nameOrId, StringComparison.OrdinalIgnoreCase)).ToList();
            if (byName.Count == 1) return byName[0].Key;
            if (byName.Count > 1) throw new InvalidOperationException("multiple PLCs named '" + nameOrId + "'; pass id");
            throw new InvalidOperationException("PLC program not found: " + nameOrId);
        }

        public List<ProgramInfo> ListPrograms() => FindPlcs().Select(kv => kv.Value).ToList();

        void WalkBlockGroup(object group, string folder, List<KeyValuePair<object, BlockEntry>> outList)
        {
            var blocks = TiaReflect.GetProp(group, "Blocks") as IEnumerable;
            if (blocks != null)
            {
                foreach (object b in blocks)
                {
                    outList.Add(new KeyValuePair<object, BlockEntry>(b, new BlockEntry
                    {
                        Name = TiaReflect.GetStr(b, "Name"),
                        Kind = b.GetType().Name,
                        Number = TiaReflect.GetInt(b, "Number"),
                        Language = TiaReflect.GetStr(b, "ProgrammingLanguage"),
                        Folder = folder,
                        Consistent = TiaReflect.GetBool(b, "IsConsistent"),
                        KnowHow = TiaReflect.GetBool(b, "IsKnowHowProtected"),
                        Modified = TiaReflect.GetIsoDate(b, "ModifiedDate"),
                        CodeModified = TiaReflect.GetIsoDate(b, "CodeModifiedDate")
                    }));
                }
            }
            var groups = TiaReflect.GetProp(group, "Groups") as IEnumerable;
            if (groups != null)
            {
                foreach (object g in groups)
                {
                    string gName = TiaReflect.GetStr(g, "Name");
                    string sub = string.IsNullOrEmpty(folder) ? gName : folder + "/" + gName;
                    WalkBlockGroup(g, sub, outList);
                }
            }
        }

        void WalkTypeGroup(object group, string folder, List<KeyValuePair<object, BlockEntry>> outList)
        {
            var types = TiaReflect.GetProp(group, "Types") as IEnumerable;
            if (types != null)
            {
                foreach (object t in types)
                {
                    outList.Add(new KeyValuePair<object, BlockEntry>(t, new BlockEntry
                    {
                        Name = TiaReflect.GetStr(t, "Name"),
                        Kind = "UDT",
                        Number = 0,
                        Language = "UDT",
                        Folder = folder,
                        Consistent = TiaReflect.GetBool(t, "IsConsistent"),
                        KnowHow = TiaReflect.GetBool(t, "IsKnowHowProtected"),
                        Modified = TiaReflect.GetIsoDate(t, "ModifiedDate"),
                        CodeModified = ""
                    }));
                }
            }
            var groups = TiaReflect.GetProp(group, "Groups") as IEnumerable;
            if (groups != null)
            {
                foreach (object g in groups)
                {
                    string gName = TiaReflect.GetStr(g, "Name");
                    string sub = string.IsNullOrEmpty(folder) ? gName : folder + "/" + gName;
                    WalkTypeGroup(g, sub, outList);
                }
            }
        }

        public List<BlockEntry> ListBlocks(string program)
        {
            object plc = PickPlc(program);
            var all = new List<KeyValuePair<object, BlockEntry>>();
            object bg = TiaReflect.GetProp(plc, "BlockGroup");
            if (bg != null) WalkBlockGroup(bg, "", all);
            object tg = TiaReflect.GetProp(plc, "TypeGroup");
            if (tg != null) WalkTypeGroup(tg, "", all);
            return all.Select(kv => kv.Value).ToList();
        }

        static MethodInfo FindGenerateSource(object extGroup, out Type elemType)
        {
            elemType = null;
            foreach (var m in extGroup.GetType().GetMethods())
            {
                if (m.Name != "GenerateSource") continue;
                var ps = m.GetParameters();
                if (ps.Length != 3) continue;
                if (ps[0].ParameterType.IsGenericType)
                {
                    elemType = ps[0].ParameterType.GetGenericArguments()[0];
                    return m;
                }
            }
            return null;
        }

        public List<ExportOutcome> ExportBlocks(string program, List<string> names, string dir, Action<int, int, string> onProgress)
        {
            object plc = PickPlc(program);
            var all = new List<KeyValuePair<object, BlockEntry>>();
            object bg = TiaReflect.GetProp(plc, "BlockGroup");
            if (bg != null) WalkBlockGroup(bg, "", all);
            object tg = TiaReflect.GetProp(plc, "TypeGroup");
            if (tg != null) WalkTypeGroup(tg, "", all);

            var extGroup = TiaReflect.GetProp(plc, "ExternalSourceGroup");
            MethodInfo genMethod = FindGenerateSource(extGroup, out Type genElemType);
            var genOptsType = TiaType("Siemens.Engineering.SW.ExternalSources.GenerateOptions");
            object genOptsNone = Enum.Parse(genOptsType, "None");
            var expOptsType = TiaType("Siemens.Engineering.ExportOptions");
            object expOptsDefault = Enum.Parse(expOptsType, "WithDefaults");

            var results = new List<ExportOutcome>();
            var usedFiles = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

            var work = new List<KeyValuePair<object, BlockEntry>>();
            if (names == null || names.Count == 0)
            {
                work.AddRange(all);
            }
            else
            {
                foreach (string reqName in names)
                {
                    var wanted = BlockLookup.Match(all.Select(kv => kv.Value), reqName);
                    var matches = all.Where(kv => wanted.Contains(kv.Value)).ToList();
                    if (matches.Count == 0)
                        results.Add(new ExportOutcome { Name = reqName, Error = "not found" });
                    else
                        work.AddRange(matches);
                }
            }

            int total = work.Count;
            int done = 0;
            foreach (var kv in work)
            {
                var entry = kv.Value;
                done++;
                if (entry.KnowHow)
                {
                    results.Add(new ExportOutcome { Name = entry.Name, Kind = entry.Kind, KnowHow = true, Error = "know-how protected" });
                    onProgress?.Invoke(done, total, entry.Name);
                    continue;
                }
                string ext = entry.Language == "SCL" ? ".scl"
                    : entry.Language == "DB" ? ".db"
                    : entry.Language == "STL" ? ".awl"
                    : entry.Language == "UDT" ? ".udt"
                    : ".xml";
                try
                {
                    string outPath = ExportPaths.PickUniquePath(dir, entry.Name, ext, usedFiles);
                    if (ext == ".xml")
                    {
                        var expMethod = kv.Key.GetType().GetMethod("Export", new[] { typeof(FileInfo), expOptsType });
                        if (expMethod == null) throw new InvalidOperationException("Export method not found for " + entry.Kind);
                        expMethod.Invoke(kv.Key, new object[] { new FileInfo(outPath), expOptsDefault });
                    }
                    else
                    {
                        if (genMethod == null) throw new InvalidOperationException("GenerateSource method not found");
                        var arr = Array.CreateInstance(genElemType, 1);
                        arr.SetValue(kv.Key, 0);
                        genMethod.Invoke(extGroup, new object[] { arr, new FileInfo(outPath), genOptsNone });
                    }
                    results.Add(new ExportOutcome { Name = entry.Name, Kind = entry.Kind, OkFile = outPath });
                }
                catch (TargetInvocationException tie)
                {
                    var inner = tie.InnerException ?? tie;
                    results.Add(new ExportOutcome { Name = entry.Name, Kind = entry.Kind, Error = inner.Message.Replace("\r\n", " | ").Replace("\n", " | ") });
                }
                catch (Exception ex)
                {
                    results.Add(new ExportOutcome { Name = entry.Name, Kind = entry.Kind, Error = ex.Message });
                }
                onProgress?.Invoke(done, total, entry.Name);
            }
            return results;
        }

        public CreateResult CreateProject(
            string dir,
            string name,
            string device,
            List<CreateFileInput> files,
            Action<int, int, string> onProgress,
            List<BlockRename> renames = null)
        {
            return ProjectWriter.CreateProject(this, _portal, dir, name, device, files, new List<TagInput>(), renames, onProgress);
        }

        public CreateResult CreateProjectWithTags(
            string dir,
            string name,
            string device,
            List<CreateFileInput> files,
            List<TagInput> tags,
            Action<int, int, string> onProgress,
            List<BlockRename> renames = null,
            List<TechObjectInput> techObjects = null,
            List<ObAttributeInput> obAttributes = null,
            List<TechParamInput> techParams = null)
        {
            return ProjectWriter.CreateProject(this, _portal, dir, name, device, files, tags, renames, onProgress, techObjects, obAttributes, techParams);
        }

        public List<BlockRenameOutcome> RenameBlocks(object plc, List<BlockRename> renames, Action<int, int, string> onProgress)
        {
            return ProjectWriter.RenameBlocks(plc, renames, onProgress);
        }

        public void Dispose()
        {
            if (_portal is IDisposable d) d.Dispose();
            _portal = null;
        }
    }
}
