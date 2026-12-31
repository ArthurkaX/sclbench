using System;
using System.Collections.Generic;
using System.IO;

namespace S7Tia
{
    public sealed class Server
    {
        public const int ProtocolVersion = 2;
        public const string HelperVersion = "0.2.0";

        readonly ITiaBackend _backend;
        readonly TextReader _input;
        readonly TextWriter _output;

        public Server(ITiaBackend backend, TextReader input, TextWriter output)
        {
            _backend = backend;
            _input = input;
            _output = output;
        }

        public int Run()
        {
            string line;
            while ((line = _input.ReadLine()) != null)
            {
                if (string.IsNullOrWhiteSpace(line)) continue;
                ulong id = 0;
                bool quit = false;
                try
                {
                    var obj = Json.Parse(line) as Dictionary<string, object>;
                    if (obj == null) throw new FormatException("request must be a JSON object");
                    id = GetUlong(obj, "id");
                    string op = GetString(obj, "op");
                    object reply = Dispatch(id, op, obj, out quit);
                    WriteOk(id, reply);
                }
                catch (AttachRefusedException ex)
                {
                    WriteErr(id, "permission refused: " + ex.Message);
                }
                catch (Exception ex)
                {
                    WriteErr(id, ex.Message);
                }
                if (quit) return 0;
            }
            return 0;
        }

        object Dispatch(ulong id, string op, Dictionary<string, object> req, out bool quit)
        {
            quit = false;
            switch (op)
            {
                case "hello":
                    return BuildHello();
                case "processes":
                    return BuildProcesses();
                case "attach":
                    int pid = (int)GetLong(req, "pid");
                    _backend.Attach(pid);
                    return new Dictionary<string, object> { { "pid", pid }, { "attached", true } };
                case "programs":
                    return BuildPrograms();
                case "blocks":
                    return BuildBlocks(GetString(req, "program"));
                case "export":
                    return BuildExport(id, req);
                case "create":
                    return BuildCreate(id, req);
                case "quit":
                    quit = true;
                    return "bye";
                default:
                    throw new InvalidOperationException("unknown op: " + op);
            }
        }

        object BuildHello()
        {
            var vers = new List<object>();
            foreach (var v in _backend.FindOpennessVersions())
            {
                vers.Add(new Dictionary<string, object>
                {
                    { "version", v.Version ?? "" },
                    { "path", v.Path ?? "" }
                });
            }
            var warns = new List<object>();
            foreach (var w in _backend.GetWarnings())
            {
                if (!string.IsNullOrEmpty(w)) warns.Add(w);
            }
            return new Dictionary<string, object>
            {
                { "protocol", ProtocolVersion },
                { "version", HelperVersion },
                { "pointer_bits", IntPtr.Size * 8 },
                { "openness", vers },
                { "warnings", warns }
            };
        }

        object BuildProcesses()
        {
            var list = new List<object>();
            foreach (var p in _backend.ListProcesses())
            {
                list.Add(new Dictionary<string, object>
                {
                    { "pid", p.Pid },
                    { "project_path", p.ProjectPath ?? "" },
                    { "mode", p.Mode ?? "" }
                });
            }
            return list;
        }

        object BuildPrograms()
        {
            var list = new List<object>();
            foreach (var p in _backend.ListPrograms())
            {
                list.Add(new Dictionary<string, object>
                {
                    { "id", p.Id ?? "" },
                    { "name", p.Name ?? "" },
                    { "order_number", p.OrderNumber ?? "" },
                    { "firmware", p.Firmware ?? "" },
                    { "family", p.Family ?? "" }
                });
            }
            return list;
        }

        object BuildBlocks(string program)
        {
            var list = new List<object>();
            foreach (var b in _backend.ListBlocks(program))
            {
                list.Add(new Dictionary<string, object>
                {
                    { "name", b.Name ?? "" },
                    { "kind", b.Kind ?? "" },
                    { "number", b.Number },
                    { "language", b.Language ?? "" },
                    { "folder", b.Folder ?? "" },
                    { "consistent", b.Consistent },
                    { "know_how", b.KnowHow },
                    { "modified", b.Modified ?? "" },
                    { "code_modified", b.CodeModified ?? "" }
                });
            }
            return list;
        }

        object BuildExport(ulong id, Dictionary<string, object> req)
        {
            string program = GetString(req, "program");
            string dir = GetString(req, "dir");
            if (string.IsNullOrWhiteSpace(dir)) throw new ArgumentException("dir is required");
            if (Directory.Exists(dir))
            {
                if (Directory.GetFileSystemEntries(dir).Length > 0)
                    throw new InvalidOperationException("export dir is not empty: " + dir);
            }
            else
            {
                Directory.CreateDirectory(dir);
            }
            var names = new List<string>();
            if (req.TryGetValue("names", out object rawNames) && rawNames is List<object> arr)
            {
                foreach (var x in arr)
                {
                    if (x != null) names.Add(Convert.ToString(x));
                }
            }
            var outcomes = _backend.ExportBlocks(program, names, dir, (done, total, item) =>
            {
                WriteProgress(id, "generate", done, total, item);
            });
            var list = new List<object>();
            foreach (var o in outcomes)
            {
                var d = new Dictionary<string, object> { { "name", o.Name ?? "" } };
                if (!string.IsNullOrEmpty(o.Kind)) d["kind"] = o.Kind;
                if (o.Error != null) d["error"] = o.Error;
                else d["ok"] = o.OkFile ?? "";
                if (o.KnowHow) d["know_how"] = true;
                list.Add(d);
            }
            return list;
        }

        object BuildCreate(ulong id, Dictionary<string, object> req)
        {
            string dir = GetString(req, "dir");
            string name = GetString(req, "name");
            string device = GetString(req, "device");
            var files = new List<CreateFileInput>();
            if (req.TryGetValue("files", out object rawFiles) && rawFiles is List<object> arr)
            {
                foreach (var item in arr)
                {
                    if (item is Dictionary<string, object> fd)
                    {
                        var f = new CreateFileInput
                        {
                            Name = GetString(fd, "name"),
                            Path = GetString(fd, "path"),
                            Needs = fd.TryGetValue("needs", out object nv) && nv != null ? Convert.ToString(nv) : null
                        };
                        files.Add(f);
                    }
                }
            }
            var tags = new List<TagInput>();
            if (req.TryGetValue("tags", out object rawTags) && rawTags is List<object> tarr)
            {
                foreach (var item in tarr)
                {
                    if (item is Dictionary<string, object> td)
                    {
                        tags.Add(new TagInput
                        {
                            Name = GetString(td, "name"),
                            DataType = GetString(td, "type"),
                            Address = GetString(td, "address"),
                            Comment = GetString(td, "comment")
                        });
                    }
                }
            }
            Action<int, int, string> progress = (done, total, item) =>
            {
                WriteProgress(id, "import", done, total, item);
            };
            CreateResult res;
            if (tags.Count > 0 && _backend is ITagBackend tagBackend)
                res = tagBackend.CreateProjectWithTags(dir, name, device, files, tags, progress);
            else
                res = _backend.CreateProject(dir, name, device, files, progress);
            var blocks = new List<object>();
            foreach (var b in res.Blocks)
            {
                var d = new Dictionary<string, object>
                {
                    { "name", b.Name ?? "" },
                    { "ok", b.Ok }
                };
                if (!string.IsNullOrEmpty(b.Error)) d["error"] = b.Error;
                blocks.Add(d);
            }
            var msgs = new List<object>();
            foreach (var m in res.Messages)
            {
                msgs.Add(new Dictionary<string, object>
                {
                    { "path", m.Path ?? "" },
                    { "description", m.Description ?? "" }
                });
            }
            var tagFailures = new List<object>();
            foreach (var f in res.TagFailures)
            {
                tagFailures.Add(new Dictionary<string, object>
                {
                    { "name", f.Name ?? "" },
                    { "error", f.Error ?? "" }
                });
            }
            var tagCommentFailures = new List<object>();
            foreach (var f in res.TagCommentFailures)
            {
                tagCommentFailures.Add(new Dictionary<string, object>
                {
                    { "name", f.Name ?? "" },
                    { "error", f.Error ?? "" }
                });
            }
            var outObj = new Dictionary<string, object>
            {
                { "project_path", res.ProjectPath ?? "" },
                { "compile_state", res.CompileState ?? "" },
                { "errors", res.Errors },
                { "warnings", res.Warnings },
                { "messages", msgs },
                { "blocks", blocks },
                { "tags", res.Tags },
                { "tags_failed", res.TagsFailed },
                { "tag_failures", tagFailures },
                { "tag_comment_failures", tagCommentFailures }
            };
            if (!string.IsNullOrEmpty(res.Error)) outObj["error"] = res.Error;
            return outObj;
        }

        void WriteOk(ulong id, object val)
        {
            var msg = new Dictionary<string, object> { { "id", id }, { "ok", val } };
            WriteLine(msg);
        }

        void WriteErr(ulong id, string err)
        {
            var msg = new Dictionary<string, object> { { "id", id }, { "err", err ?? "error" } };
            WriteLine(msg);
        }

        void WriteProgress(ulong id, string phase, int done, int total, string item)
        {
            var prog = new Dictionary<string, object>
            {
                { "phase", phase },
                { "done", done },
                { "total", total }
            };
            if (!string.IsNullOrEmpty(item)) prog["item"] = item;
            var msg = new Dictionary<string, object> { { "id", id }, { "progress", prog } };
            WriteLine(msg);
        }

        void WriteLine(Dictionary<string, object> msg)
        {
            _output.WriteLine(Json.Stringify(msg));
            _output.Flush();
        }

        static string GetString(Dictionary<string, object> d, string key)
        {
            if (!d.TryGetValue(key, out object v) || v == null)
                throw new ArgumentException("missing field: " + key);
            return Convert.ToString(v);
        }

        static long GetLong(Dictionary<string, object> d, string key)
        {
            if (!d.TryGetValue(key, out object v) || v == null)
                throw new ArgumentException("missing field: " + key);
            return Convert.ToInt64(v);
        }

        static ulong GetUlong(Dictionary<string, object> d, string key)
        {
            if (!d.TryGetValue(key, out object v) || v == null)
                return 0;
            return Convert.ToUInt64(v);
        }
    }
}
