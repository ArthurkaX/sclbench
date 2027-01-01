using System;
using System.Collections.Generic;

namespace S7Tia
{
    public sealed class ProcessInfo
    {
        public int Pid;
        public string ProjectPath;
        public string Mode;
    }

    public sealed class ProgramInfo
    {
        public string Id;
        public string Name;
        public string OrderNumber;
        public string Firmware;
        public string Family;
    }

    public sealed class BlockEntry
    {
        public string Name;
        public string Kind;
        public int Number;
        public string Language;
        public string Folder;
        public bool Consistent;
        public bool KnowHow;
        public string Modified;
        public string CodeModified;
    }

    public sealed class BlockRename
    {
        /// <summary>The block's current number name in the project (`FC10`).</summary>
        public string Block;
        /// <summary>The name the block gets in TIA Portal.</summary>
        public string Name;
    }

    public sealed class BlockRenameOutcome
    {
        public string Block;
        public string Name;
        public bool Ok;
        public string Error;
    }

    public sealed class ExportOutcome
    {
        public string Name;
        public string Kind;
        public string OkFile;
        public string Error;
        public bool KnowHow;
    }

    public sealed class CreateFileInput
    {
        public string Name;
        public string Path;
        public string Needs;
    }

    public sealed class CreateBlockOutcome
    {
        public string Name;
        public bool Ok;
        public string Error;
    }

    public sealed class TagInput
    {
        public string Name;
        public string DataType;
        public string Address;
        public string Comment;
    }

    public sealed class TagFailure
    {
        public string Name;
        public string Error;
    }

    public sealed class TechObjectInput
    {
        public string Name;
        public string Type;
        public string Version;
        public int? Number;
    }

    public sealed class TechObjectOutcome
    {
        public string Name;
        public string Type;
        public string Version;
        public int? Number;
        public bool Ok;
        public string Error;
        public string NumberError;
    }

    public sealed class TechParamInput
    {
        public string Object;
        public string Name;
        public string Type;
        public string Value;
    }

    public sealed class TechParamOutcome
    {
        public string Object;
        public string Name;
        public string Value;
        public bool Ok;
        public bool Skipped;
        public string Error;
    }

    public sealed class ObAttributeInput
    {
        public string Block;
        public long? CycleUs;
        public long? PhaseUs;
        public int? Priority;
    }

    public sealed class ObAttributeOutcome
    {
        public string Block;
        public string Attribute;
        public long Value;
        public bool Ok;
        public bool Skipped;
        public string Error;
    }

    public sealed class CompileMessage
    {
        public string Path;
        public string Description;
    }

    public sealed class CreateResult
    {
        public string ProjectPath;
        public string CompileState;
        public int Errors;
        public int Warnings;
        public List<CompileMessage> Messages = new List<CompileMessage>();
        public List<CreateBlockOutcome> Blocks = new List<CreateBlockOutcome>();
        public int Tags;
        public int TagsFailed;
        public List<TagFailure> TagFailures = new List<TagFailure>();
        public List<TagFailure> TagCommentFailures = new List<TagFailure>();
        public List<BlockRenameOutcome> Renames = new List<BlockRenameOutcome>();
        public List<TechObjectOutcome> TechObjects = new List<TechObjectOutcome>();
        public List<TechParamOutcome> TechParams = new List<TechParamOutcome>();
        public List<ObAttributeOutcome> ObAttributes = new List<ObAttributeOutcome>();
        public List<string> Languages = new List<string>();
        public string Error;
    }

    public sealed class OpennessVersion
    {
        public string Version;
        public string Path;
    }

    public sealed class AttachRefusedException : Exception
    {
        public AttachRefusedException(string message) : base(message) { }
    }

    /// Optional backend capability: create the tag table before the sources.
    public interface ITagBackend
    {
        CreateResult CreateProjectWithTags(
            string dir,
            string name,
            string device,
            List<CreateFileInput> files,
            List<TagInput> tags,
            Action<int, int, string> onProgress,
            List<BlockRename> renames = null,
            List<TechObjectInput> techObjects = null,
            List<ObAttributeInput> obAttributes = null,
            List<TechParamInput> techParams = null);
    }

    public interface ITiaBackend : IDisposable
    {
        List<OpennessVersion> FindOpennessVersions();
        List<string> GetWarnings();
        List<ProcessInfo> ListProcesses();
        void Attach(int pid);
        List<ProgramInfo> ListPrograms();
        List<BlockEntry> ListBlocks(string program);
        List<ExportOutcome> ExportBlocks(string program, List<string> names, string dir, Action<int, int, string> onProgress);
        CreateResult CreateProject(string dir, string name, string device, List<CreateFileInput> files, Action<int, int, string> onProgress, List<BlockRename> renames = null);
        Type TiaType(string fullName);
        Type OptionalTiaType(string fullName);
        IEnumerable<KeyValuePair<object, ProgramInfo>> FindPlcsInProject(object project);
        List<BlockRenameOutcome> RenameBlocks(object plc, List<BlockRename> renames, Action<int, int, string> onProgress);
    }
}
