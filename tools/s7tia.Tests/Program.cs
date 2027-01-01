using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using S7Tia;

sealed class FakeBackend : ITiaBackend, ITagBackend
{
    public bool RefuseAttach;
    public int AttachedPid;
    public List<string> Warnings = new List<string> { "registry scan: sample warning" };

    public List<OpennessVersion> FindOpennessVersions() =>
        new List<OpennessVersion> { new OpennessVersion { Version = "V18", Path = @"C:\Fake\Portal V18\PublicAPI\V18" } };

    public List<string> GetWarnings() => new List<string>(Warnings);

    public List<ProcessInfo> ListProcesses() =>
        new List<ProcessInfo> { new ProcessInfo { Pid = 4242, ProjectPath = @"C:\Fake\Demo.ap18", Mode = "WithUserInterface" } };

    public void Attach(int pid)
    {
        if (RefuseAttach) throw new AttachRefusedException("user declined Openness dialog");
        AttachedPid = pid;
    }

    public List<ProgramInfo> ListPrograms() =>
        new List<ProgramInfo>
        {
            new ProgramInfo { Id = "P/D1/PLC1#0", Name = "PLC1", OrderNumber = "6ES7 315-2EH14-0AB0", Firmware = "V3.2", Family = "S7-300" },
            new ProgramInfo { Id = "P/D2/PLC1#1", Name = "PLC1", OrderNumber = "6ES7 511-1AK02-0AB0", Firmware = "V2.9", Family = "S7-1500" }
        };

    public List<BlockEntry> ListBlocks(string program) =>
        new List<BlockEntry>
        {
            new BlockEntry { Name = "FC1", Kind = "FC", Number = 1, Language = "SCL", Folder = "App", Consistent = true, KnowHow = false, Modified = "2026-01-01T12:00:00", CodeModified = "2026-01-01T12:00:00" },
            new BlockEntry { Name = "FB2", Kind = "FB", Number = 2, Language = "SCL", Folder = "", Consistent = true, KnowHow = true, Modified = "2026-01-01T12:00:00", CodeModified = "2026-01-01T12:00:00" },
            new BlockEntry { Name = "Shared", Kind = "FC", Number = 3, Language = "SCL", Folder = "", Consistent = true, KnowHow = false, Modified = "2026-01-01T12:00:00", CodeModified = "2026-01-01T12:00:00" },
            new BlockEntry { Name = "Shared", Kind = "UDT", Number = 0, Language = "UDT", Folder = "", Consistent = true, KnowHow = false, Modified = "2026-01-01T12:00:00", CodeModified = "" },
            new BlockEntry { Name = "\u0411\u043b\u043e\u043a_1", Kind = "FC", Number = 4, Language = "SCL", Folder = "", Consistent = true, KnowHow = false, Modified = "2026-01-01T12:00:00", CodeModified = "2026-01-01T12:00:00" }
        };

    public List<ExportOutcome> ExportBlocks(string program, List<string> names, string dir, Action<int, int, string> onProgress)
    {
        var all = ListBlocks(program);
        var used = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var res = new List<ExportOutcome>();
        var work = new List<BlockEntry>();
        foreach (var n in names)
        {
            var ms = BlockLookup.Match(all, n);
            if (ms.Count == 0) res.Add(new ExportOutcome { Name = n, Error = "not found" });
            else work.AddRange(ms);
        }
        int done = 0;
        foreach (var b in work)
        {
            done++;
            if (b.KnowHow) res.Add(new ExportOutcome { Name = b.Name, Kind = b.Kind, KnowHow = true, Error = "know-how protected" });
            else
            {
                string ext = b.Language == "UDT" ? ".udt" : ".scl";
                string f = ExportPaths.PickUniquePath(dir, b.Name, ext, used);
                File.WriteAllText(f, "ok", new UTF8Encoding(false));
                res.Add(new ExportOutcome { Name = b.Name, Kind = b.Kind, OkFile = f });
            }
            onProgress?.Invoke(done, work.Count, b.Name);
        }
        return res;
    }

    public int OpenProjectCount;
    public HashSet<string> FailOnce = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
    public HashSet<string> AlwaysFail = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
    public List<string> ImportedCalls = new List<string>();
    public bool CompileError = false;

    public List<TagInput> CreatedTags = new List<TagInput>();
    public HashSet<string> FailTags = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
    public HashSet<string> FailTagComments = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

    public CreateResult CreateProject(string dir, string name, string device, List<CreateFileInput> files, Action<int, int, string> onProgress, List<BlockRename> renames = null)
    {
        return CreateProjectWithTags(dir, name, device, files, new List<TagInput>(), onProgress, renames);
    }

    public CreateResult CreateProjectWithTags(string dir, string name, string device, List<CreateFileInput> files, List<TagInput> tags, Action<int, int, string> onProgress, List<BlockRename> renames = null, List<TechObjectInput> techObjects = null, List<ObAttributeInput> obAttributes = null, List<TechParamInput> techParams = null)
    {
        CreatePlan.ValidatePreflight(OpenProjectCount, dir, name, device, files);
        var res = new CreateResult
        {
            ProjectPath = Path.Combine(dir, name, name + ".ap18"),
            CompileState = CompileError ? "Error" : "Success",
            Errors = CompileError ? 1 : 0,
            Warnings = 0,
            Tags = tags == null ? 0 : tags.Count
        };
        if (tags != null)
        {
            foreach (var tag in tags)
            {
                if (FailTags.Contains(tag.Name))
                {
                    res.TagsFailed++;
                    res.TagFailures.Add(new TagFailure { Name = tag.Name, Error = "bad tag" });
                }
                else
                {
                    CreatedTags.Add(tag);
                    if (FailTagComments.Contains(tag.Name))
                        res.TagCommentFailures.Add(new TagFailure { Name = tag.Name, Error = "comment refused" });
                }
            }
        }
        res.Blocks = CreatePlan.ImportLoop(files, entry =>
        {
            ImportedCalls.Add(entry.Name);
            if (AlwaysFail.Contains(entry.Name)) return "syntax error in " + entry.Name;
            if (FailOnce.Remove(entry.Name)) return "missing dependency for " + entry.Name;
            return null;
        }, onProgress);
        if (CompileError)
            res.Messages.Add(new CompileMessage { Path = "PLC/FC1", Description = "compile failed" });
        return res;
    }

    public Type TiaType(string fullName) =>
        fullName == "Siemens.Engineering.ImportOptions"
            ? typeof(FakeImportOptions)
            : typeof(IFakeCompilable);
    public Type OptionalTiaType(string fullName) => null;
    public IEnumerable<KeyValuePair<object, ProgramInfo>> FindPlcsInProject(object project)
    {
        yield break;
    }
    public List<BlockRenameOutcome> RenameBlocks(object plc, List<BlockRename> renames, Action<int, int, string> onProgress)
    {
        return new List<BlockRenameOutcome>();
    }

    public void Dispose() { }
}

public interface IFakeCompilable { }

public enum FakeImportOptions
{
    None,
    Override,
}

sealed class WriterFakeEvents
{
    public List<string> Events = new List<string>();
    public HashSet<string> FailXmlFiles = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
    public HashSet<string> FailTechObjects = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
    public HashSet<string> FailTechNumbers = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
}

sealed class FakeCompileResult
{
    public string State { get; set; } = "Success";
    public int ErrorCount { get; set; } = 0;
    public int WarningCount { get; set; } = 0;
    public List<object> Messages { get; set; } = new List<object>();
}

sealed class FakeCompilable : IFakeCompilable
{
    readonly WriterFakeEvents _ev;
    public FakeCompilable(WriterFakeEvents ev) { _ev = ev; }
    public FakeCompileResult Compile()
    {
        _ev.Events.Add("compile");
        return new FakeCompileResult();
    }
}

sealed class FakePortal
{
    public FakeProjects Projects { get; set; }
    public FakePortal(WriterFakeEvents ev) { Projects = new FakeProjects(ev); }
}

sealed class FakeProjects : System.Collections.IEnumerable
{
    readonly WriterFakeEvents _ev;
    public FakeProjects(WriterFakeEvents ev) { _ev = ev; }
    public System.Collections.IEnumerator GetEnumerator() { yield break; }
    public FakeProject Create(DirectoryInfo dir, string name)
    {
        _ev.Events.Add("create");
        return new FakeProject(_ev, Path.Combine(dir.FullName, name));
    }
}

sealed class FakeProject
{
    readonly WriterFakeEvents _ev;
    public string Path { get; set; }
    public string Name { get; set; } = "P";
    public FakeDevices Devices { get; set; }
    public FakeProject(WriterFakeEvents ev, string path) { _ev = ev; Path = path; Devices = new FakeDevices(ev); }
    public void Save() { _ev.Events.Add("save"); }
}

sealed class FakeDevices
{
    readonly WriterFakeEvents _ev;
    public FakeDevices(WriterFakeEvents ev) { _ev = ev; }
    public void CreateWithItem(string order, string kind, string name) { _ev.Events.Add("device"); }
}

sealed class FakePlc
{
    readonly WriterFakeEvents _ev;
    public FakeBlockGroup BlockGroup { get; set; }
    public FakeExtGroup ExternalSourceGroup { get; set; }
    public FakeTagTableGroup TagTableGroup { get; set; }
    public FakeTechObjectGroup TechnologicalObjectGroup { get; set; }
    public FakePlc(WriterFakeEvents ev)
    {
        _ev = ev;
        BlockGroup = new FakeBlockGroup(ev);
        ExternalSourceGroup = new FakeExtGroup(ev);
        TagTableGroup = new FakeTagTableGroup(ev);
        TechnologicalObjectGroup = new FakeTechObjectGroup(ev);
    }
    public T GetService<T>() where T : class
    {
        return (T)(object)new FakeCompilable(_ev);
    }
}

sealed class FakeTagTableGroup
{
    public FakeTagTables TagTables { get; set; }
    public FakeTagTableGroup(WriterFakeEvents ev) { TagTables = new FakeTagTables(ev); }
}

sealed class FakeTagTables
{
    readonly WriterFakeEvents _ev;
    public FakeTagTables(WriterFakeEvents ev) { _ev = ev; }
    public FakeTagTable Create(string name)
    {
        _ev.Events.Add("tagtable:" + name);
        return new FakeTagTable(_ev);
    }
}

sealed class FakeTagTable
{
    public FakeTags Tags { get; set; }
    public FakeTagTable(WriterFakeEvents ev) { Tags = new FakeTags(ev); }
}

sealed class FakeTags
{
    readonly WriterFakeEvents _ev;
    public FakeTags(WriterFakeEvents ev) { _ev = ev; }
    public FakePlcTag Create(string name, string dataType, string address)
    {
        _ev.Events.Add("tag:" + name);
        return new FakePlcTag(new FakeMultilingualText(new FakeMultilingualItem("en-US")));
    }
}

sealed class FakeTechObjectGroup
{
    public FakeTechObjects TechnologicalObjects { get; set; }
    public FakeTechObjectGroup(WriterFakeEvents ev) { TechnologicalObjects = new FakeTechObjects(ev); }
}

sealed class FakeTechObjects
{
    readonly WriterFakeEvents _ev;
    public FakeTechObjects(WriterFakeEvents ev) { _ev = ev; }
    public FakeTechObject Create(string name, string type, Version version)
    {
        if (_ev.FailTechObjects.Contains(name))
            throw new InvalidOperationException("version " + version + " does not exist for " + type);
        _ev.Events.Add("to:" + name + ":" + type + ":" + version);
        return new FakeTechObject(_ev, name);
    }
}

sealed class FakeTechObject
{
    readonly WriterFakeEvents _ev;
    readonly string _name;
    bool _autoNumber = true;
    int _number;
    public FakeTechObject(WriterFakeEvents ev, string name) { _ev = ev; _name = name; }
    public bool AutoNumber
    {
        get { return _autoNumber; }
        set { _autoNumber = value; }
    }
    public int Number
    {
        get { return _number; }
        set
        {
            if (_ev.FailTechNumbers.Contains(_name))
                throw new InvalidOperationException("number " + value + " already in use");
            _number = value;
            _ev.Events.Add("to-num:" + _name + ":" + value);
        }
    }
}

sealed class FakeBlocks : List<object>
{
    readonly WriterFakeEvents _ev;
    public FakeBlocks(WriterFakeEvents ev) { _ev = ev; }
    public void Import(FileInfo file, FakeImportOptions options)
    {
        string stem = Path.GetFileNameWithoutExtension(file.Name);
        if (_ev.FailXmlFiles.Contains(file.Name))
            throw new InvalidOperationException("invalid SimaticML in " + file.Name);
        _ev.Events.Add("import-xml:" + stem + ":" + options);
    }
}

sealed class FakeBlockGroup
{
    public FakeBlocks Blocks { get; set; }
    public List<object> Groups { get; set; } = new List<object>();
    public FakeBlockGroup(WriterFakeEvents ev) { Blocks = new FakeBlocks(ev); }
}

sealed class FakeExtGroup
{
    public FakeExtSources ExternalSources { get; set; }
    public FakeExtGroup(WriterFakeEvents ev) { ExternalSources = new FakeExtSources(ev); }
}

sealed class FakeExtSources
{
    readonly WriterFakeEvents _ev;
    public FakeExtSources(WriterFakeEvents ev) { _ev = ev; }
    public FakeSrc CreateFromFile(string name, string path)
    {
        return new FakeSrc(_ev, System.IO.Path.GetFileNameWithoutExtension(name));
    }
}

sealed class FakeSrc
{
    readonly WriterFakeEvents _ev;
    readonly string _name;
    public FakeSrc(WriterFakeEvents ev, string name) { _ev = ev; _name = name; }
    public void GenerateBlocksFromSource() { _ev.Events.Add("import:" + _name); }
}

sealed class WriterFakeBackend : ITiaBackend, ITagBackend
{
    readonly WriterFakeEvents _ev;
    public WriterFakeBackend(WriterFakeEvents ev) { _ev = ev; }

    public List<OpennessVersion> FindOpennessVersions() => new List<OpennessVersion>();
    public List<string> GetWarnings() => new List<string>();
    public List<ProcessInfo> ListProcesses() => new List<ProcessInfo>();
    public void Attach(int pid) { }
    public List<ProgramInfo> ListPrograms() => new List<ProgramInfo>();
    public List<BlockEntry> ListBlocks(string program) => new List<BlockEntry>();
    public List<ExportOutcome> ExportBlocks(string program, List<string> names, string dir, Action<int, int, string> onProgress) => new List<ExportOutcome>();
    public Type TiaType(string fullName) =>
        fullName == "Siemens.Engineering.ImportOptions"
            ? typeof(FakeImportOptions)
            : typeof(IFakeCompilable);
    public Type OptionalTiaType(string fullName) => null;

    public IEnumerable<KeyValuePair<object, ProgramInfo>> FindPlcsInProject(object project)
    {
        yield return new KeyValuePair<object, ProgramInfo>(
            new FakePlc(_ev),
            new ProgramInfo { Id = "P/D1/PLC#0", Name = "PLC" });
    }

    public CreateResult CreateProject(string dir, string name, string device, List<CreateFileInput> files, Action<int, int, string> onProgress, List<BlockRename> renames = null)
    {
        return ProjectWriter.CreateProject(this, new FakePortal(_ev), dir, name, device, files, new List<TagInput>(), renames, onProgress);
    }

    public CreateResult CreateProjectWithTags(string dir, string name, string device, List<CreateFileInput> files, List<TagInput> tags, Action<int, int, string> onProgress, List<BlockRename> renames = null, List<TechObjectInput> techObjects = null, List<ObAttributeInput> obAttributes = null, List<TechParamInput> techParams = null)
    {
        return ProjectWriter.CreateProject(this, new FakePortal(_ev), dir, name, device, files, tags, renames, onProgress, techObjects);
    }

    public List<BlockRenameOutcome> RenameBlocks(object plc, List<BlockRename> renames, Action<int, int, string> onProgress)
    {
        _ev.Events.Add("rename");
        var outcomes = new List<BlockRenameOutcome>();
        foreach (var r in renames)
        {
            if (r.Block == "FB5")
                outcomes.Add(new BlockRenameOutcome { Block = r.Block, Name = r.Name, Ok = false, Error = "already exists in this CPU" });
            else
                outcomes.Add(new BlockRenameOutcome { Block = r.Block, Name = r.Name, Ok = true });
        }
        return outcomes;
    }

    public void Dispose() { }
}

sealed class FakeMultilingualItem
{
    readonly string _language;
    string _text = "";
    public FakeMultilingualItem(string language) { _language = language; }
    public string Language { get { return _language; } }
    public string Text { get { return _text; } set { _text = value; } }
}

sealed class FakeMultilingualText
{
    readonly List<FakeMultilingualItem> _items;
    public FakeMultilingualText(params FakeMultilingualItem[] items)
    {
        _items = new List<FakeMultilingualItem>(items);
    }
    public IEnumerable<FakeMultilingualItem> Items { get { return _items; } }
}

sealed class FakePlcTag
{
    readonly FakeMultilingualText _comment;
    public FakePlcTag(FakeMultilingualText comment) { _comment = comment; }
    public FakeMultilingualText Comment { get { return _comment; } }
}

sealed class FakeReadOnlyTextItem
{
    public string Text { get { return "fixed"; } }
}

sealed class FakeBadComment
{
    readonly List<FakeReadOnlyTextItem> _items = new List<FakeReadOnlyTextItem> { new FakeReadOnlyTextItem() };
    public List<FakeReadOnlyTextItem> Items { get { return _items; } }
}

sealed class FakeBadTag
{
    readonly FakeBadComment _comment = new FakeBadComment();
    public FakeBadComment Comment { get { return _comment; } }
}

static class Program
{
    static void Assert(bool cond, string msg)
    {
        if (!cond) throw new Exception("ASSERT FAILED: " + msg);
    }

    static List<Dictionary<string, object>> RunLines(FakeBackend backend, params string[] lines)
    {
        var input = new StringReader(string.Join("\n", lines) + "\n");
        var output = new StringWriter();
        var srv = new Server(backend, input, output);
        int rc = srv.Run();
        Assert(rc == 0, "server exit code 0");
        return output.ToString()
            .Split(new[] { '\n', '\r' }, StringSplitOptions.RemoveEmptyEntries)
            .Select(l => (Dictionary<string, object>)Json.Parse(l))
            .ToList();
    }

    static void TestPureHelpers()
    {
        // Safe file names & collisions (item 3)
        var used = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        string dir = Path.Combine(Path.GetTempPath(), "s7tia-safe-dir");
        string p1 = ExportPaths.PickUniquePath(dir, "a/b:c*d?\"e<f>g|", ".scl", used);
        Assert(!Path.GetFileName(p1).Contains('/') && !Path.GetFileName(p1).Contains(':'), "bad chars sanitized");
        string pCon = ExportPaths.PickUniquePath(dir, "CON", ".db", used);
        Assert(Path.GetFileName(pCon) == "_CON.db", "reserved device name prefixed: " + pCon);
        string pDot = ExportPaths.PickUniquePath(dir, "trailing...", ".awl", used);
        Assert(Path.GetFileName(pDot) == "trailing.awl", "trailing dots trimmed: " + pDot);
        string pCase1 = ExportPaths.PickUniquePath(dir, "Motor", ".scl", used);
        string pCase2 = ExportPaths.PickUniquePath(dir, "motor", ".scl", used);
        Assert(!string.Equals(pCase1, pCase2, StringComparison.OrdinalIgnoreCase), "case collision avoided");

        // Openness version selector (item 7)
        var vers = new List<OpennessVersion>
        {
            new OpennessVersion { Version = "V17", Path = @"C:\Program Files\Siemens\Automation\Portal V17\PublicAPI\V17" },
            new OpennessVersion { Version = "V18", Path = @"C:\Program Files\Siemens\Automation\Portal V18\PublicAPI\V18" },
            new OpennessVersion { Version = "V19", Path = @"C:\Program Files\Siemens\Automation\Portal V19\PublicAPI\V19" }
        };
        var picked18 = OpennessSelector.PickVersion(vers, @"C:\Program Files\Siemens\Automation\Portal V18\Bin\Siemens.Automation.Portal.exe");
        Assert(picked18.Version == "V18", "picks V18 for Portal V18 process");
        var pickedNewest = OpennessSelector.PickVersion(vers, null);
        Assert(pickedNewest.Version == "V19", "picks newest when process path unknown");

        // Compile message tree: the block path is on the parent node, the line on the leaf.
        Assert(CompileMessagePaths.Inherit("", "PLC_1/Program blocks/FB223") == "FB223", "block from full path");
        Assert(CompileMessagePaths.Inherit("FB223", "15") == "FB223", "leaf keeps parent block");
        Assert(CompileMessagePaths.Combine("FB223", "15") == "FB223 15", "block and line joined");
        Assert(CompileMessagePaths.Combine("", "PLC_1/Blocks/FC1/42") == "FC1 42", "block and line from one path");
        Assert(CompileMessagePaths.Combine("", "15") == "15", "line only without block");
        Assert(CompileMessagePaths.Combine("FC29 (FC29)", "154") == "FC29 154", "duplicate block name printed once");
        Assert(CompileMessagePaths.Combine("", "PLC_1/FC29 (FC29)/154") == "FC29 154", "duplicate block name in path");
        Assert(CompileMessagePaths.Inherit("", "FC29 (FC29)") == "FC29", "duplicate block name inherited once");

        // Device order number / firmware / family (item 9)
        var d300 = DeviceIds.Parse("OrderNumber:6ES7 315-2EH14-0AB0/V3.2", "raw");
        Assert(d300.OrderNumber == "6ES7 315-2EH14-0AB0" && d300.Firmware == "V3.2" && d300.Family == "S7-300", "S7-300 parse");
        var d1500 = DeviceIds.Parse("OrderNumber:6ES7 511-1AK02-0AB0/V2.9", "raw");
        Assert(d1500.Family == "S7-1500" && d1500.Firmware == "V2.9", "S7-1500 parse");
        var dUnk = DeviceIds.Parse("OrderNumber:CUSTOM-1/V1.0", "System:Device.Custom");
        Assert(dUnk.Family == "System:Device.Custom" && dUnk.OrderNumber == "CUSTOM-1", "unknown family keeps raw");
    }

    static void CheckReadOnlyGrep()
    {
        string dir = Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "../../../../s7tia"));
        var files = Directory.GetFiles(dir, "*.cs");
        Assert(files.Length >= 6, "expected s7tia source files in " + dir);
        string[] alwaysForbidden =
        {
            @"\.Close\s*\(",
            @"Online",
            @"Download",
            @"\.Name\s*=\s*[^=]",
        };
        string[] writerOnly =
        {
            @"\.Save\s*\(",
            @"\.Create\s*\(",
            @"CreateFromFile",
            @"CreateWithItem",
            @"\.Delete\s*\(",
            @"\.Import\s*\(",
            @"\.Compile\s*\(",
            @"GenerateBlocksFromSource",
            @"SetAttribute",
            @"prop\.SetValue",
        };
        foreach (string f in files)
        {
            string fileName = Path.GetFileName(f);
            string txt = File.ReadAllText(f);
            foreach (string pat in alwaysForbidden)
            {
                Assert(!Regex.IsMatch(txt, pat), "forbidden token " + pat + " in " + fileName);
            }
            if (!string.Equals(fileName, "ProjectWriter.cs", StringComparison.OrdinalIgnoreCase))
            {
                foreach (string pat in writerOnly)
                {
                    Assert(!Regex.IsMatch(txt, pat), "writer-only token " + pat + " in " + fileName);
                }
            }
        }
        string writer = File.ReadAllText(Path.Combine(dir, "ProjectWriter.cs"));
        Assert(writer.Contains("\"TagTableGroup\"") && writer.Contains("\"TagTables\"") && writer.Contains("TagTableName = \"sclbench\""),
            "tag table is created through PlcSoftware.TagTableGroup.TagTables");
        Assert(writer.Contains("\"Tags\"") && writer.Contains("RequireMethod(tables, \"Create\"") && writer.Contains("RequireMethod(\n                    tableTags,\n                    \"Create\""),
            "tag creation is checked by reflection before the call");
        Assert(writer.Contains("TagCommentWriter.Set") && !writer.Contains("SetTagComment") && !writer.Contains("GetField"),
            "tag comment uses the MultilingualText API only");
        Assert(Regex.Matches(writer, @"\.SetValue\s*\(").Count == 3
            && writer.Contains("prop.SetValue(target, newName, null)")
            && writer.Contains("pi.SetValue(target, value, null)")
            && writer.Contains("valueProp.SetValue(param, wanted, null)")
            && writer.Contains("prop.CanWrite")
            && writer.Contains("pi.CanWrite")
            && writer.Contains("valueProp.CanWrite"),
            "PlcBlock.Name, TO AutoNumber/Number, and TO parameter Value are the only property writes, through writable properties in ProjectWriter");
        string commentWriter = File.ReadAllText(Path.Combine(dir, "TagCommentWriter.cs"));
        Assert(commentWriter.Contains("\"Comment\"") && commentWriter.Contains("\"Items\"") && commentWriter.Contains("\"Text\""),
            "comment writer walks Comment.Items -> Text");
    }

    static void TestCreatePlanAndServer()
    {
        string tmp = Path.Combine(Path.GetTempPath(), "s7tia-create-test-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(tmp);
        try
        {
            string fA = Path.Combine(tmp, "A.scl");
            string fB = Path.Combine(tmp, "B.scl");
            string fFb = Path.Combine(tmp, "FB205.awl");
            string fDb = Path.Combine(tmp, "DB221.db");
            string fBad = Path.Combine(tmp, "BAD.scl");
            foreach (var p in new[] { fA, fB, fFb, fDb, fBad }) File.WriteAllText(p, "// test");

            // 1. Multi-pass order: B fails pass 1, succeeds pass 2 after A.
            var fb1 = new FakeBackend();
            fb1.FailOnce.Add("B");
            var files1 = new List<CreateFileInput>
            {
                new CreateFileInput { Name = "B", Path = fB },
                new CreateFileInput { Name = "A", Path = fA },
            };
            var res1 = fb1.CreateProject(tmp, "Proj1", "6ES7 315-2EH14-0AB0/V3.2", files1, null);
            Assert(res1.Blocks.All(b => b.Ok), "both A and B succeed across 2 passes");
            Assert(fb1.ImportedCalls.Count == 3, "expected 3 calls (B fail, A ok, B ok), got " + fb1.ImportedCalls.Count);

            // 2. Stop without progress: permanently failing block stops after pass 1.
            var fb2 = new FakeBackend();
            fb2.AlwaysFail.Add("BAD");
            var files2 = new List<CreateFileInput> { new CreateFileInput { Name = "BAD", Path = fBad } };
            var res2 = fb2.CreateProject(tmp, "Proj2", "6ES7 315-2EH14-0AB0/V3.2", files2, null);
            Assert(!res2.Blocks[0].Ok && res2.Blocks[0].Error.Contains("syntax error"), "BAD fails with message");
            Assert(fb2.ImportedCalls.Count == 1, "stops immediately when a pass makes no progress, got " + fb2.ImportedCalls.Count);

            // 3. Instance DB without its FB is never imported and names the missing FB.
            var fb3 = new FakeBackend();
            fb3.AlwaysFail.Add("FB205");
            var files3 = new List<CreateFileInput>
            {
                new CreateFileInput { Name = "FB205", Path = fFb },
                new CreateFileInput { Name = "DB221", Path = fDb, Needs = "FB205" },
            };
            var res3 = fb3.CreateProject(tmp, "Proj3", "6ES7 315-2EH14-0AB0/V3.2", files3, null);
            Assert(!fb3.ImportedCalls.Contains("DB221"), "DB221 must not be imported when FB205 failed");
            var dbOut = res3.Blocks.First(b => b.Name == "DB221");
            Assert(!dbOut.Ok && dbOut.Error.Contains("FB205"), "DB221 reports missing FB205: " + dbOut.Error);

            // 4. Open project refused before any write.
            var fb4 = new FakeBackend { OpenProjectCount = 1 };
            bool threwOpen = false;
            try { fb4.CreateProject(tmp, "Proj4", "6ES7 315-2EH14-0AB0/V3.2", files1, null); }
            catch (InvalidOperationException ex) { threwOpen = ex.Message.Contains("open project"); }
            Assert(threwOpen, "open project must be refused");

            // 5. Existing dir/name refused before any write.
            string existing = Path.Combine(tmp, "Exists");
            Directory.CreateDirectory(existing);
            bool threwExists = false;
            try { new FakeBackend().CreateProject(tmp, "Exists", "6ES7 315-2EH14-0AB0/V3.2", files1, null); }
            catch (InvalidOperationException ex) { threwExists = ex.Message.Contains("already exists"); }
            Assert(threwExists, "existing target directory must be refused");

            // 6. Server wire round-trip for op "create".
            string escDir = tmp.Replace("\\", "\\\\");
            string escA = fA.Replace("\\", "\\\\");
            var replies = RunLines(new FakeBackend(),
                "{\"id\":30,\"op\":\"create\",\"dir\":\"" + escDir + "\",\"name\":\"WireProj\",\"device\":\"6ES7 315-2EH14-0AB0/V3.2\",\"files\":[{\"name\":\"A\",\"path\":\"" + escA + "\"}]}"
            );
            Assert(replies.Any(r => r.ContainsKey("progress")), "create emits progress");
            var okReply = (Dictionary<string, object>)replies.First(r => r.ContainsKey("ok"))["ok"];
            Assert(Convert.ToString(okReply["compile_state"]) == "Success", "wire compile_state");
            Assert(((List<object>)okReply["blocks"]).Count == 1, "wire blocks count");

            // 7. Server wire round-trip for tags: passed to tag backend, failures returned.
            var fbTags = new FakeBackend();
            fbTags.FailTags.Add("Bad");
            fbTags.FailTagComments.Add("Good");
            var tagReplies = RunLines(fbTags,
                "{\"id\":31,\"op\":\"create\",\"dir\":\"" + escDir + "\",\"name\":\"TagsProj\",\"device\":\"6ES7 315-2EH14-0AB0/V3.2\",\"files\":[{\"name\":\"A\",\"path\":\"" + escA + "\"}],\"tags\":[{\"name\":\"Good\",\"type\":\"Bool\",\"address\":\"%I0.0\",\"comment\":\"start\"},{\"name\":\"Bad\",\"type\":\"Int\",\"address\":\"%MW10\",\"comment\":\"\"}]}"
            );
            var tagOk = (Dictionary<string, object>)tagReplies.First(r => r.ContainsKey("ok"))["ok"];
            Assert(Convert.ToInt32(tagOk["tags"]) == 2, "wire tags count");
            Assert(Convert.ToInt32(tagOk["tags_failed"]) == 1, "wire tags_failed");
            Assert(((List<object>)tagOk["tag_failures"]).Count == 1, "wire tag_failures");
            var commentFailures = (List<object>)tagOk["tag_comment_failures"];
            Assert(commentFailures.Count == 1, "wire tag_comment_failures");
            var commentFailure = (Dictionary<string, object>)commentFailures[0];
            Assert(Convert.ToString(commentFailure["name"]) == "Good" &&
                   Convert.ToString(commentFailure["error"]) == "comment refused",
                "wire comment failure record");
            Assert(fbTags.CreatedTags.Count == 1 && fbTags.CreatedTags[0].Name == "Good" && fbTags.CreatedTags[0].Comment == "start",
                "server passes tags to the tag backend");
        }
        finally
        {
            if (Directory.Exists(tmp)) Directory.Delete(tmp, true);
        }
    }

    static void TestTagComments()
    {
        var text = new FakeMultilingualText(
            new FakeMultilingualItem("en-US"),
            new FakeMultilingualItem("de-DE"));
        var tag = new FakePlcTag(text);
        TagCommentWriter.Set(tag, "motor speed");
        Assert(text.Items.ElementAt(0).Text == "motor speed", "first comment item filled");
        Assert(text.Items.ElementAt(1).Text == "motor speed", "second comment item filled");
        Assert(text.Items.ElementAt(0).Language == "en-US" && text.Items.ElementAt(1).Language == "de-DE",
            "languages stay untouched");

        bool threw = false;
        try { TagCommentWriter.Set(new FakeBadTag(), "cannot set"); }
        catch (InvalidOperationException ex) { threw = ex.Message.Contains("not a writable string"); }
        Assert(threw, "read-only comment item Text reports a failure");
    }

    static void TestTechObjectsWithFakeBackend()
    {
        string tmp = Path.Combine(Path.GetTempPath(), "s7tia-to-test-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(tmp);
        try
        {
            string fFc = Path.Combine(tmp, "FC10.scl");
            File.WriteAllText(fFc, "// fc");
            var ev = new WriterFakeEvents();
            ev.FailTechObjects.Add("BadAxis");
            ev.FailTechNumbers.Add("Axis_2");
            var be = new WriterFakeBackend(ev);
            var files = new List<CreateFileInput> { new CreateFileInput { Name = "FC10", Path = fFc } };
            var tags = new List<TagInput> { new TagInput { Name = "Start", DataType = "Bool", Address = "%I0.0", Comment = "" } };
            var tos = new List<TechObjectInput>
            {
                new TechObjectInput { Name = "Axis_1", Type = "TO_PositioningAxis", Version = "4.0", Number = 24 },
                new TechObjectInput { Name = "BadAxis", Type = "TO_SynchronousAxis", Version = "6.0", Number = 26 },
                new TechObjectInput { Name = "Axis_2", Type = "TO_SynchronousAxis", Version = "4.0", Number = 25 },
                new TechObjectInput { Name = "Axis_3", Type = "TO_SpeedAxis", Version = "4.0", Number = null },
            };
            var res = ProjectWriter.CreateProject(
                be,
                new FakePortal(ev),
                tmp,
                "ToProj",
                "6ES7 512-1DK01-0AB0/V2.6",
                files,
                tags,
                null,
                null,
                tos);
            Assert(res.Error == null, "create with TOs failed: " + res.Error);
            Assert(
                string.Join(",", ev.Events) ==
                "create,device,tagtable:sclbench,tag:Start,to:Axis_1:TO_PositioningAxis:4.0,to-num:Axis_1:24,to:Axis_2:TO_SynchronousAxis:4.0,to:Axis_3:TO_SpeedAxis:4.0,import:FC10,compile,save",
                "order must be tags, tech objects, blocks, compile, save; got " + string.Join(",", ev.Events));
            Assert(res.TechObjects.Count == 4, "all 4 TO outcomes reported");
            Assert(res.TechObjects[0].Ok && res.TechObjects[0].Number == 24 && string.IsNullOrEmpty(res.TechObjects[0].NumberError), "Axis_1 ok with DB24");
            Assert(!res.TechObjects[1].Ok && res.TechObjects[1].Error.Contains("6.0"), "BadAxis failed with version message");
            Assert(res.TechObjects[2].Ok && res.TechObjects[2].NumberError.Contains("already in use"), "Axis_2 stayed ok with number error");
            Assert(res.TechObjects[3].Ok && !res.TechObjects[3].Number.HasValue, "Axis_3 ok without DB number");
            Assert(res.Blocks.Count == 1 && res.Blocks[0].Ok, "FC10 imported despite TO errors");

            // Wire round-trip with tech_objects field.
            string escDir = tmp.Replace("\\", "\\\\");
            string escFc = fFc.Replace("\\", "\\\\");
            var replies = RunLines(
                new FakeBackend(),
                "{\"id\":40,\"op\":\"create\",\"dir\":\"" + escDir + "\",\"name\":\"WireToProj\",\"device\":\"6ES7 512-1DK01-0AB0/V2.6\",\"files\":[{\"name\":\"FC10\",\"path\":\"" + escFc + "\"}],\"tech_objects\":[{\"name\":\"Axis_1\",\"type\":\"TO_PositioningAxis\",\"version\":\"4.0\",\"number\":24}]}");
            var okReply = (Dictionary<string, object>)replies.First(r => r.ContainsKey("ok"))["ok"];
            Assert(okReply.ContainsKey("tech_objects"), "wire reply includes tech_objects array");
        }
        finally
        {
            Directory.Delete(tmp, true);
        }
    }

    static void TestXmlImportWithFakeBackend()
    {
        Assert(CreatePlan.IsXmlFile("OB1.xml"), "lowercase .xml");
        Assert(CreatePlan.IsXmlFile("FB2.XML"), "uppercase .XML");
        Assert(CreatePlan.IsXmlFile(@"dir\FC3.Xml"), "mixed case .Xml");
        Assert(!CreatePlan.IsXmlFile("FC3.scl"), "not .scl");
        Assert(!CreatePlan.IsXmlFile("FC3.xml.bak"), "not .xml.bak");

        var used = new List<string>();
        Assert(CreatePlan.SourceName("6000 Main-Pump_A", "a.scl", used) == "6000 Main-Pump_A.scl", "plain source name kept");
        Assert(CreatePlan.SourceName("Pumps[0..9]", "b.db", used) == "Pumps_0__9_.db", "brackets and dots replaced");
        Assert(CreatePlan.SourceName("pumps(0..9)", "c.db", used) == "pumps_0__9__2.db", "same name made unique");
        Assert(CreatePlan.SourceName("", "d.udt", used) == "source.udt", "empty name");

        string tmp = Path.Combine(Path.GetTempPath(), "s7tia-xml-import-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(tmp);
        try
        {
            string fFc = Path.Combine(tmp, "FC10.scl");
            string fOb = Path.Combine(tmp, "OB1.xml");
            string fFb = Path.Combine(tmp, "FB5.XML");
            string fDb = Path.Combine(tmp, "DB1.db");
            string fBad = Path.Combine(tmp, "BAD.xml");
            string fMissing = Path.Combine(tmp, "MISSING.xml");
            foreach (var p in new[] { fFc, fOb, fFb, fDb, fBad }) File.WriteAllText(p, "// test");

            // 1. Missing .xml file is refused before creating a project.
            var evMissing = new WriterFakeEvents();
            bool threwMissing = false;
            try
            {
                ProjectWriter.CreateProject(
                    new WriterFakeBackend(evMissing),
                    new FakePortal(evMissing),
                    tmp,
                    "MissingXmlProj",
                    "6ES7 511-1AK02-0AB0/V2.9",
                    new List<CreateFileInput> { new CreateFileInput { Name = "MISSING", Path = fMissing } },
                    new List<TagInput>(),
                    null,
                    null);
            }
            catch (FileNotFoundException ex)
            {
                threwMissing = ex.Message.Contains("MISSING.xml");
            }
            Assert(threwMissing && evMissing.Events.Count == 0, "missing xml refused before project create");

            // 2. Mixed rows stay in order; .xml uses Blocks.Import(FileInfo, ImportOptions.Override); rename runs after compile.
            var ev = new WriterFakeEvents();
            var mixed = new List<CreateFileInput>
            {
                new CreateFileInput { Name = "FC10", Path = fFc },
                new CreateFileInput { Name = "OB1", Path = fOb },
                new CreateFileInput { Name = "FB5", Path = fFb },
                new CreateFileInput { Name = "DB1", Path = fDb },
            };
            var renames = new List<BlockRename>
            {
                new BlockRename { Block = "OB1", Name = "MainCycle" },
            };
            var res = ProjectWriter.CreateProject(
                new WriterFakeBackend(ev),
                new FakePortal(ev),
                tmp,
                "MixedXmlProj",
                "6ES7 511-1AK02-0AB0/V2.9",
                mixed,
                new List<TagInput>(),
                renames,
                null);
            Assert(res.Error == null, "mixed xml create failed: " + res.Error);
            Assert(string.Join(",", ev.Events) == "create,device,import:FC10,import-xml:OB1:Override,import-xml:FB5:Override,import:DB1,compile,rename,compile,save",
                "mixed row order with xml import and rename; got " + string.Join(",", ev.Events));
            Assert(res.Blocks.Count == 4 && res.Blocks.All(b => b.Ok), "all 4 mixed blocks ok");
            Assert(res.Renames.Count == 1 && res.Renames[0].Ok && res.Renames[0].Block == "OB1" && res.Renames[0].Name == "MainCycle",
                "OB1 renamed after xml import");

            // 3. A failing .xml row is counted as failed, keeps its error message, and the import continues.
            var evFail = new WriterFakeEvents();
            evFail.FailXmlFiles.Add("BAD.xml");
            var failFiles = new List<CreateFileInput>
            {
                new CreateFileInput { Name = "FC10", Path = fFc },
                new CreateFileInput { Name = "BAD", Path = fBad },
                new CreateFileInput { Name = "OB1", Path = fOb },
            };
            var failRes = ProjectWriter.CreateProject(
                new WriterFakeBackend(evFail),
                new FakePortal(evFail),
                tmp,
                "FailXmlProj",
                "6ES7 511-1AK02-0AB0/V2.9",
                failFiles,
                new List<TagInput>(),
                null,
                null);
            Assert(failRes.Error == null, "failing xml row must not abort create: " + failRes.Error);
            Assert(failRes.Blocks.Count == 3, "all 3 outcomes reported");
            Assert(failRes.Blocks[0].Name == "FC10" && failRes.Blocks[0].Ok, "FC10 ok");
            Assert(failRes.Blocks[1].Name == "BAD" && !failRes.Blocks[1].Ok
                && failRes.Blocks[1].Error.Contains("invalid SimaticML in BAD.xml"),
                "BAD keeps its xml import error: " + failRes.Blocks[1].Error);
            Assert(failRes.Blocks[2].Name == "OB1" && failRes.Blocks[2].Ok, "OB1 still imported after BAD");
        }
        finally
        {
            Directory.Delete(tmp, true);
        }
    }

    static void TestRenameOrderWithFakeBackend()
    {
        string tmp = Path.Combine(Path.GetTempPath(), "s7tia-rename-order-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(tmp);
        try
        {
            string fFc = Path.Combine(tmp, "FC10.scl");
            string fFb = Path.Combine(tmp, "FB5.scl");
            File.WriteAllText(fFc, "// fc");
            File.WriteAllText(fFb, "// fb");
            var ev = new WriterFakeEvents();
            var be = new WriterFakeBackend(ev);
            var files = new List<CreateFileInput>
            {
                new CreateFileInput { Name = "FC10", Path = fFc },
                new CreateFileInput { Name = "FB5", Path = fFb },
            };
            var renames = new List<BlockRename>
            {
                new BlockRename { Block = "FC10", Name = "Start" },
                new BlockRename { Block = "FB5", Name = "Motor" },
            };
            var res = ProjectWriter.CreateProject(
                be,
                new FakePortal(ev),
                tmp,
                "RenameProj",
                "6ES7 315-2EH14-0AB0/V3.2",
                files,
                new List<TagInput>(),
                renames,
                null);
            Assert(res.Error == null, "create failed: " + res.Error);
            Assert(string.Join(",", ev.Events) == "create,device,import:FC10,import:FB5,compile,rename,compile,save",
                "order is import, compile, rename, compile, save; got " + string.Join(",", ev.Events));
            Assert(res.Error == null && res.Errors == 0, "a refused name does not fail the create: " + res.Error);
            Assert(res.Renames.Count == 2, "two rename outcomes");
            Assert(res.Renames[0].Ok && res.Renames[0].Block == "FC10" && res.Renames[0].Name == "Start", "FC10 renamed");
            Assert(!res.Renames[1].Ok && res.Renames[1].Block == "FB5"
                && res.Renames[1].Error.Contains("already exists in this CPU"), "FB5 keeps its number name: " + res.Renames[1].Error);
        }
        finally
        {
            Directory.Delete(tmp, true);
        }
    }

    static void TestBlockLookupByNumber()
    {
        var blocks = new List<BlockEntry>
        {
            new BlockEntry { Name = "Start", Kind = "FC", Number = 10 },
            new BlockEntry { Name = "Motor", Kind = "DB", Number = 20 },
            new BlockEntry { Name = "FB5", Kind = "FB", Number = 5 },
        };
        var fc = BlockLookup.Match(blocks, "FC10");
        Assert(fc.Count == 1 && fc[0].Name == "Start", "FC10 finds the renamed FC by number");
        var db = BlockLookup.Match(blocks, "db20");
        Assert(db.Count == 1 && db[0].Name == "Motor", "db20 finds the renamed DB by number");
        var byName = BlockLookup.Match(blocks, "FB5");
        Assert(byName.Count == 1 && byName[0].Number == 5, "a number name that is also a name matches by name");
        Assert(BlockLookup.Match(blocks, "FC99").Count == 0, "an unknown number finds nothing");
    }

    static int Main()
    {
        string uDirName = "s7tia-\u043f\u0430\u043f\u043a\u0430-" + Guid.NewGuid().ToString("N");
        string tmpUnicode = Path.Combine(Path.GetTempPath(), uDirName);
        string tmpNonEmpty = Path.Combine(Path.GetTempPath(), "s7tia-test-nonempty-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(tmpNonEmpty);
        File.WriteAllText(Path.Combine(tmpNonEmpty, "existing.txt"), "x");
        try
        {
            TestPureHelpers();
            TestTagComments();

            // Happy path: warnings in hello, duplicate PLC ids, Unicode block/path, missing name error, block+UDT collision
            var fb = new FakeBackend();
            string uBlock = "\u0411\u043b\u043e\u043a_1";
            var replies = RunLines(fb,
                "{\"id\":1,\"op\":\"hello\"}",
                "{\"id\":2,\"op\":\"programs\"}",
                "{\"id\":3,\"op\":\"attach\",\"pid\":4242}",
                "{\"id\":4,\"op\":\"export\",\"program\":\"P/D1/PLC1#0\",\"names\":[\"FC1\",\"FB2\",\"Shared\",\"NoSuch\",\"" + uBlock + "\"],\"dir\":\"" + tmpUnicode.Replace("\\", "\\\\") + "\"}",
                "{\"id\":5,\"op\":\"quit\"}"
            );
            var helloOk = (Dictionary<string, object>)replies[0]["ok"];
            Assert(((List<object>)helloOk["warnings"]).Count == 1, "hello warnings returned");
            var progs = (List<object>)replies[1]["ok"];
            Assert(progs.Count == 2 && Convert.ToString(((Dictionary<string, object>)progs[0])["id"]) != Convert.ToString(((Dictionary<string, object>)progs[1])["id"]), "duplicate PLC names disambiguated by id");
            Assert(fb.AttachedPid == 4242, "attached pid");
            var expReply = replies.First(r => (long)r["id"] == 4 && r.ContainsKey("ok"));
            var expRes = (List<object>)expReply["ok"];
            Assert(expRes.Count == 6, "expected 6 outcomes (FC1, FB2, Shared FC, Shared UDT, NoSuch, Unicode), got " + expRes.Count);
            Assert(expRes.Any(o => Convert.ToString(((Dictionary<string, object>)o)["name"]) == "NoSuch" && ((Dictionary<string, object>)o).ContainsKey("error")), "missing name reported as error");
            Assert(expRes.Count(o => Convert.ToString(((Dictionary<string, object>)o)["name"]) == "Shared") == 2, "both FC and UDT exported for equal name");
            Assert(expRes.Any(o => Convert.ToString(((Dictionary<string, object>)o)["name"]) == uBlock && ((Dictionary<string, object>)o).ContainsKey("ok")), "unicode block exported");

            // Attach refusal + non-empty dir + malformed JSON
            var fbRefuse = new FakeBackend { RefuseAttach = true };
            var refReplies = RunLines(fbRefuse,
                "{\"id\":10,\"op\":\"attach\",\"pid\":4242}",
                "{\"id\":11,\"op\":\"hello\"}"
            );
            Assert(Convert.ToString(refReplies[0]["err"]).Contains("permission refused"), "refusal err text");
            Assert(refReplies[1].ContainsKey("ok"), "continues after refusal");

            var errReplies = RunLines(new FakeBackend(),
                "{\"id\":20,\"op\":\"export\",\"program\":\"P/D1/PLC1#0\",\"names\":[\"FC1\"],\"dir\":\"" + tmpNonEmpty.Replace("\\", "\\\\") + "\"}",
                "{bad json"
            );
            Assert(Convert.ToString(errReplies[0]["err"]).Contains("not empty"), "non-empty dir refused");
            Assert(errReplies[1].ContainsKey("err"), "malformed json -> err");

            TestCreatePlanAndServer();
            TestRefusedAreTriedAfterACompile();
            TestProjectClosedAndIsolation();
            TestRenameOrderWithFakeBackend();
            TestXmlImportWithFakeBackend();
            TestTechObjectsWithFakeBackend();
            TestProjectLanguagesWithFakeBackend();
            TestObAttributesWithFakeBackend();
            TestEmptyDbDetectionWithFakeBackend();
            TestTechParamsWithFakeBackend();
            TestBlockLookupByNumber();
            CheckReadOnlyGrep();
            Console.WriteLine("PASS: all s7tia v2 tests passed.");
            return 0;
        }
        finally
        {
            if (Directory.Exists(tmpUnicode)) Directory.Delete(tmpUnicode, true);
            if (Directory.Exists(tmpNonEmpty)) Directory.Delete(tmpNonEmpty, true);
        }
    }

    static void TestRefusedAreTriedAfterACompile()
    {
        var files = new List<CreateFileInput>
        {
            new CreateFileInput { Name = "FB1", Path = "FB1.awl" },
            new CreateFileInput { Name = "FB2", Path = "FB2.awl" },
            new CreateFileInput { Name = "DB2", Path = "DB2.db", Needs = "FB2" },
            new CreateFileInput { Name = "DB1", Path = "DB1.db", Needs = "FB1" },
        };
        bool compiled = false;
        Func<CreateFileInput, string> one = e =>
            compiled || e.Name == "FB1" ? null : "Block could not be compiled.";
        var first = CreatePlan.ImportLoop(files, one, null);
        var again = CreatePlan.Refused(files, first);
        Assert(string.Join(",", again.Select(f => f.Name)) == "FB2,DB2,DB1", "the refused keep their order");
        Assert(again[1].Needs == "FB2" && again[2].Needs == null, "a need already met is dropped");
        compiled = true;
        var all = CreatePlan.Merge(first, CreatePlan.ImportLoop(again, one, null));
        Assert(string.Join(",", all.Select(o => o.Name + o.Ok)) == "FB1True,FB2True,DB2True,DB1True",
            "a later round replaces the outcomes in place");

        var kept = CreatePlan.JudgeKept(first, CreatePlan.ImportLoop(again, one, null), n => n != "FB2");
        Assert(string.Join(",", kept.Select(o => o.Name + o.Ok)) == "FB2False,DB2True,DB1True",
            "a kept block counts only when it is consistent after the compile");
        Assert(kept[0].Error.StartsWith("kept in the project but not consistent") && kept[0].Error.EndsWith("could not be compiled."),
            "a kept block with errors says why it was refused");
    }

    static void TestProjectClosedAndIsolation()
    {
        // Build 20 fake inputs; simulate the project being closed at block 12 (after 11 succeed).
        var files = Enumerable.Range(1, 20)
            .Select(i => new CreateFileInput { Name = "FB" + i, Path = "FB" + i + ".scl" })
            .ToList();
        var called = new List<string>();
        bool closed;
        int done;
        var outcomes = CreatePlan.ImportLoop(files, entry =>
        {
            called.Add(entry.Name);
            if (called.Count == 12)
                throw new ObjectDisposedException("Siemens.Engineering.SW.PlcSoftware", "project closed");
            return null;
        }, null, out closed, out done);

        Assert(closed, "ImportLoop reports projectClosed=true on disposed exception");
        Assert(done == 11, "11 blocks done before close, got " + done);
        Assert(called.Count == 12, "ImportLoop stops immediately on first disposed error, called " + called.Count);
        Assert(outcomes.Count == 20, "all 20 blocks accounted for");
        Assert(outcomes.Take(11).All(o => o.Ok), "first 11 blocks are ok");
        Assert(outcomes.Skip(11).All(o => !o.Ok && o.Error == "not imported: project was closed"),
            "remaining blocks marked as not imported due to closed project");
        string msg = CreatePlan.ProjectClosedError(done, files.Count);
        Assert(msg == "the project was closed in TIA Portal during the import (11 of 20 blocks done)",
            "exact closed message: " + msg);

        // EngineeringObjectDisposedException detection works by type name without touching message text.
        var wrapped = new System.Reflection.TargetInvocationException(
            new EngineeringObjectDisposedException("lokalisierter Text"));
        Assert(CreatePlan.IsDisposedException(wrapped),
            "IsDisposedException recognizes EngineeringObjectDisposedException by type name");

        // Second project open in fake portal: FindPlcsInProject only walks the target project object,
        // never another project in portal.Projects.
        var src = File.ReadAllText(Path.Combine(RepoRoot(), "tools", "s7tia", "ProjectWriter.cs"));
        Assert(!src.Contains("backend.FindPlcs("), "ProjectWriter must never scan all open projects");
        Assert(src.Contains("FindPlcsInProject(project)"), "ProjectWriter scopes PLC lookup to created project");
        Assert(src.Contains("if (projectClosed)"), "ProjectWriter skips compile and save when project closed");
    }

    sealed class EngineeringObjectDisposedException : Exception
    {
        public EngineeringObjectDisposedException(string message) : base(message) { }
    }

    sealed class FakeLanguage
    {
        public CultureInfo Culture { get; }
        public FakeLanguage(string name) { Culture = CultureInfo.GetCultureInfo(name); }
    }

    sealed class FakeLanguageCollection
    {
        readonly Dictionary<string, FakeLanguage> _available;
        public FakeLanguageCollection(params string[] names)
        {
            _available = names.ToDictionary(n => n, n => new FakeLanguage(n), StringComparer.OrdinalIgnoreCase);
        }
        public FakeLanguage Find(CultureInfo culture) =>
            culture != null && _available.TryGetValue(culture.Name, out var lang) ? lang : null;
    }

    sealed class FakeActiveLanguageCollection : List<FakeLanguage>
    {
        public int AddCalls;
        public new void Add(FakeLanguage lang)
        {
            AddCalls++;
            base.Add(lang);
        }
    }

    sealed class FakeLanguageSettings
    {
        public FakeLanguageCollection Languages { get; }
        public FakeActiveLanguageCollection ActiveLanguages { get; }
        public FakeLanguage EditingLanguage { get; set; }
        public FakeLanguage ReferenceLanguage { get; set; }

        public FakeLanguageSettings(string[] available, string[] active)
        {
            Languages = new FakeLanguageCollection(available);
            ActiveLanguages = new FakeActiveLanguageCollection();
            foreach (var name in active)
                ActiveLanguages.Add(new FakeLanguage(name));
            ActiveLanguages.AddCalls = 0;
            EditingLanguage = ActiveLanguages[0];
            ReferenceLanguage = ActiveLanguages[0];
        }
    }

    sealed class FakeLanguageProject
    {
        public FakeLanguageSettings LanguageSettings { get; }
        public FakeLanguageProject(string[] available, string[] active)
        {
            LanguageSettings = new FakeLanguageSettings(available, active);
        }
    }

    static void TestProjectLanguagesWithFakeBackend()
    {
        string tmp = Path.Combine(Path.GetTempPath(), "s7tia-lang-test-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(tmp);
        try
        {
            string xmlOne = Path.Combine(tmp, "BlockA.xml");
            File.WriteAllText(xmlOne,
                "<?xml version=\"1.0\" encoding=\"utf-8\"?><Document><MultilingualTextItem><AttributeList><Culture>en-US</Culture><Text>En</Text></AttributeList></MultilingualTextItem><MultilingualTextItem><AttributeList><Culture>it-IT</Culture><Text>It</Text></AttributeList></MultilingualTextItem><MultilingualTextItem><AttributeList><Culture>it-IT</Culture><Text>It2</Text></AttributeList></MultilingualTextItem></Document>");
            string xmlTwo = Path.Combine(tmp, "BlockB.xml");
            File.WriteAllText(xmlTwo,
                "<?xml version=\"1.0\" encoding=\"utf-8\"?><Document><MultilingualTextItem><AttributeList><Culture>xx-BAD-CULTURE</Culture><Text>Bad</Text></AttributeList></MultilingualTextItem><MultilingualTextItem><AttributeList><Culture>de-DE</Culture><Text>De</Text></AttributeList></MultilingualTextItem></Document>");
            string xmlBad = Path.Combine(tmp, "Broken.xml");
            File.WriteAllText(xmlBad, "<Document><Culture>fr-FR");
            string sclFile = Path.Combine(tmp, "Plain.scl");
            File.WriteAllText(sclFile, "FUNCTION \"F1\" : Void\nBEGIN\nEND_FUNCTION\n");

            // Pack without XML: nothing collected, nothing activated.
            var logsNoXml = new List<string>();
            var noXmlCultures = ProjectCultures.CollectFromFiles(
                new List<CreateFileInput> { new CreateFileInput { Name = "Plain", Path = sclFile } },
                logsNoXml.Add);
            Assert(noXmlCultures.Count == 0, "pack without xml collects no cultures");
            Assert(logsNoXml.Count == 0, "pack without xml logs nothing");

            // Pack with XML: added when missing, not added twice, already active,
            // unknown culture, not offered by TIA, malformed xml does not crash.
            var logs = new List<string>();
            var cultures = ProjectCultures.CollectFromFiles(new List<CreateFileInput>
            {
                new CreateFileInput { Name = "BlockA", Path = xmlOne },
                new CreateFileInput { Name = "BlockB", Path = xmlTwo },
                new CreateFileInput { Name = "Broken", Path = xmlBad },
                new CreateFileInput { Name = "Plain", Path = sclFile },
            }, logs.Add);
            Assert(string.Join(",", cultures) == "en-US,it-IT,xx-BAD-CULTURE,de-DE",
                "distinct cultures collected in order, got: " + string.Join(",", cultures));
            Assert(logs.Any(l => l.Contains("Broken.xml")),
                "malformed xml logged without crashing");

            var proj = new FakeLanguageProject(new[] { "en-US", "it-IT" }, new[] { "en-US" });
            var editingBefore = proj.LanguageSettings.EditingLanguage.Culture.Name;
            var referenceBefore = proj.LanguageSettings.ReferenceLanguage.Culture.Name;

            var activateLogs = new List<string>();
            ProjectWriter.ActivateLanguages(proj, cultures, activateLogs.Add);

            Assert(proj.LanguageSettings.ActiveLanguages.AddCalls == 1,
                "only it-IT should be added, got AddCalls=" + proj.LanguageSettings.ActiveLanguages.AddCalls);
            Assert(proj.LanguageSettings.ActiveLanguages.Any(l => l.Culture.Name == "it-IT"),
                "it-IT is now active");
            Assert(proj.LanguageSettings.EditingLanguage.Culture.Name == editingBefore,
                "editing language unchanged");
            Assert(proj.LanguageSettings.ReferenceLanguage.Culture.Name == referenceBefore,
                "reference language unchanged");
            Assert(activateLogs.Any(l => l == "LANGUAGE   it-IT added"),
                "added line printed for it-IT");
            Assert(activateLogs.Any(l => l.Contains("xx-BAD-CULTURE") && (l.Contains("unknown") || l.Contains("not offered"))),
                "unknown culture logged");
            Assert(activateLogs.Any(l => l.Contains("de-DE") && l.Contains("not offered")),
                "culture not offered by TIA logged");

            // Calling again with it-IT already active does not add it twice.
            var secondLogs = new List<string>();
            ProjectWriter.ActivateLanguages(proj, new List<string> { "it-IT", "en-US" }, secondLogs.Add);
            Assert(proj.LanguageSettings.ActiveLanguages.AddCalls == 1,
                "already active cultures must not be added twice");
            Assert(secondLogs.Count == 0,
                "no log line when nothing was added or failed");
        }
        finally
        {
            if (Directory.Exists(tmp)) Directory.Delete(tmp, true);
        }
    }

    sealed class FakeObBlock
    {
        public string Name { get; set; }
        public int Number { get; set; }
        public Dictionary<string, object> Attrs = new Dictionary<string, object>(StringComparer.Ordinal);
        public HashSet<string> ReadOnly = new HashSet<string>(StringComparer.Ordinal);
        public HashSet<string> Refuse = new HashSet<string>(StringComparer.Ordinal);
        public Dictionary<string, object> ReadBackOverride = new Dictionary<string, object>(StringComparer.Ordinal);
        public List<string> SetCalls = new List<string>();

        public object GetAttribute(string name)
        {
            if (ReadBackOverride.TryGetValue(name, out var over) && SetCalls.Contains(name))
                return over;
            if (!Attrs.TryGetValue(name, out var val))
                throw new InvalidOperationException("attribute '" + name + "' not found");
            return val;
        }

        public void SetAttribute(string name, object value)
        {
            SetCalls.Add(name);
            if (ReadOnly.Contains(name))
                throw new InvalidOperationException("attribute '" + name + "' is read-only");
            if (Refuse.Contains(name))
                throw new InvalidOperationException("value out of range");
            Attrs[name] = value;
        }
    }

    sealed class FakeObBlockGroup
    {
        public List<object> Blocks { get; } = new List<object>();
    }

    sealed class FakeObPlc
    {
        public FakeObBlockGroup BlockGroup { get; } = new FakeObBlockGroup();
    }

    static void TestObAttributesWithFakeBackend()
    {
        var plc = new FakeObPlc();
        var cyc = new FakeObBlock { Name = "Cyc", Number = 30 };
        cyc.Attrs["CyclicTime"] = 100000L;
        cyc.Attrs["PhaseOffset"] = 0L;
        cyc.Attrs["PriorityNumber"] = 13;
        plc.BlockGroup.Blocks.Add(cyc);

        var roOb = new FakeObBlock { Name = "Main", Number = 1 };
        roOb.Attrs["PriorityNumber"] = 1;
        roOb.ReadOnly.Add("PriorityNumber");
        plc.BlockGroup.Blocks.Add(roOb);

        var refuseOb = new FakeObBlock { Name = "RefOb", Number = 31 };
        refuseOb.Attrs["CyclicTime"] = 100000L;
        refuseOb.Refuse.Add("CyclicTime");
        refuseOb.Attrs["PhaseOffset"] = 1000L;
        refuseOb.ReadBackOverride["PhaseOffset"] = 9999L;
        plc.BlockGroup.Blocks.Add(refuseOb);

        var inputs = new List<ObAttributeInput>
        {
            new ObAttributeInput { Block = "Cyc", CycleUs = 25000, PhaseUs = 0, Priority = 15 },
            new ObAttributeInput { Block = "Main", Priority = 5 },
            new ObAttributeInput { Block = "RefOb", CycleUs = 10, PhaseUs = 5000, Priority = 14 },
        };

        var outcomes = ProjectWriter.SetObAttributes(plc, inputs);
        Assert(outcomes.Count == 7, "expected 7 OB attribute outcomes, got " + outcomes.Count);

        // Set (long preserved for CyclicTime, int preserved for PriorityNumber)
        Assert(outcomes[0].Ok && !outcomes[0].Skipped && outcomes[0].Attribute == "CyclicTime" && cyc.Attrs["CyclicTime"] is long l && l == 25000L,
            "CyclicTime set as long");
        // Equal skipped
        Assert(outcomes[1].Ok && outcomes[1].Skipped && !cyc.SetCalls.Contains("PhaseOffset"),
            "equal PhaseOffset skipped without SetAttribute");
        // Set int
        Assert(outcomes[2].Ok && !outcomes[2].Skipped && cyc.Attrs["PriorityNumber"] is int p && p == 15,
            "PriorityNumber set as int");
        // Read-only
        Assert(!outcomes[3].Ok && outcomes[3].Error.Contains("read-only"),
            "read-only PriorityNumber reported");
        // Refused
        Assert(!outcomes[4].Ok && outcomes[4].Error.Contains("out of range"),
            "refused CyclicTime reported");
        // Read-back differs
        Assert(!outcomes[5].Ok && outcomes[5].Error.Contains("9999") && outcomes[5].Error.Contains("5000"),
            "read-back mismatch reported");
        // Missing
        Assert(!outcomes[6].Ok && outcomes[6].Error.Contains("not found"),
            "missing PriorityNumber reported");
    }

    sealed class FakeDbInterface
    {
        public List<object> Members { get; set; }
    }

    sealed class FakeDbBlock
    {
        public string Name { get; set; }
        public int Number { get; set; }
        public FakeDbInterface Interface { get; set; }
    }

    sealed class FakeUnreadableDbBlock
    {
        public string Name { get; set; }
        public int Number { get; set; }
        public object Interface => throw new InvalidOperationException("cannot read interface");
    }

    static void TestEmptyDbDetectionWithFakeBackend()
    {
        // Conservative source scan cases
        Assert(DbSourceScan.HasOwnMembersText("DATA_BLOCK \"Global\"\r\n{ S7_Optimized_Access := 'TRUE' }\r\nVERSION : 0.1\r\nNON_RETAIN\r\nVAR RETAIN\r\n  \"Fb\" : Bool; // comment\r\nEND_VAR\r\nBEGIN\r\nEND_DATA_BLOCK"),
            "VAR RETAIN with quoted member detected");
        Assert(DbSourceScan.HasOwnMembersText("DATA_BLOCK \"G\"\nTITLE = x\nSTRUCT\n  (* block *)\n  Val : Int;\nEND_STRUCT;\nBEGIN\nEND_DATA_BLOCK"),
            "STRUCT with member detected");
        Assert(!DbSourceScan.HasOwnMembersText("DATA_BLOCK \"EmptyStruct\"\nVERSION : 0.1\nSTRUCT\nEND_STRUCT;\nBEGIN\nEND_DATA_BLOCK"),
            "empty STRUCT is not flagged");
        Assert(!DbSourceScan.HasOwnMembersText("DATA_BLOCK \"EmptyVar\"\nVAR\nEND_VAR\nBEGIN\nEND_DATA_BLOCK"),
            "empty VAR is not flagged");
        Assert(!DbSourceScan.HasOwnMembersText("DATA_BLOCK \"X_DB\"\nVERSION : 0.1\n\"MyFB\"\nBEGIN\nEND_DATA_BLOCK"),
            "instance DB is skipped");
        Assert(!DbSourceScan.HasOwnMembersText("DATA_BLOCK \"UdtDb\"\nVERSION : 0.1\n\"MyUDT\"\nBEGIN\nEND_DATA_BLOCK"),
            "UDT DB is skipped");
        Assert(!DbSourceScan.HasOwnMembersText("DATA_BLOCK \"Bad\"\nSTRUCT\n  (* unclosed comment\n  X : Int;\nEND_STRUCT;\nBEGIN\nEND_DATA_BLOCK"),
            "unclosed comment yields false");

        string tmp = Path.Combine(Path.GetTempPath(), "s7tia-emptydb-test-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(tmp);
        try
        {
            string fullSrc = Path.Combine(tmp, "Full.db");
            string emptySrc = Path.Combine(tmp, "Empty.db");
            string instSrc = Path.Combine(tmp, "Inst.db");
            File.WriteAllText(fullSrc, "DATA_BLOCK \"X\"\r\n{ S7_Optimized_Access := 'TRUE' }\r\nVERSION : 0.1\r\nVAR\r\n  Val : Int;\r\nEND_VAR\r\nBEGIN\r\nEND_DATA_BLOCK");
            File.WriteAllText(emptySrc, "DATA_BLOCK \"Empty\"\r\nVERSION : 0.1\r\nVAR\r\nEND_VAR\r\nBEGIN\r\nEND_DATA_BLOCK");
            File.WriteAllText(instSrc, "DATA_BLOCK \"Inst\"\r\nVERSION : 0.1\r\n\"SomeFB\"\r\nBEGIN\r\nEND_DATA_BLOCK");

            var plc = new FakeObPlc();
            plc.BlockGroup.Blocks.Add(new FakeDbBlock { Name = "MadeEmpty", Number = 1, Interface = new FakeDbInterface { Members = new List<object>() } });
            plc.BlockGroup.Blocks.Add(new FakeDbBlock { Name = "MadeFull", Number = 2, Interface = new FakeDbInterface { Members = new List<object> { new object() } } });
            plc.BlockGroup.Blocks.Add(new FakeDbBlock { Name = "EmptyOk", Number = 3, Interface = new FakeDbInterface { Members = new List<object>() } });
            plc.BlockGroup.Blocks.Add(new FakeDbBlock { Name = "InstOk", Number = 4, Interface = new FakeDbInterface { Members = new List<object>() } });
            plc.BlockGroup.Blocks.Add(new FakeUnreadableDbBlock { Name = "UnreadableOk", Number = 5 });

            var files = new List<CreateFileInput>
            {
                new CreateFileInput { Name = "MadeEmpty", Path = fullSrc },
                new CreateFileInput { Name = "MadeFull", Path = fullSrc },
                new CreateFileInput { Name = "EmptyOk", Path = emptySrc },
                new CreateFileInput { Name = "InstOk", Path = instSrc },
                new CreateFileInput { Name = "UnreadableOk", Path = fullSrc },
                new CreateFileInput { Name = "madefull", Path = fullSrc },
            };
            var outcomes = files.Select(f => new CreateBlockOutcome { Name = f.Name, Ok = true }).ToList();

            ProjectWriter.CheckEmptyDbs(plc, files, outcomes);

            Assert(!outcomes[0].Ok && outcomes[0].Error == ProjectWriter.EmptyDbError,
                "empty DB with full source fails with exact message");
            Assert(outcomes[1].Ok, "full DB with full source stays ok");
            Assert(outcomes[2].Ok, "truly empty DB source stays ok");
            Assert(outcomes[3].Ok, "instance DB is not checked");
            Assert(outcomes[4].Ok, "unreadable interface does not false-fail");
            Assert(outcomes[5].Ok, "a repeated name does not throw");
        }
        finally
        {
            if (Directory.Exists(tmp)) Directory.Delete(tmp, true);
        }
    }

    sealed class FakeToParam
    {
        public string Name;
        public object Value { get; set; }
        public bool Refuse;
        public bool FailFirst;
        public int SetCalls;
        public object ReadBackOverride;
        public Action<object> OnSet;

        public FakeToParam(string name, object initial) { Name = name; Value = initial; }
    }

    sealed class FakeToParamProxy
    {
        readonly FakeToParam _inner;
        public FakeToParamProxy(FakeToParam inner) { _inner = inner; }
        public object Value
        {
            get => _inner.ReadBackOverride != null && _inner.SetCalls > 0 ? _inner.ReadBackOverride : _inner.Value;
            set
            {
                _inner.SetCalls++;
                if (_inner.Refuse) throw new InvalidOperationException("value refused");
                if (_inner.FailFirst && _inner.SetCalls == 1) throw new InvalidOperationException("retry me");
                _inner.OnSet?.Invoke(value);
                _inner.Value = value;
            }
        }
    }

    sealed class FakeToParamCollection
    {
        readonly Dictionary<string, FakeToParam> _map = new Dictionary<string, FakeToParam>(StringComparer.OrdinalIgnoreCase);
        public void Add(FakeToParam p) { _map[p.Name] = p; }
        public FakeToParamProxy Find(string name) => _map.TryGetValue(name, out var p) ? new FakeToParamProxy(p) : null;
    }

    sealed class FakeToObjectWithParams
    {
        public string Name { get; set; }
        public FakeToParamCollection Parameters { get; } = new FakeToParamCollection();
    }

    sealed class FakeToGroupWithParams
    {
        public List<object> TechnologicalObjects { get; } = new List<object>();
    }

    sealed class FakeToPlcWithParams
    {
        public FakeToGroupWithParams TechnologicalObjectGroup { get; } = new FakeToGroupWithParams();
    }

    static void TestTechParamsWithFakeBackend()
    {
        var order = new List<string>();
        var axis = new FakeToObjectWithParams { Name = "AxisA" };
        var limitV = new FakeToParam("DynamicLimits.MaxVelocity", 100.0) { OnSet = _ => order.Add("limit") };
        var defV = new FakeToParam("DynamicDefaults.Velocity", 50.0) { OnSet = _ => order.Add("default") };
        var modEn = new FakeToParam("Modulo.Enable", false);
        var equalP = new FakeToParam("Modulo.Length", 360.0);
        var retryP = new FakeToParam("LoadGear.Numerator", 1u) { FailFirst = true };
        var refuseP = new FakeToParam("Homing.ApproachVelocity", 10.0) { Refuse = true };
        var diffP = new FakeToParam("PositionControl.Kv", 1.0) { ReadBackOverride = 99.0 };
        axis.Parameters.Add(limitV);
        axis.Parameters.Add(defV);
        axis.Parameters.Add(modEn);
        axis.Parameters.Add(equalP);
        axis.Parameters.Add(retryP);
        axis.Parameters.Add(refuseP);
        axis.Parameters.Add(diffP);

        var plc = new FakeToPlcWithParams();
        plc.TechnologicalObjectGroup.TechnologicalObjects.Add(axis);

        // Intentionally give DynamicDefaults before DynamicLimits.
        var inputs = new List<TechParamInput>
        {
            new TechParamInput { Object = "AxisA", Name = "DynamicDefaults.Velocity", Type = "LReal", Value = "12.5" },
            new TechParamInput { Object = "AxisA", Name = "DynamicLimits.MaxVelocity", Type = "LReal", Value = "50.0" },
            new TechParamInput { Object = "AxisA", Name = "Modulo.Enable", Type = "Bool", Value = "true" },
            new TechParamInput { Object = "AxisA", Name = "Modulo.Length", Type = "LReal", Value = "360.0" },
            new TechParamInput { Object = "AxisA", Name = "LoadGear.Numerator", Type = "UDInt", Value = "17" },
            new TechParamInput { Object = "AxisA", Name = "Homing.ApproachVelocity", Type = "LReal", Value = "12.5" },
            new TechParamInput { Object = "AxisA", Name = "PositionControl.Kv", Type = "LReal", Value = "0.5" },
            new TechParamInput { Object = "AxisA", Name = "Missing.Param", Type = "LReal", Value = "1.0" },
        };

        var outcomes = ProjectWriter.ApplyTechParams(plc, inputs);
        Assert(outcomes.Count == 8, "expected 8 outcomes, got " + outcomes.Count);
        Assert(string.Join(",", order) == "limit,default", "DynamicLimits must run before DynamicDefaults");
        Assert(outcomes.Single(o => o.Name == "DynamicLimits.MaxVelocity").Ok && (double)limitV.Value == 50.0, "limit set");
        Assert(outcomes.Single(o => o.Name == "DynamicDefaults.Velocity").Ok && (double)defV.Value == 12.5, "default set");
        Assert(outcomes.Single(o => o.Name == "Modulo.Enable").Ok && (bool)modEn.Value, "bool set");
        Assert(outcomes.Single(o => o.Name == "Modulo.Length").Skipped && equalP.SetCalls == 0, "equal LReal skipped");
        Assert(outcomes.Single(o => o.Name == "LoadGear.Numerator").Ok && (uint)retryP.Value == 17u && retryP.SetCalls == 2, "refused row retried once");
        Assert(!outcomes.Single(o => o.Name == "Homing.ApproachVelocity").Ok && refuseP.SetCalls == 2, "persistent refusal fails after retry");
        Assert(!outcomes.Single(o => o.Name == "PositionControl.Kv").Ok, "read-back mismatch fails");
        Assert(!outcomes.Single(o => o.Name == "Missing.Param").Ok, "missing parameter fails");
    }

    static string RepoRoot()
    {
        string dir = AppContext.BaseDirectory;
        while (!string.IsNullOrEmpty(dir))
        {
            if (Directory.Exists(Path.Combine(dir, "tools", "s7tia"))) return dir;
            dir = Path.GetDirectoryName(dir);
        }
        return Directory.GetCurrentDirectory();
    }
}
