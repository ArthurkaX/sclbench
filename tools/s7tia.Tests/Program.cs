using System;
using System.Collections.Generic;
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
            var ms = all.Where(b => string.Equals(b.Name, n, StringComparison.OrdinalIgnoreCase)).ToList();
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

    public CreateResult CreateProject(string dir, string name, string device, List<CreateFileInput> files, Action<int, int, string> onProgress)
    {
        return CreateProjectWithTags(dir, name, device, files, new List<TagInput>(), onProgress);
    }

    public CreateResult CreateProjectWithTags(string dir, string name, string device, List<CreateFileInput> files, List<TagInput> tags, Action<int, int, string> onProgress)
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
            @"SetAttribute",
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
