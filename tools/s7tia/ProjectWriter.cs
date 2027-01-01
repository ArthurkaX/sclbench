using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;

namespace S7Tia
{
    /// <summary>
    /// The ONLY file in s7tia allowed to mutate a TIA Portal project
    /// (Create, CreateFromFile, CreateWithItem, Delete, GenerateBlocksFromSource,
    /// Import, Compile, Save, activating project languages in ActiveLanguages,
    /// setting OB attributes CyclicTime/PhaseOffset/PriorityNumber via SetAttribute,
    /// setting technology object parameters via Parameters.Find(name).Value,
    /// and setting PlcBlock.Name to a block's symbol name
    /// after the import). Closing, CPU links, transfers, and every other attribute
    /// write stay forbidden.
    /// </summary>
    internal static class ProjectWriter
    {
        public static CreateResult CreateProject(
            ITiaBackend backend,
            object portal,
            string dir,
            string name,
            string device,
            List<CreateFileInput> files,
            List<TagInput> tags,
            List<BlockRename> renames,
            Action<int, int, string> onProgress,
            List<TechObjectInput> techObjects = null,
            List<ObAttributeInput> obAttributes = null,
            List<TechParamInput> techParams = null)
        {
            if (portal == null)
                throw new InvalidOperationException("not attached to a TIA Portal process");

            var projects = TiaReflect.GetProp(portal, "Projects");
            int openCount = 0;
            if (projects is IEnumerable projEnum)
            {
                foreach (var _ in projEnum) openCount++;
            }
            CreatePlan.ValidatePreflight(openCount, dir, name, device, files);

            var result = new CreateResult();
            object project = null;
            try
            {
                Directory.CreateDirectory(dir);
                var createMi = projects.GetType().GetMethod("Create", new[] { typeof(DirectoryInfo), typeof(string) });
                if (createMi == null)
                    throw new InvalidOperationException("Projects.Create(DirectoryInfo, string) not found");
                project = createMi.Invoke(projects, new object[] { new DirectoryInfo(dir), name });
                result.ProjectPath = TiaReflect.GetStr(project, "Path");

                string orderId = device.StartsWith("OrderNumber:", StringComparison.OrdinalIgnoreCase)
                    ? device
                    : "OrderNumber:" + device;
                var devices = TiaReflect.GetProp(project, "Devices");
                var addDevMi = devices.GetType().GetMethod("CreateWithItem", new[] { typeof(string), typeof(string), typeof(string) });
                if (addDevMi == null)
                    throw new InvalidOperationException("Devices.CreateWithItem(string, string, string) not found");
                addDevMi.Invoke(devices, new object[] { orderId, "PLC", "Station" });

                // Scope PLC lookup strictly to the project we just created, never other open projects.
                var plcEntry = backend.FindPlcsInProject(project).FirstOrDefault();
                object plc = plcEntry.Key;
                if (plc == null)
                    throw new InvalidOperationException("no PlcSoftware found on newly created device " + orderId);

                // Delete only the default Main OB that TIA itself just made.
                var blockGroup = TiaReflect.GetProp(plc, "BlockGroup");
                var blocks = TiaReflect.GetProp(blockGroup, "Blocks") as IEnumerable;
                if (blocks != null)
                {
                    var toDelete = new List<object>();
                    foreach (object b in blocks)
                    {
                        if (string.Equals(TiaReflect.GetStr(b, "Name"), "Main", StringComparison.OrdinalIgnoreCase))
                            toDelete.Add(b);
                    }
                    foreach (object b in toDelete)
                    {
                        var delMi = b.GetType().GetMethod("Delete", Type.EmptyTypes);
                        if (delMi != null) delMi.Invoke(b, null);
                    }
                }

                Action<string> logLanguage = line =>
                {
                    if (!string.IsNullOrEmpty(line)) result.Languages.Add(line);
                };
                ActivateLanguages(project, ProjectCultures.CollectFromFiles(files, logLanguage), logLanguage);
                CreateTagTable(plc, tags, result);
                CreateTechObjects(plc, techObjects, result);

                object extSources = null;
                MethodInfo createSrcMi = null;
                var srcCache = new Dictionary<string, object>(StringComparer.OrdinalIgnoreCase);
                var srcNames = new List<string>();

                object blockGroupBlocks = null;
                object importOverride = null;
                MethodInfo importMi = null;

                bool projectClosed;
                int doneCount;
                // Set for the last round: TIA then keeps a block it cannot compile yet.
                object keepOnError = null;
                var keptBlocks = new Dictionary<string, List<object>>(StringComparer.OrdinalIgnoreCase);
                Func<CreateFileInput, string> importOne = entry =>
                {
                    try
                    {
                        if (CreatePlan.IsXmlFile(entry.Path))
                        {
                            if (importMi == null)
                            {
                                Type importOptsType = backend.TiaType("Siemens.Engineering.ImportOptions");
                                importOverride = Enum.Parse(importOptsType, "Override");
                                blockGroupBlocks = RequireProperty(blockGroup, "Blocks", "BlockGroup");
                                importMi = RequireMethod(blockGroupBlocks, "Import", "Blocks", typeof(FileInfo), importOptsType);
                            }
                            importMi.Invoke(blockGroupBlocks, new object[] { new FileInfo(entry.Path), importOverride });
                            return null;
                        }
                        if (createSrcMi == null)
                        {
                            var extGroup = TiaReflect.GetProp(plc, "ExternalSourceGroup");
                            extSources = TiaReflect.GetProp(extGroup, "ExternalSources");
                            createSrcMi = extSources.GetType().GetMethod("CreateFromFile", new[] { typeof(string), typeof(string) });
                            if (createSrcMi == null)
                                throw new InvalidOperationException("ExternalSources.CreateFromFile(string, string) not found");
                        }
                        if (!srcCache.TryGetValue(entry.Name, out object src))
                        {
                            string srcName = CreatePlan.SourceName(entry.Name, entry.Path, srcNames);
                            src = createSrcMi.Invoke(extSources, new object[] { srcName, entry.Path });
                            srcCache[entry.Name] = src;
                        }
                        if (keepOnError != null)
                        {
                            var keepMi = RequireMethod(src, "GenerateBlocksFromSource", "PlcExternalSource", keepOnError.GetType());
                            var made = keepMi.Invoke(src, new[] { keepOnError }) as IEnumerable;
                            var blocksMade = made == null ? new List<object>() : made.Cast<object>().ToList();
                            if (blocksMade.Count == 0) return "TIA Portal made no block of the source";
                            keptBlocks[entry.Name] = blocksMade;
                            return null;
                        }
                        var genMi = src.GetType().GetMethod("GenerateBlocksFromSource", Type.EmptyTypes);
                        if (genMi == null)
                            throw new InvalidOperationException("GenerateBlocksFromSource() not found");
                        genMi.Invoke(src, null);
                        return null;
                    }
                    catch (Exception ex) when (CreatePlan.IsDisposedException(ex))
                    {
                        throw new ProjectClosedException("project was closed in TIA Portal", ex);
                    }
                    catch (TargetInvocationException tie)
                    {
                        return (tie.InnerException ?? tie).Message;
                    }
                    catch (Exception ex)
                    {
                        return ex.Message;
                    }
                };
                result.Blocks = CreatePlan.ImportLoop(files, importOne, onProgress, out projectClosed, out doneCount);

                if (projectClosed)
                {
                    result.Error = CreatePlan.ProjectClosedError(doneCount, files.Count);
                    return result;
                }

                // Compile only the PLC belonging to our created project.
                Type compilableType = backend.TiaType("Siemens.Engineering.Compiler.ICompilable");
                var getSvcMi = plc.GetType().GetMethods()
                    .FirstOrDefault(m => m.Name == "GetService" && m.IsGenericMethodDefinition && m.GetParameters().Length == 0);
                // A compile that did not run must not read as one without errors.
                object compilable = getSvcMi == null ? null : getSvcMi.MakeGenericMethod(compilableType).Invoke(plc, null);
                var compileMi = compilable == null ? null : compilable.GetType().GetMethod("Compile", Type.EmptyTypes);
                if (compileMi == null)
                    throw new InvalidOperationException("ICompilable.Compile() not found: the blocks are not compiled and the project is not saved");
                // TIA refuses some sources ("Block could not be compiled", no line) while blocks they
                // use were never compiled, and takes the same sources after a compile.
                object compResult = compileMi.Invoke(compilable, null);
                for (int round = 1; round <= CreatePlan.MaxPasses; round++)
                {
                    var again = CreatePlan.Refused(files, result.Blocks);
                    if (again.Count == 0) break;
                    int had = files.Count - again.Count;
                    Action<int, int, string> progress = (n, _, block) => onProgress?.Invoke(had + n, files.Count, block);
                    var outcomes = CreatePlan.ImportLoop(again, importOne, progress, out projectClosed, out doneCount);
                    result.Blocks = CreatePlan.Merge(result.Blocks, outcomes);
                    if (projectClosed)
                    {
                        result.Error = CreatePlan.ProjectClosedError(had + doneCount, files.Count);
                        return result;
                    }
                    if (doneCount == 0) break;
                    compResult = compileMi.Invoke(compilable, null);
                }
                // An FB reading its own instance DB is refused every time by itself; kept with its
                // error, it compiles with the whole program.
                var refused = CreatePlan.Refused(files, result.Blocks)
                    .Where(f => !CreatePlan.IsXmlFile(f.Path))
                    .ToList();
                Type keepType = refused.Count == 0
                    ? null
                    : backend.OptionalTiaType("Siemens.Engineering.SW.ExternalSources.GenerateBlockOption");
                if (keepType != null && Enum.IsDefined(keepType, "KeepOnError"))
                {
                    keepOnError = Enum.Parse(keepType, "KeepOnError");
                    int had = files.Count - refused.Count;
                    Action<int, int, string> progress = (n, _, block) => onProgress?.Invoke(had + n, files.Count, block);
                    var kept = CreatePlan.ImportLoop(refused, importOne, progress, out projectClosed, out doneCount);
                    if (projectClosed)
                    {
                        result.Blocks = CreatePlan.Merge(result.Blocks, kept);
                        result.Error = CreatePlan.ProjectClosedError(had + doneCount, files.Count);
                        return result;
                    }
                    if (doneCount > 0) compResult = compileMi.Invoke(compilable, null);
                    kept = CreatePlan.JudgeKept(result.Blocks, kept,
                        n => keptBlocks.TryGetValue(n, out var made) && made.All(b => TiaReflect.GetBool(b, "IsConsistent")));
                    result.Blocks = CreatePlan.Merge(result.Blocks, kept);
                }
                // After import rounds, check whether TIA silently created an empty DB from a
                // .db source that declares its own members. The block stays in the project.
                CheckEmptyDbs(plc, files, result.Blocks);

                // After the last import round and compile, give the blocks their symbol names,
                // then set any requested OB attributes, then compile again so the references
                // TIA rewrote and the OB attributes are consistent before the save.
                // A name or attribute TIA refuses is reported; the block keeps its previous value.
                bool needRecompile = false;
                if (renames != null && renames.Count > 0)
                {
                    result.Renames = backend.RenameBlocks(plc, renames, onProgress);
                    if (result.Renames.Any(r => r.Ok))
                        needRecompile = true;
                }
                if (obAttributes != null && obAttributes.Count > 0)
                {
                    result.ObAttributes = SetObAttributes(plc, obAttributes, renames);
                    if (result.ObAttributes.Any(a => a.Ok && !a.Skipped))
                        needRecompile = true;
                }
                if (techParams != null && techParams.Count > 0)
                {
                    result.TechParams = ApplyTechParams(plc, techParams);
                    if (result.TechParams.Any(p => p.Ok && !p.Skipped))
                        needRecompile = true;
                }
                if (needRecompile)
                    compResult = compileMi.Invoke(compilable, null);
                result.CompileState = TiaReflect.GetStr(compResult, "State");
                result.Errors = TiaReflect.GetInt(compResult, "ErrorCount");
                result.Warnings = TiaReflect.GetInt(compResult, "WarningCount");
                CollectMessages(TiaReflect.GetProp(compResult, "Messages") as IEnumerable, result.Messages, "");

                // Save and leave open (never Close).
                var saveMi = project.GetType().GetMethod("Save", Type.EmptyTypes);
                if (saveMi == null)
                    throw new InvalidOperationException("Project.Save() not found: the project is not saved");
                saveMi.Invoke(project, null);
                return result;
            }
            catch (Exception ex) when (CreatePlan.IsDisposedException(ex))
            {
                int doneOk = result.Blocks == null ? 0 : result.Blocks.Count(b => b.Ok);
                result.Error = CreatePlan.ProjectClosedError(doneOk, files.Count);
                return result;
            }
            catch (TargetInvocationException tie)
            {
                result.Error = CreatePlan.OneLine((tie.InnerException ?? tie).Message);
                return result;
            }
            catch (Exception ex)
            {
                result.Error = CreatePlan.OneLine(ex.Message);
                return result;
            }
        }

        /// <summary>
        /// Sets PlcBlock.Name for every block of the created PLC whose current
        /// name (or kind and number) matches. This property write is the one
        /// attribute write allowed here; every other stays forbidden. A refused
        /// name is an outcome, never an error that stops the create.
        /// </summary>
        internal static List<BlockRenameOutcome> RenameBlocks(
            object plc,
            List<BlockRename> renames,
            Action<int, int, string> onProgress)
        {
            var outcomes = new List<BlockRenameOutcome>();
            if (renames == null || renames.Count == 0) return outcomes;
            var blocks = new List<object>();
            object blockGroup = TiaReflect.GetProp(plc, "BlockGroup");
            if (blockGroup != null) WalkBlocks(blockGroup, blocks);
            int done = 0;
            foreach (var r in renames)
            {
                done++;
                string blockKey = (r.Block ?? "").Trim();
                string newName = (r.Name ?? "").Trim();
                var outcome = new BlockRenameOutcome { Block = blockKey, Name = newName };
                object target = FindBlock(blocks, blockKey);
                if (target == null)
                {
                    outcome.Error = "block not found in the project";
                }
                else if (newName.Length == 0)
                {
                    outcome.Error = "empty name";
                }
                else
                {
                    try
                    {
                        var prop = target.GetType().GetProperty("Name", BindingFlags.Public | BindingFlags.Instance);
                        if (prop == null || !prop.CanWrite)
                            throw new InvalidOperationException("PlcBlock.Name is not writable");
                        prop.SetValue(target, newName, null);
                        outcome.Ok = true;
                    }
                    catch (Exception ex)
                    {
                        outcome.Error = CreatePlan.OneLine(Unwrap(ex).Message);
                    }
                }
                outcomes.Add(outcome);
                onProgress?.Invoke(done, renames.Count, blockKey);
            }
            return outcomes;
        }

        /// <summary>
        /// Sets CyclicTime, PhaseOffset, and PriorityNumber on the requested OBs
        /// through Openness GetAttribute/SetAttribute. Values already equal are
        /// skipped; written values are read back and compared. Every refusal,
        /// missing attribute, or read-only attribute is recorded and does not
        /// stop the create.
        /// </summary>
        internal static List<ObAttributeOutcome> SetObAttributes(
            object plc,
            List<ObAttributeInput> inputs,
            List<BlockRename> renames = null)
        {
            var outcomes = new List<ObAttributeOutcome>();
            if (inputs == null || inputs.Count == 0) return outcomes;
            var blocks = new List<object>();
            object blockGroup = TiaReflect.GetProp(plc, "BlockGroup");
            if (blockGroup != null) WalkBlocks(blockGroup, blocks);

            foreach (var input in inputs)
            {
                string key = (input.Block ?? "").Trim();
                object target = FindObTarget(blocks, key, renames);
                if (input.CycleUs.HasValue)
                    outcomes.Add(ApplyObAttribute(target, key, "CyclicTime", input.CycleUs.Value));
                if (input.PhaseUs.HasValue)
                    outcomes.Add(ApplyObAttribute(target, key, "PhaseOffset", input.PhaseUs.Value));
                if (input.Priority.HasValue)
                    outcomes.Add(ApplyObAttribute(target, key, "PriorityNumber", input.Priority.Value));
            }
            return outcomes;
        }

        static object FindObTarget(List<object> blocks, string key, List<BlockRename> renames)
        {
            object target = FindBlock(blocks, key);
            if (target != null || renames == null) return target;
            var rename = renames.FirstOrDefault(r =>
                string.Equals((r.Block ?? "").Trim(), key, StringComparison.OrdinalIgnoreCase));
            if (rename == null) return null;
            return FindBlock(blocks, (rename.Name ?? "").Trim());
        }

        static ObAttributeOutcome ApplyObAttribute(object target, string block, string attrName, long wanted)
        {
            var outcome = new ObAttributeOutcome { Block = block, Attribute = attrName, Value = wanted };
            if (target == null)
            {
                outcome.Error = "block not found in the project";
                return outcome;
            }
            var getMi = target.GetType().GetMethod("GetAttribute", new[] { typeof(string) });
            if (getMi == null)
            {
                outcome.Error = "GetAttribute(string) not found";
                return outcome;
            }
            object current;
            try
            {
                current = getMi.Invoke(target, new object[] { attrName });
            }
            catch (Exception ex)
            {
                outcome.Error = CreatePlan.OneLine(Unwrap(ex).Message);
                return outcome;
            }
            if (current == null)
            {
                outcome.Error = "attribute not present";
                return outcome;
            }
            long currentVal;
            try
            {
                currentVal = Convert.ToInt64(current, CultureInfo.InvariantCulture);
            }
            catch (Exception ex)
            {
                outcome.Error = "unexpected attribute value type " + current.GetType().Name + ": " + CreatePlan.OneLine(ex.Message);
                return outcome;
            }
            if (currentVal == wanted)
            {
                outcome.Ok = true;
                outcome.Skipped = true;
                return outcome;
            }
            var setMi = target.GetType().GetMethod("SetAttribute", new[] { typeof(string), typeof(object) });
            if (setMi == null)
            {
                outcome.Error = "SetAttribute(string, object) not found";
                return outcome;
            }
            try
            {
                object typed = Convert.ChangeType(wanted, current.GetType(), CultureInfo.InvariantCulture);
                setMi.Invoke(target, new[] { attrName, typed });
            }
            catch (Exception ex)
            {
                outcome.Error = CreatePlan.OneLine(Unwrap(ex).Message);
                return outcome;
            }
            try
            {
                object after = getMi.Invoke(target, new object[] { attrName });
                long afterVal = Convert.ToInt64(after, CultureInfo.InvariantCulture);
                if (afterVal != wanted)
                {
                    outcome.Error = "read back " + afterVal + ", wanted " + wanted;
                    return outcome;
                }
            }
            catch (Exception ex)
            {
                outcome.Error = "read back failed: " + CreatePlan.OneLine(Unwrap(ex).Message);
                return outcome;
            }
            outcome.Ok = true;
            return outcome;
        }

        internal const string EmptyDbError =
            "TIA Portal made the data block empty: a declaration in its source was not read";

        /// <summary>
        /// Checks generated `.db` blocks whose source declares its own top-level members.
        /// If `Interface.Members` is readable and empty, marks the block failed while leaving
        /// it in the project. Unreadable `Interface`/`Members` causes no false failure.
        /// </summary>
        internal static void CheckEmptyDbs(
            object plc,
            List<CreateFileInput> files,
            List<CreateBlockOutcome> outcomes)
        {
            if (plc == null || files == null || outcomes == null) return;
            var blocks = new List<object>();
            object blockGroup = TiaReflect.GetProp(plc, "BlockGroup");
            if (blockGroup == null) return;
            WalkBlocks(blockGroup, blocks);

            // The order file may name a block twice; that must not stop the create after the import.
            var byName = new Dictionary<string, CreateBlockOutcome>(StringComparer.OrdinalIgnoreCase);
            foreach (var o in outcomes) byName[o.Name ?? ""] = o;
            foreach (var entry in files)
            {
                if (entry == null || !DbSourceScan.IsDbFile(entry.Path)) continue;
                if (!byName.TryGetValue(entry.Name, out var outcome) || !outcome.Ok) continue;
                if (!DbSourceScan.HasOwnMembers(entry.Path)) continue;

                object target = FindBlock(blocks, entry.Name);
                if (target == null) continue;
                if (TryReadMemberCount(target, out int count) && count == 0)
                {
                    outcome.Ok = false;
                    outcome.Error = EmptyDbError;
                }
            }
        }

        static bool TryReadMemberCount(object block, out int count)
        {
            count = 0;
            try
            {
                object iface = TiaReflect.GetProp(block, "Interface");
                if (iface == null) return false;
                object members = TiaReflect.GetProp(iface, "Members");
                if (!(members is IEnumerable list)) return false;
                foreach (var _ in list) count++;
                return true;
            }
            catch
            {
                return false;
            }
        }

        static void WalkBlocks(object group, List<object> outList)
        {
            var blocks = TiaReflect.GetProp(group, "Blocks") as IEnumerable;
            if (blocks != null)
            {
                foreach (object b in blocks) outList.Add(b);
            }
            var groups = TiaReflect.GetProp(group, "Groups") as IEnumerable;
            if (groups != null)
            {
                foreach (object g in groups) WalkBlocks(g, outList);
            }
        }

        static object FindBlock(List<object> blocks, string key)
        {
            foreach (object b in blocks)
            {
                if (string.Equals(TiaReflect.GetStr(b, "Name"), key, StringComparison.OrdinalIgnoreCase))
                    return b;
            }
            int split = 0;
            while (split < key.Length && char.IsLetter(key[split])) split++;
            if (split == 0 || split == key.Length) return null;
            string prefix = key.Substring(0, split).ToUpperInvariant();
            int number;
            if (!int.TryParse(key.Substring(split), out number)) return null;
            foreach (object b in blocks)
            {
                if (TiaReflect.GetInt(b, "Number") != number) continue;
                string kind = b.GetType().Name.ToUpperInvariant();
                if (kind.StartsWith(prefix, StringComparison.Ordinal)) return b;
            }
            return null;
        }

        const string TagTableName = "sclbench";

        /// <summary>
        /// Activates any project language referenced by the pack's XML files that
        /// is not yet in LanguageSettings.ActiveLanguages. Editing and reference
        /// languages are left as they are. Unknown or unavailable cultures are
        /// logged and skipped so the import reports its own error.
        /// </summary>
        internal static void ActivateLanguages(object project, List<string> cultures, Action<string> log = null)
        {
            if (cultures == null || cultures.Count == 0) return;
            if (log == null) log = Console.Error.WriteLine;

            object settings = TiaReflect.GetProp(project, "LanguageSettings");
            if (settings == null)
            {
                log("LANGUAGE   LanguageSettings not available; leaving project languages as they are");
                return;
            }
            object allLanguages = TiaReflect.GetProp(settings, "Languages");
            object activeLanguages = TiaReflect.GetProp(settings, "ActiveLanguages");
            if (allLanguages == null || activeLanguages == null)
            {
                log("LANGUAGE   LanguageSettings.Languages/ActiveLanguages not available; leaving project languages as they are");
                return;
            }

            var active = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            if (activeLanguages is IEnumerable activeEnum)
            {
                foreach (object item in activeEnum)
                {
                    string name = ProjectCultures.CultureNameOf(item);
                    if (!string.IsNullOrEmpty(name)) active.Add(name);
                }
            }

            MethodInfo findMi = allLanguages.GetType().GetMethod(
                "Find",
                BindingFlags.Public | BindingFlags.Instance,
                null,
                new[] { typeof(CultureInfo) },
                null);
            if (findMi == null)
            {
                log("LANGUAGE   Languages.Find(CultureInfo) not found; leaving project languages as they are");
                return;
            }

            foreach (string raw in cultures)
            {
                string requested = (raw ?? "").Trim();
                if (requested.Length == 0) continue;

                CultureInfo ci;
                try
                {
                    ci = CultureInfo.GetCultureInfo(requested);
                }
                catch (CultureNotFoundException)
                {
                    log("LANGUAGE   " + requested + " unknown culture");
                    continue;
                }

                if (active.Contains(requested) || active.Contains(ci.Name))
                    continue;

                object lang;
                try
                {
                    lang = findMi.Invoke(allLanguages, new object[] { ci });
                }
                catch (Exception ex)
                {
                    log("LANGUAGE   " + ci.Name + " lookup failed: " + CreatePlan.OneLine(Unwrap(ex).Message));
                    continue;
                }
                if (lang == null)
                {
                    log("LANGUAGE   " + ci.Name + " not offered by TIA");
                    continue;
                }

                MethodInfo addMi = activeLanguages.GetType().GetMethods(BindingFlags.Public | BindingFlags.Instance)
                    .FirstOrDefault(m =>
                        m.Name == "Add" &&
                        m.GetParameters().Length == 1 &&
                        m.GetParameters()[0].ParameterType.IsAssignableFrom(lang.GetType()));
                if (addMi == null)
                {
                    log("LANGUAGE   " + ci.Name + " cannot add: ActiveLanguages.Add not found");
                    return;
                }

                try
                {
                    addMi.Invoke(activeLanguages, new[] { lang });
                    active.Add(ci.Name);
                    active.Add(requested);
                    log("LANGUAGE   " + ci.Name + " added");
                }
                catch (Exception ex)
                {
                    log("LANGUAGE   " + ci.Name + " could not be added: " + CreatePlan.OneLine(Unwrap(ex).Message));
                }
            }
        }

        static object RequireProperty(object target, string name, string owner)
        {
            if (target == null)
                throw new InvalidOperationException(owner + " is null");
            var prop = target.GetType().GetProperty(name, BindingFlags.Public | BindingFlags.Instance);
            if (prop == null)
                throw new InvalidOperationException(owner + "." + name + " property not found");
            return prop.GetValue(target, null);
        }

        static MethodInfo RequireMethod(object target, string name, string owner, params Type[] parameters)
        {
            if (target == null)
                throw new InvalidOperationException(owner + " is null");
            var method = target.GetType().GetMethod(
                name,
                BindingFlags.Public | BindingFlags.Instance,
                null,
                parameters,
                null);
            if (method == null)
                throw new InvalidOperationException(
                    owner + "." + name + "(" + string.Join(", ", parameters.Select(t => t.Name)) + ") method not found");
            return method;
        }

        static Exception Unwrap(Exception ex)
        {
            while (ex is TargetInvocationException tie && tie.InnerException != null)
                ex = tie.InnerException;
            return ex;
        }

        static void AddTagFailure(CreateResult result, TagInput tag, string why)
        {
            result.TagsFailed++;
            result.TagFailures.Add(new TagFailure
            {
                Name = tag.Name ?? "",
                Error = CreatePlan.OneLine(why)
            });
        }

        static void AddCommentFailure(CreateResult result, TagInput tag, string why)
        {
            result.TagCommentFailures.Add(new TagFailure
            {
                Name = tag.Name ?? "",
                Error = CreatePlan.OneLine(why)
            });
        }

        /// <summary>
        /// Creates the tag table through the V18 Openness API, checked by
        /// reflection before each call: PlcSoftware.TagTableGroup.TagTables.Create,
        /// TagTable.Tags.Create(name, dataTypeName, logicalAddress).
        /// </summary>
        static void CreateTagTable(object plc, List<TagInput> tags, CreateResult result)
        {
            if (tags == null || tags.Count == 0) return;
            result.Tags = tags.Count;

            object table;
            try
            {
                object group = RequireProperty(plc, "TagTableGroup", "PlcSoftware");
                object tables = RequireProperty(group, "TagTables", "TagTableGroup");
                MethodInfo createTable = RequireMethod(tables, "Create", "TagTables", typeof(string));
                table = createTable.Invoke(tables, new object[] { TagTableName });
                if (table == null)
                    throw new InvalidOperationException("TagTables.Create returned null");
            }
            catch (Exception ex)
            {
                string why = "tag table " + TagTableName + ": " + CreatePlan.OneLine(Unwrap(ex).Message);
                foreach (var tag in tags) AddTagFailure(result, tag, why);
                return;
            }

            object tableTags;
            MethodInfo createTag;
            try
            {
                tableTags = RequireProperty(table, "Tags", "TagTable");
                createTag = RequireMethod(
                    tableTags,
                    "Create",
                    "Tags",
                    typeof(string),
                    typeof(string),
                    typeof(string));
            }
            catch (Exception ex)
            {
                string why = "tag table " + TagTableName + ": " + CreatePlan.OneLine(Unwrap(ex).Message);
                foreach (var tag in tags) AddTagFailure(result, tag, why);
                return;
            }

            foreach (var tag in tags)
            {
                object created;
                try
                {
                    created = CreateOneTag(createTag, tableTags, tag);
                }
                catch (Exception ex)
                {
                    AddTagFailure(result, tag, Unwrap(ex).Message);
                    continue;
                }
                try
                {
                    TagCommentWriter.Set(created, tag.Comment);
                }
                catch (Exception ex)
                {
                    AddCommentFailure(result, tag, Unwrap(ex).Message);
                }
            }
        }

        /// <summary>
        /// Creates technology objects through the V18 Openness API after the tags
        /// and before the first block: TechnologicalObjectGroup.TechnologicalObjects.Create(name, type, version),
        /// then optionally sets AutoNumber = false and Number = number.
        /// A failing object or refused number is recorded and does not stop the rest.
        /// </summary>
        static void CreateTechObjects(object plc, List<TechObjectInput> techObjects, CreateResult result)
        {
            if (techObjects == null || techObjects.Count == 0) return;

            object toComp;
            MethodInfo createTo;
            try
            {
                object group = RequireProperty(plc, "TechnologicalObjectGroup", "PlcSoftware");
                toComp = RequireProperty(group, "TechnologicalObjects", "TechnologicalObjectGroup");
                createTo = RequireMethod(
                    toComp,
                    "Create",
                    "TechnologicalObjects",
                    typeof(string),
                    typeof(string),
                    typeof(Version));
            }
            catch (Exception ex)
            {
                string why = CreatePlan.OneLine(Unwrap(ex).Message);
                foreach (var obj in techObjects)
                {
                    result.TechObjects.Add(new TechObjectOutcome
                    {
                        Name = obj.Name ?? "",
                        Type = obj.Type ?? "",
                        Version = obj.Version ?? "",
                        Number = obj.Number,
                        Ok = false,
                        Error = why
                    });
                }
                return;
            }

            foreach (var obj in techObjects)
            {
                var outcome = new TechObjectOutcome
                {
                    Name = obj.Name ?? "",
                    Type = obj.Type ?? "",
                    Version = obj.Version ?? "",
                    Number = obj.Number
                };
                Version ver;
                if (!Version.TryParse(outcome.Version, out ver))
                {
                    outcome.Error = "invalid version: " + outcome.Version;
                    result.TechObjects.Add(outcome);
                    continue;
                }
                object created;
                try
                {
                    created = createTo.Invoke(toComp, new object[] { outcome.Name, outcome.Type, ver });
                    if (created == null)
                        throw new InvalidOperationException("TechnologicalObjects.Create returned null");
                    outcome.Ok = true;
                }
                catch (Exception ex)
                {
                    outcome.Error = CreatePlan.OneLine(Unwrap(ex).Message);
                    result.TechObjects.Add(outcome);
                    continue;
                }
                if (obj.Number.HasValue)
                {
                    try
                    {
                        SetWritableProperty(created, "AutoNumber", false, "TechnologicalInstanceDB");
                        SetWritableProperty(created, "Number", obj.Number.Value, "TechnologicalInstanceDB");
                    }
                    catch (Exception ex)
                    {
                        outcome.NumberError = CreatePlan.OneLine(Unwrap(ex).Message);
                    }
                }
                result.TechObjects.Add(outcome);
            }
        }

        /// <summary>
        /// Sets technology object parameters via Parameters.Find(name).Value.
        /// DynamicLimits.* runs before DynamicDefaults.* and refused rows are
        /// retried once after the first pass. Equal values are skipped; written
        /// values are read back and compared (relative tolerance for floating point).
        /// </summary>
        internal static List<TechParamOutcome> ApplyTechParams(object plc, List<TechParamInput> inputs)
        {
            var outcomes = new List<TechParamOutcome>();
            if (inputs == null || inputs.Count == 0) return outcomes;

            var byName = new Dictionary<string, object>(StringComparer.OrdinalIgnoreCase);
            object toGroup = TiaReflect.GetProp(plc, "TechnologicalObjectGroup");
            if (TiaReflect.GetProp(toGroup, "TechnologicalObjects") is IEnumerable toEnum)
            {
                foreach (object to in toEnum)
                {
                    string n = TiaReflect.GetStr(to, "Name");
                    if (!string.IsNullOrEmpty(n) && !byName.ContainsKey(n))
                        byName[n] = to;
                }
            }

            var ordered = inputs
                .OrderBy(p => TechParamOrderKey(p.Name))
                .ToList();

            var firstPass = ordered.Select(p => ApplyOneTechParam(byName, p)).ToList();
            for (int i = 0; i < firstPass.Count; i++)
            {
                if (!firstPass[i].Ok)
                    firstPass[i] = ApplyOneTechParam(byName, ordered[i]);
            }
            outcomes.AddRange(firstPass);
            return outcomes;
        }

        static int TechParamOrderKey(string name)
        {
            if (name == null) return 2;
            if (name.StartsWith("DynamicLimits.", StringComparison.OrdinalIgnoreCase)) return 0;
            if (name.StartsWith("DynamicDefaults.", StringComparison.OrdinalIgnoreCase)) return 2;
            return 1;
        }

        static TechParamOutcome ApplyOneTechParam(Dictionary<string, object> tos, TechParamInput input)
        {
            var outcome = new TechParamOutcome
            {
                Object = input.Object ?? "",
                Name = input.Name ?? "",
                Value = input.Value ?? ""
            };
            if (!tos.TryGetValue(outcome.Object, out object to))
            {
                outcome.Error = "technology object not found";
                return outcome;
            }
            object parameters = TiaReflect.GetProp(to, "Parameters");
            if (parameters == null)
            {
                outcome.Error = "Parameters property not found";
                return outcome;
            }
            MethodInfo findMi = parameters.GetType().GetMethod("Find", new[] { typeof(string) });
            if (findMi == null)
            {
                outcome.Error = "Parameters.Find(string) not found";
                return outcome;
            }
            object param;
            try
            {
                param = findMi.Invoke(parameters, new object[] { outcome.Name });
            }
            catch (Exception ex)
            {
                outcome.Error = CreatePlan.OneLine(Unwrap(ex).Message);
                return outcome;
            }
            if (param == null)
            {
                outcome.Error = "parameter not found";
                return outcome;
            }
            var valueProp = param.GetType().GetProperty("Value", BindingFlags.Public | BindingFlags.Instance);
            if (valueProp == null)
            {
                outcome.Error = "parameter Value property not found";
                return outcome;
            }
            object current;
            try
            {
                current = valueProp.GetValue(param, null);
            }
            catch (Exception ex)
            {
                outcome.Error = CreatePlan.OneLine(Unwrap(ex).Message);
                return outcome;
            }
            if (current == null)
            {
                outcome.Error = "current Value is null";
                return outcome;
            }
            object wanted;
            try
            {
                wanted = ConvertParamValue(outcome.Value, current.GetType());
            }
            catch (Exception ex)
            {
                outcome.Error = "cannot convert value to " + current.GetType().Name + ": " + CreatePlan.OneLine(ex.Message);
                return outcome;
            }
            if (ParamValuesEqual(current, wanted))
            {
                outcome.Ok = true;
                outcome.Skipped = true;
                return outcome;
            }
            if (!valueProp.CanWrite)
            {
                outcome.Error = "parameter Value is read-only";
                return outcome;
            }
            try
            {
                valueProp.SetValue(param, wanted, null);
            }
            catch (Exception ex)
            {
                outcome.Error = CreatePlan.OneLine(Unwrap(ex).Message);
                return outcome;
            }
            try
            {
                object after = valueProp.GetValue(param, null);
                if (!ParamValuesEqual(after, wanted))
                {
                    outcome.Error = "read back " + Convert.ToString(after, CultureInfo.InvariantCulture) + ", wanted " + outcome.Value;
                    return outcome;
                }
            }
            catch (Exception ex)
            {
                outcome.Error = "read back failed: " + CreatePlan.OneLine(Unwrap(ex).Message);
                return outcome;
            }
            outcome.Ok = true;
            return outcome;
        }

        static object ConvertParamValue(string text, Type targetType)
        {
            if (targetType == typeof(bool))
            {
                if (bool.TryParse(text, out bool b)) return b;
                if (text == "1") return true;
                if (text == "0") return false;
            }
            return Convert.ChangeType(text, targetType, CultureInfo.InvariantCulture);
        }

        static bool ParamValuesEqual(object a, object b)
        {
            if (a == null || b == null) return false;
            if (a is double || a is float || b is double || b is float)
            {
                double da = Convert.ToDouble(a, CultureInfo.InvariantCulture);
                double db = Convert.ToDouble(b, CultureInfo.InvariantCulture);
                double scale = Math.Max(1.0, Math.Max(Math.Abs(da), Math.Abs(db)));
                return Math.Abs(da - db) <= 1e-9 * scale;
            }
            return Equals(a, b);
        }

        static void SetWritableProperty(object target, string name, object value, string owner)
        {
            var pi = target.GetType().GetProperty(name, BindingFlags.Public | BindingFlags.Instance);
            if (pi == null || !pi.CanWrite)
                throw new InvalidOperationException(owner + "." + name + " is not writable");
            pi.SetValue(target, value, null);
        }

        static object CreateOneTag(MethodInfo createTag, object tableTags, TagInput tag)
        {
            string address = tag.Address ?? "";
            Exception first = null;
            try
            {
                return createTag.Invoke(tableTags, new object[] { tag.Name, tag.DataType, address });
            }
            catch (Exception ex)
            {
                first = Unwrap(ex);
            }
            string alternate = address.StartsWith("%", StringComparison.Ordinal)
                ? address.Substring(1)
                : "%" + address;
            if (alternate.Length > 0 && !string.Equals(alternate, address, StringComparison.Ordinal))
            {
                try
                {
                    return createTag.Invoke(tableTags, new object[] { tag.Name, tag.DataType, alternate });
                }
                catch (Exception)
                {
                    // Report the failure of the address as the build wrote it.
                }
            }
            throw first;
        }

        static void CollectMessages(IEnumerable messages, List<CompileMessage> outList, string block)
        {
            if (messages == null) return;
            foreach (object m in messages)
            {
                string ownPath = TiaReflect.GetStr(m, "Path");
                if (TiaReflect.GetInt(m, "ErrorCount") > 0)
                {
                    string desc = TiaReflect.GetStr(m, "Description");
                    if (!string.IsNullOrEmpty(desc))
                        outList.Add(new CompileMessage
                        {
                            Path = CompileMessagePaths.Combine(block, ownPath),
                            Description = CreatePlan.OneLine(desc)
                        });
                }
                CollectMessages(
                    TiaReflect.GetProp(m, "Messages") as IEnumerable,
                    outList,
                    CompileMessagePaths.Inherit(block, ownPath));
            }
        }
    }
}
