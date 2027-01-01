using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
using System.Xml;

namespace S7Tia
{
    /// <summary>Reflection access to TIA's object model by property name.</summary>
    public static class TiaReflect
    {
        public static object GetProp(object obj, string name)
        {
            if (obj == null) return null;
            var pi = obj.GetType().GetProperty(name);
            return pi == null ? null : pi.GetValue(obj, null);
        }

        public static string GetStr(object obj, string name)
        {
            var v = GetProp(obj, name);
            return v == null ? "" : Convert.ToString(v);
        }

        public static bool GetBool(object obj, string name)
        {
            var v = GetProp(obj, name);
            return v is bool b && b;
        }

        public static int GetInt(object obj, string name)
        {
            var v = GetProp(obj, name);
            return v == null ? 0 : Convert.ToInt32(v);
        }

        public static string GetIsoDate(object obj, string name)
        {
            var v = GetProp(obj, name);
            if (v is DateTime dt) return dt.ToString("s");
            return "";
        }
    }

    /// <summary>
    /// Matches a requested block name against the blocks of a program. A number
    /// name (`FC10`, `DB20`) also finds a block renamed in TIA Portal through
    /// its kind and number.
    /// </summary>
    public static class BlockLookup
    {
        public static List<BlockEntry> Match(IEnumerable<BlockEntry> all, string name)
        {
            var list = all.ToList();
            var byName = list.Where(b => string.Equals(b.Name, name, StringComparison.OrdinalIgnoreCase)).ToList();
            if (byName.Count > 0) return byName;
            string key = (name ?? "").Trim();
            int split = 0;
            while (split < key.Length && char.IsLetter(key[split])) split++;
            if (split == 0 || split == key.Length) return byName;
            int number;
            if (!int.TryParse(key.Substring(split), out number)) return byName;
            string prefix = key.Substring(0, split).ToUpperInvariant();
            if (prefix == "DB")
            {
                return list.Where(b =>
                    b.Number == number &&
                    (string.Equals(b.Kind, "DB", StringComparison.OrdinalIgnoreCase) ||
                     b.Kind != null && b.Kind.IndexOf("DB", StringComparison.OrdinalIgnoreCase) >= 0))
                    .ToList();
            }
            return list.Where(b =>
                b.Number == number &&
                b.Kind != null && b.Kind.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)).ToList();
        }
    }

    public static class ExportPaths
    {
        static readonly HashSet<string> ReservedNames = new HashSet<string>(StringComparer.OrdinalIgnoreCase)
        {
            "CON", "PRN", "AUX", "NUL",
            "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
            "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"
        };

        static readonly HashSet<char> BadChars = new HashSet<char>(
            new[] { '/', '\\', ':', '*', '?', '"', '<', '>', '|' }
        );

        public static string SanitizeStem(string name)
        {
            if (string.IsNullOrEmpty(name)) return "_block";
            var sb = new StringBuilder(name.Length);
            foreach (char c in name)
            {
                if (c < 0x20 || BadChars.Contains(c)) sb.Append('_');
                else sb.Append(c);
            }
            string s = sb.ToString().TrimEnd('.', ' ');
            if (s.Length == 0) s = "_block";
            int dot = s.IndexOf('.');
            string head = dot >= 0 ? s.Substring(0, dot) : s;
            if (ReservedNames.Contains(head)) s = "_" + s;
            return s;
        }

        public static string PickUniquePath(string dir, string blockName, string ext, HashSet<string> usedFilesLower)
        {
            string fullDir = Path.GetFullPath(dir);
            if (!fullDir.EndsWith(Path.DirectorySeparatorChar.ToString()))
                fullDir += Path.DirectorySeparatorChar;
            string stem = SanitizeStem(blockName);
            string candidate = stem + ext;
            int n = 2;
            while (!usedFilesLower.Add(candidate.ToLowerInvariant()))
            {
                candidate = stem + "_" + n + ext;
                n++;
            }
            string fullPath = Path.GetFullPath(Path.Combine(fullDir, candidate));
            if (!fullPath.StartsWith(fullDir, StringComparison.OrdinalIgnoreCase))
                throw new InvalidOperationException("export path escapes dir: " + blockName);
            return fullPath;
        }
    }

    public static class OpennessSelector
    {
        static readonly Regex PortalVerRe = new Regex(@"Portal\s+(V\d+(?:\.\d+)?)", RegexOptions.IgnoreCase);

        static Version ParseVer(string v)
        {
            if (string.IsNullOrWhiteSpace(v)) return new Version(0, 0);
            string s = v.Trim().TrimStart('v', 'V');
            if (Version.TryParse(s, out Version parsed)) return parsed;
            if (int.TryParse(s, out int major)) return new Version(major, 0);
            return new Version(0, 0);
        }

        public static OpennessVersion PickVersion(IList<OpennessVersion> versions, string processPath)
        {
            if (versions == null || versions.Count == 0) return null;
            if (!string.IsNullOrWhiteSpace(processPath))
            {
                var m = PortalVerRe.Match(processPath);
                if (m.Success)
                {
                    string portalTag = "Portal " + m.Groups[1].Value;
                    var matching = versions
                        .Where(v => (v.Path ?? "").IndexOf(portalTag, StringComparison.OrdinalIgnoreCase) >= 0)
                        .OrderByDescending(v => ParseVer(v.Version))
                        .FirstOrDefault();
                    if (matching != null) return matching;
                }
            }
            return versions.OrderByDescending(v => ParseVer(v.Version)).First();
        }
    }

    public sealed class ParsedDeviceId
    {
        public string OrderNumber;
        public string Firmware;
        public string Family;
    }

    public static class DeviceIds
    {
        public static ParsedDeviceId Parse(string rawItemTypeId, string rawDeviceTypeId)
        {
            string s = (rawItemTypeId ?? "").Trim();
            if (s.StartsWith("OrderNumber:", StringComparison.OrdinalIgnoreCase))
                s = s.Substring("OrderNumber:".Length);
            string orderNo = s;
            string fw = "";
            int slash = s.IndexOf('/');
            if (slash >= 0)
            {
                orderNo = s.Substring(0, slash).Trim();
                fw = s.Substring(slash + 1).Trim();
            }
            string family = InferFamily(orderNo, rawDeviceTypeId);
            return new ParsedDeviceId
            {
                OrderNumber = orderNo,
                Firmware = fw,
                Family = family
            };
        }

        static string InferFamily(string orderNo, string rawDeviceTypeId)
        {
            string u = (orderNo ?? "").ToUpperInvariant();
            if (u.StartsWith("6ES7 3") || u.StartsWith("6ES73")) return "S7-300";
            if (u.StartsWith("6ES7 4") || u.StartsWith("6ES74")) return "S7-400";
            if (u.StartsWith("6ES7 2") || u.StartsWith("6ES72")) return "S7-1200";
            if (u.StartsWith("6ES7 5") || u.StartsWith("6ES75")) return "S7-1500";
            return rawDeviceTypeId ?? "";
        }
    }

    public sealed class ProjectClosedException : Exception
    {
        public ProjectClosedException(string message, Exception inner = null) : base(message, inner) { }
    }

    public static class CreatePlan
    {
        public const int MaxPasses = 4;
        public const string ProjectClosedPrefix = "the project was closed in TIA Portal during the import";

        public static bool IsXmlFile(string path) =>
            string.Equals(Path.GetExtension(path), ".xml", StringComparison.OrdinalIgnoreCase);

        /// <summary>
        /// Name of the external source of a block. TIA Portal refuses a source name such as
        /// "Valves[0..100].db" ("wrong format"); the block keeps its own name, which is in the text.
        /// </summary>
        public static string SourceName(string block, string path, ICollection<string> used)
        {
            var chars = (block ?? "").Select(c => char.IsLetterOrDigit(c) || c == '_' || c == '-' || c == ' ' ? c : '_');
            string stem = new string(chars.ToArray()).Trim();
            if (stem.Length == 0) stem = "source";
            string ext = Path.GetExtension(path);
            string name = stem + ext;
            for (int n = 2; used.Any(u => string.Equals(u, name, StringComparison.OrdinalIgnoreCase)); n++)
                name = stem + "_" + n + ext;
            used.Add(name);
            return name;
        }

        public static string ProjectClosedError(int done, int total) =>
            string.Format("{0} ({1} of {2} blocks done)", ProjectClosedPrefix, done, total);

        /// <summary>
        /// Walks TargetInvocationException/InnerException and checks for TIA's
        /// EngineeringObjectDisposedException (by type name, language-independent)
        /// or System.ObjectDisposedException.
        /// </summary>
        public static bool IsDisposedException(Exception ex)
        {
            while (ex != null)
            {
                if (ex is ObjectDisposedException || ex is ProjectClosedException)
                    return true;
                Type t = ex.GetType();
                if (t.Name == "EngineeringObjectDisposedException" ||
                    t.FullName == "Siemens.Engineering.EngineeringObjectDisposedException")
                    return true;
                ex = ex.InnerException;
            }
            return false;
        }

        /// <summary>
        /// Pre-flight checks before any project or directory write.
        /// </summary>
        public static void ValidatePreflight(
            int openProjectCount,
            string dir,
            string name,
            string device,
            List<CreateFileInput> files)
        {
            if (openProjectCount > 0)
                throw new InvalidOperationException("TIA Portal already has an open project; close it yourself before creating a new one");
            if (string.IsNullOrWhiteSpace(dir))
                throw new ArgumentException("dir is required");
            if (string.IsNullOrWhiteSpace(name))
                throw new ArgumentException("name is required");
            if (string.IsNullOrWhiteSpace(device))
                throw new ArgumentException("device is required");
            string target = Path.Combine(dir, name);
            if (Directory.Exists(target) || File.Exists(target))
                throw new InvalidOperationException("target project path already exists: " + target);
            if (files == null || files.Count == 0)
                throw new ArgumentException("no input files given");
            foreach (var f in files)
            {
                if (string.IsNullOrWhiteSpace(f.Name) || string.IsNullOrWhiteSpace(f.Path))
                    throw new ArgumentException("every input file needs name and path");
                if (!File.Exists(f.Path))
                    throw new FileNotFoundException("input file not found: " + f.Path, f.Path);
            }
        }

        /// <summary>
        /// The files whose block was refused, in their order; what one needs is dropped once
        /// that block is in the project.
        /// </summary>
        public static List<CreateFileInput> Refused(List<CreateFileInput> files, List<CreateBlockOutcome> outcomes)
        {
            var ok = new HashSet<string>(
                outcomes.Where(o => o.Ok).Select(o => o.Name), StringComparer.OrdinalIgnoreCase);
            return files.Where(f => !ok.Contains(f.Name)).Select(f => new CreateFileInput
            {
                Name = f.Name,
                Path = f.Path,
                Needs = !string.IsNullOrEmpty(f.Needs) && ok.Contains(f.Needs) ? null : f.Needs
            }).ToList();
        }

        /// <summary>The first round's outcomes with those of a later round in their place.</summary>
        public static List<CreateBlockOutcome> Merge(List<CreateBlockOutcome> first, List<CreateBlockOutcome> later)
        {
            var byName = later.ToDictionary(o => o.Name, StringComparer.OrdinalIgnoreCase);
            return first.Select(o => byName.TryGetValue(o.Name, out var now) ? now : o).ToList();
        }

        /// <summary>
        /// The outcomes of the round that kept refused blocks in the project, after the compile that
        /// followed: a kept block TIA does not call consistent failed, with why it was refused.
        /// </summary>
        public static List<CreateBlockOutcome> JudgeKept(
            List<CreateBlockOutcome> before,
            List<CreateBlockOutcome> kept,
            Func<string, bool> consistent)
        {
            var why = before.ToDictionary(o => o.Name, o => o.Error, StringComparer.OrdinalIgnoreCase);
            return kept.Select(o => !o.Ok || consistent(o.Name) ? o : new CreateBlockOutcome
            {
                Name = o.Name,
                Ok = false,
                Error = "kept in the project but not consistent, open it there: " +
                    (why.TryGetValue(o.Name, out var error) ? error : "")
            }).ToList();
        }

        /// <summary>
        /// Multi-pass import loop with `needs` gating. Stops early when a pass
        /// makes no progress or when `importOne` throws `ProjectClosedException`.
        /// An instance DB whose required FB was not imported is never passed to
        /// `importOne` and reports the missing FB.
        /// </summary>
        public static List<CreateBlockOutcome> ImportLoop(
            List<CreateFileInput> files,
            Func<CreateFileInput, string> importOne,
            Action<int, int, string> onProgress)
        {
            return ImportLoop(files, importOne, onProgress, out _, out _);
        }

        public static List<CreateBlockOutcome> ImportLoop(
            List<CreateFileInput> files,
            Func<CreateFileInput, string> importOne,
            Action<int, int, string> onProgress,
            out bool projectClosed,
            out int doneCount)
        {
            var todo = new List<CreateFileInput>(files);
            var okBlocks = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            var outcomes = new Dictionary<string, CreateBlockOutcome>(StringComparer.OrdinalIgnoreCase);
            var lastErr = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            int total = files.Count;
            int done = 0;
            projectClosed = false;

            for (int pass = 1; pass <= MaxPasses && todo.Count > 0 && !projectClosed; pass++)
            {
                var left = new List<CreateFileInput>();
                int progressThisPass = 0;
                foreach (var entry in todo)
                {
                    if (!string.IsNullOrEmpty(entry.Needs) && !okBlocks.Contains(entry.Needs))
                    {
                        lastErr[entry.Name] = "skipped: missing " + entry.Needs;
                        left.Add(entry);
                        continue;
                    }
                    string err;
                    try
                    {
                        err = importOne(entry);
                    }
                    catch (Exception ex) when (IsDisposedException(ex))
                    {
                        projectClosed = true;
                        break;
                    }
                    if (err == null)
                    {
                        okBlocks.Add(entry.Name);
                        outcomes[entry.Name] = new CreateBlockOutcome { Name = entry.Name, Ok = true };
                        progressThisPass++;
                        done++;
                        onProgress?.Invoke(done, total, entry.Name);
                    }
                    else
                    {
                        lastErr[entry.Name] = OneLine(err);
                        left.Add(entry);
                    }
                }
                if (projectClosed || progressThisPass == 0) break;
                todo = left;
            }

            doneCount = done;
            foreach (var entry in files)
            {
                if (outcomes.ContainsKey(entry.Name))
                    continue;
                string err;
                if (projectClosed)
                    err = "not imported: project was closed";
                else if (!string.IsNullOrEmpty(entry.Needs) && !okBlocks.Contains(entry.Needs))
                    err = "skipped: missing " + entry.Needs;
                else if (!lastErr.TryGetValue(entry.Name, out err) || string.IsNullOrEmpty(err))
                    err = "import failed";
                outcomes[entry.Name] = new CreateBlockOutcome { Name = entry.Name, Ok = false, Error = err };
            }

            var ordered = new List<CreateBlockOutcome>(files.Count);
            foreach (var entry in files)
            {
                if (outcomes.TryGetValue(entry.Name, out var o))
                    ordered.Add(o);
            }
            return ordered;
        }

        public static string OneLine(string s)
        {
            if (string.IsNullOrEmpty(s)) return "";
            return s.Replace("\r\n", " | ").Replace("\n", " | ").Replace("\r", " | ");
        }
    }

    /// <summary>
    /// TIA's compile messages are a tree: a block node carries the block path,
    /// and its line message carries only the line number. Build the log path
    /// "FB223 15" from the tree, keeping the line number when no block is
    /// known.
    /// </summary>
    public static class CompileMessagePaths
    {
        static bool IsLine(string part)
        {
            if (string.IsNullOrEmpty(part)) return false;
            foreach (char c in part)
                if (c < '0' || c > '9') return false;
            return true;
        }

        static string[] Parts(string path) =>
            (path ?? "").Split(new[] { '/', '\\' }, StringSplitOptions.RemoveEmptyEntries);

        static string ShortBlock(string block)
        {
            string b = (block ?? "").Trim();
            int open = b.LastIndexOf(" (", StringComparison.Ordinal);
            if (open > 0 && b.EndsWith(")", StringComparison.Ordinal))
            {
                string left = b.Substring(0, open).Trim();
                string inner = b.Substring(open + 2, b.Length - open - 3).Trim();
                if (left.Length > 0 && string.Equals(left, inner, StringComparison.OrdinalIgnoreCase))
                    return left;
            }
            return b;
        }

        static string LastBlock(string[] parts)
        {
            for (int i = parts.Length - 1; i >= 0; i--)
            {
                string part = parts[i].Trim();
                if (part.Length > 0 && !IsLine(part)) return ShortBlock(part);
            }
            return "";
        }

        public static string BlockOf(string path) => LastBlock(Parts(path));

        /// <summary>The block inherited by the children of this tree node.</summary>
        public static string Inherit(string block, string path)
        {
            if (string.IsNullOrEmpty(path)) return ShortBlock(block);
            if (IsLine(path.Trim())) return ShortBlock(block);
            string found = LastBlock(Parts(path));
            return string.IsNullOrEmpty(found) ? ShortBlock(block) : found;
        }

        /// <summary>The logged path: "FB223 15", or just the line if no block is known.</summary>
        public static string Combine(string block, string path)
        {
            string p = (path ?? "").Trim();
            if (p.Length == 0) return "";
            string[] parts = Parts(p);
            if (parts.Length == 0) return p;
            string last = parts[parts.Length - 1].Trim();
            if (!IsLine(last)) return ShortBlock(p);
            string own = parts.Length > 1 ? LastBlock(parts) : "";
            if (!string.IsNullOrEmpty(own) && own != last) block = own;
            block = ShortBlock(block);
            return block.Length == 0 ? last : block + " " + last;
        }
    }

    /// <summary>
    /// Collects distinct culture names from SimaticML XML files (`&lt;Culture&gt;`)
    /// using XmlReader with DTD processing prohibited. Malformed XML files are
    /// skipped so the block import can report its own error.
    /// </summary>
    public static class ProjectCultures
    {
        public static List<string> CollectFromFiles(IEnumerable<CreateFileInput> files, Action<string> log = null)
        {
            var result = new List<string>();
            var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            if (files == null) return result;
            foreach (var entry in files)
            {
                if (entry == null || string.IsNullOrEmpty(entry.Path) || !CreatePlan.IsXmlFile(entry.Path))
                    continue;
                CollectFromXmlFile(entry.Path, result, seen, log);
            }
            return result;
        }

        static void CollectFromXmlFile(string path, List<string> result, HashSet<string> seen, Action<string> log)
        {
            try
            {
                using (var textReader = new StreamReader(path))
                using (var reader = new XmlTextReader(textReader)
                {
                    DtdProcessing = DtdProcessing.Prohibit,
                    XmlResolver = null,
                    WhitespaceHandling = WhitespaceHandling.None
                })
                {
                    while (reader.Read())
                    {
                        if (reader.NodeType == XmlNodeType.Element &&
                            string.Equals(reader.LocalName, "Culture", StringComparison.OrdinalIgnoreCase))
                        {
                            string value = reader.ReadElementContentAsString().Trim();
                            if (value.Length > 0 && seen.Add(value))
                                result.Add(value);
                        }
                    }
                }
            }
            catch (Exception ex) when (ex is XmlException || ex is IOException || ex is UnauthorizedAccessException || ex is InvalidOperationException)
            {
                log?.Invoke("LANGUAGE   could not read cultures from " + Path.GetFileName(path) + ": " + CreatePlan.OneLine(ex.Message));
            }
        }

        public static string CultureNameOf(object language)
        {
            if (language == null) return "";
            object culture = TiaReflect.GetProp(language, "Culture");
            if (culture is CultureInfo ci) return ci.Name;
            if (culture != null)
            {
                string name = TiaReflect.GetStr(culture, "Name");
                if (!string.IsNullOrEmpty(name)) return name;
                return culture.ToString();
            }
            return "";
        }
    }

    /// <summary>
    /// Small conservative scan of a `.db` source file to tell whether it declares
    /// its own top-level members (`STRUCT` or `VAR` section containing at least one
    /// member declaration). Returns false when uncertain so instance DBs, UDT DBs,
    /// and unusual formatting never trigger false failures.
    /// </summary>
    public static class DbSourceScan
    {
        public static bool IsDbFile(string path) =>
            string.Equals(Path.GetExtension(path), ".db", StringComparison.OrdinalIgnoreCase);

        public static bool HasOwnMembers(string path)
        {
            if (string.IsNullOrEmpty(path) || !IsDbFile(path) || !File.Exists(path))
                return false;
            try
            {
                return HasOwnMembersText(File.ReadAllText(path));
            }
            catch
            {
                return false;
            }
        }

        public static bool HasOwnMembersText(string text)
        {
            if (string.IsNullOrWhiteSpace(text)) return false;
            string cleaned = StripCommentsAndAttributes(text);
            if (cleaned == null) return false;

            int bodyStart = FindDbHeaderEnd(cleaned);
            if (bodyStart < 0) return false;

            return ScanDeclSection(cleaned, bodyStart);
        }

        static string StripCommentsAndAttributes(string text)
        {
            var sb = new StringBuilder(text.Length);
            int i = 0;
            while (i < text.Length)
            {
                char c = text[i];
                if (c == '\'' || c == '"')
                {
                    char quote = c;
                    sb.Append(c);
                    i++;
                    bool closed = false;
                    while (i < text.Length)
                    {
                        char q = text[i];
                        sb.Append(q);
                        i++;
                        if (q == quote) { closed = true; break; }
                    }
                    if (!closed) return null;
                    continue;
                }
                if (c == '/' && i + 1 < text.Length && text[i + 1] == '/')
                {
                    while (i < text.Length && text[i] != '\n') i++;
                    continue;
                }
                if (c == '(' && i + 1 < text.Length && text[i + 1] == '*')
                {
                    i += 2;
                    bool closed = false;
                    while (i + 1 < text.Length)
                    {
                        if (text[i] == '*' && text[i + 1] == ')') { i += 2; closed = true; break; }
                        i++;
                    }
                    if (!closed) return null;
                    sb.Append(' ');
                    continue;
                }
                if (c == '{')
                {
                    i++;
                    bool closed = false;
                    while (i < text.Length)
                    {
                        if (text[i] == '}') { i++; closed = true; break; }
                        i++;
                    }
                    if (!closed) return null;
                    sb.Append(' ');
                    continue;
                }
                sb.Append(c);
                i++;
            }
            return sb.ToString();
        }

        static int FindDbHeaderEnd(string text)
        {
            string[] lines = text.Split('\n');
            int offset = 0;
            for (int li = 0; li < lines.Length; li++)
            {
                string line = lines[li].TrimEnd('\r');
                string trimmed = line.Trim();
                int nextOffset = offset + lines[li].Length + 1;
                if (trimmed.Length == 0)
                {
                    offset = nextOffset;
                    continue;
                }
                if (trimmed.StartsWith("DATA_BLOCK", StringComparison.OrdinalIgnoreCase) &&
                    (trimmed.Length == 10 || char.IsWhiteSpace(trimmed[10])))
                {
                    return nextOffset;
                }
                offset = nextOffset;
            }
            return -1;
        }

        static bool ScanDeclSection(string text, int start)
        {
            if (start >= text.Length) return false;
            string[] lines = text.Substring(start).Split('\n');
            bool inSection = false;
            bool isVar = false;
            bool sawHeaderMeta = false;
            int structDepth = 0;

            foreach (string raw in lines)
            {
                string trimmed = raw.Trim();
                if (trimmed.Length == 0) continue;

                string first = FirstWord(trimmed);
                if (!inSection)
                {
                    if (string.Equals(first, "BEGIN", StringComparison.OrdinalIgnoreCase) ||
                        string.Equals(first, "END_DATA_BLOCK", StringComparison.OrdinalIgnoreCase))
                        return false;
                    if (string.Equals(first, "TITLE", StringComparison.OrdinalIgnoreCase) ||
                        string.Equals(first, "AUTHOR", StringComparison.OrdinalIgnoreCase) ||
                        string.Equals(first, "FAMILY", StringComparison.OrdinalIgnoreCase) ||
                        string.Equals(first, "NAME", StringComparison.OrdinalIgnoreCase) ||
                        string.Equals(first, "VERSION", StringComparison.OrdinalIgnoreCase) ||
                        string.Equals(first, "NON_RETAIN", StringComparison.OrdinalIgnoreCase) ||
                        string.Equals(first, "RETAIN", StringComparison.OrdinalIgnoreCase) ||
                        string.Equals(first, "READ_ONLY", StringComparison.OrdinalIgnoreCase) ||
                        string.Equals(first, "UNLINKED", StringComparison.OrdinalIgnoreCase) ||
                        string.Equals(first, "KNOW_HOW_PROTECT", StringComparison.OrdinalIgnoreCase))
                    {
                        sawHeaderMeta = true;
                        continue;
                    }
                    if (string.Equals(first, "STRUCT", StringComparison.OrdinalIgnoreCase))
                    {
                        inSection = true;
                        isVar = false;
                        structDepth = 1;
                        continue;
                    }
                    if (string.Equals(first, "VAR", StringComparison.OrdinalIgnoreCase))
                    {
                        inSection = true;
                        isVar = true;
                        continue;
                    }
                    // Anything else before STRUCT/VAR is an instance DB or UDT DB type line.
                    if (sawHeaderMeta || trimmed.Length > 0)
                        return false;
                }
                else
                {
                    if (string.Equals(first, "END_STRUCT", StringComparison.OrdinalIgnoreCase))
                    {
                        if (!isVar)
                        {
                            structDepth--;
                            if (structDepth == 0) inSection = false;
                        }
                        continue;
                    }
                    if (string.Equals(first, "END_VAR", StringComparison.OrdinalIgnoreCase))
                    {
                        if (isVar) inSection = false;
                        continue;
                    }
                    if (string.Equals(first, "BEGIN", StringComparison.OrdinalIgnoreCase) ||
                        string.Equals(first, "END_DATA_BLOCK", StringComparison.OrdinalIgnoreCase))
                        return false;
                    if (HasColonOutsideQuotes(trimmed))
                        return true;
                }
            }
            return false;
        }

        static string FirstWord(string s)
        {
            int i = 0;
            while (i < s.Length && (char.IsLetterOrDigit(s[i]) || s[i] == '_')) i++;
            return s.Substring(0, i);
        }

        static bool HasColonOutsideQuotes(string s)
        {
            bool inDouble = false;
            bool inSingle = false;
            for (int i = 0; i < s.Length; i++)
            {
                char c = s[i];
                if (c == '"' && !inSingle) inDouble = !inDouble;
                else if (c == '\'' && !inDouble) inSingle = !inSingle;
                else if (c == ':' && !inDouble && !inSingle)
                {
                    // Ignore ':=' assignment.
                    if (i + 1 < s.Length && s[i + 1] == '=') { i++; continue; }
                    return true;
                }
            }
            return false;
        }
    }
}
