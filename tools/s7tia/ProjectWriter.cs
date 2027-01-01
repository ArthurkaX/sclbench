using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;

namespace S7Tia
{
    /// <summary>
    /// The ONLY file in s7tia allowed to mutate a TIA Portal project
    /// (Create, CreateFromFile, CreateWithItem, Delete, GenerateBlocksFromSource,
    /// Compile, Save). Closing, CPU links, transfers, and attribute writes stay forbidden.
    /// </summary>
    internal static class ProjectWriter
    {
        public static CreateResult CreateProject(
            OpennessBackend backend,
            object portal,
            string dir,
            string name,
            string device,
            List<CreateFileInput> files,
            List<TagInput> tags,
            Action<int, int, string> onProgress)
        {
            if (portal == null)
                throw new InvalidOperationException("not attached to a TIA Portal process");

            var projects = OpennessBackend.GetProp(portal, "Projects");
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
                result.ProjectPath = OpennessBackend.GetStr(project, "Path");

                string orderId = device.StartsWith("OrderNumber:", StringComparison.OrdinalIgnoreCase)
                    ? device
                    : "OrderNumber:" + device;
                var devices = OpennessBackend.GetProp(project, "Devices");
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
                var blockGroup = OpennessBackend.GetProp(plc, "BlockGroup");
                var blocks = OpennessBackend.GetProp(blockGroup, "Blocks") as IEnumerable;
                if (blocks != null)
                {
                    var toDelete = new List<object>();
                    foreach (object b in blocks)
                    {
                        if (string.Equals(OpennessBackend.GetStr(b, "Name"), "Main", StringComparison.OrdinalIgnoreCase))
                            toDelete.Add(b);
                    }
                    foreach (object b in toDelete)
                    {
                        var delMi = b.GetType().GetMethod("Delete", Type.EmptyTypes);
                        if (delMi != null) delMi.Invoke(b, null);
                    }
                }

                CreateTagTable(plc, tags, result);

                var extGroup = OpennessBackend.GetProp(plc, "ExternalSourceGroup");
                var extSources = OpennessBackend.GetProp(extGroup, "ExternalSources");
                var createSrcMi = extSources.GetType().GetMethod("CreateFromFile", new[] { typeof(string), typeof(string) });
                if (createSrcMi == null)
                    throw new InvalidOperationException("ExternalSources.CreateFromFile(string, string) not found");
                var srcCache = new Dictionary<string, object>(StringComparer.OrdinalIgnoreCase);

                bool projectClosed;
                int doneCount;
                // Set for the last round: TIA then keeps a block it cannot compile yet.
                object keepOnError = null;
                var keptBlocks = new Dictionary<string, List<object>>(StringComparer.OrdinalIgnoreCase);
                Func<CreateFileInput, string> importOne = entry =>
                {
                    try
                    {
                        if (!srcCache.TryGetValue(entry.Name, out object src))
                        {
                            string srcName = entry.Name + Path.GetExtension(entry.Path);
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
                var refused = CreatePlan.Refused(files, result.Blocks);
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
                        n => keptBlocks.TryGetValue(n, out var made) && made.All(b => OpennessBackend.GetBool(b, "IsConsistent")));
                    result.Blocks = CreatePlan.Merge(result.Blocks, kept);
                }
                result.CompileState = OpennessBackend.GetStr(compResult, "State");
                result.Errors = OpennessBackend.GetInt(compResult, "ErrorCount");
                result.Warnings = OpennessBackend.GetInt(compResult, "WarningCount");
                CollectMessages(OpennessBackend.GetProp(compResult, "Messages") as IEnumerable, result.Messages, "");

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

        const string TagTableName = "sclbench";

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
                string ownPath = OpennessBackend.GetStr(m, "Path");
                if (OpennessBackend.GetInt(m, "ErrorCount") > 0)
                {
                    string desc = OpennessBackend.GetStr(m, "Description");
                    if (!string.IsNullOrEmpty(desc))
                        outList.Add(new CompileMessage
                        {
                            Path = CompileMessagePaths.Combine(block, ownPath),
                            Description = CreatePlan.OneLine(desc)
                        });
                }
                CollectMessages(
                    OpennessBackend.GetProp(m, "Messages") as IEnumerable,
                    outList,
                    CompileMessagePaths.Inherit(block, ownPath));
            }
        }
    }
}
