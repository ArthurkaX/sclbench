//! What s7daemon and `s7com32.exe` say to each other: one JSON object per line, requests on the
//! helper's stdin, replies on its stdout.
//!
//! A request is `{"id":N,"op":"...",...}`; its answer is `{"id":N,"ok":...}` or
//! `{"id":N,"err":"..."}`, with `{"id":N,"progress":{...}}` lines before it while a long command
//! goes. The first command that touches STEP 7 is `open` (the session's project); the helper then
//! takes commands until `quit` or the end of its stdin. Every type of the conversation is here, so
//! the two sides cannot drift apart.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fmt;

/// The conversation's version: `hello` answers it, the client refuses another.
pub const PROTOCOL: u32 = 2;
/// The helper's file name, beside s7daemon.exe.
pub const HELPER_EXE: &str = "s7com32.exe";

/// An S7 program of the project: its name and its parent's (the CPU's; empty when it has none or
/// STEP 7 gives the project itself as the parent), plus its station and CPU from `LogPath` when
/// known (`PLANT\Station\CPU\Program`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Program {
    pub name: String,
    #[serde(default)]
    pub parent: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub station: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cpu: String,
}

/// What `generate` exports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    /// A block's STL source (`GenerateSource`).
    Block,
    /// A source of the Sources folder (`Export`).
    Source,
    /// The program's symbol table as SDF (`SymbolTable.Export`); its `name` is empty.
    Symbols,
}

/// A block, source or symbol table `generate` is asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub program: Program,
    pub kind: ItemKind,
    #[serde(default)]
    pub name: String,
}

/// `SymbolTable.Import`'s flag: which field of a row already in the table gives way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolMode {
    /// 1: a row of the same name takes the file's address, type and comment.
    NameLeading,
    /// 2: a row at the same address takes the file's name.
    AddressLeading,
}

impl SymbolMode {
    /// The flag `SymbolTable.Import` takes. Mode 0 (add every row again) is not offered: it gives
    /// a name or an address a second row.
    pub fn code(self) -> i32 {
        match self {
            SymbolMode::NameLeading => 1,
            SymbolMode::AddressLeading => 2,
        }
    }
}

/// A STEP 7 editor whose windows a command reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Editor {
    /// The SCL editor and compiler, `s7sclapx.exe`.
    Scl,
    /// The LAD/STL/FBD editor, `S7kafapx.exe`.
    Stl,
}

impl Editor {
    pub fn exe(self) -> &'static str {
        match self {
            Editor::Scl => "s7sclapx.exe",
            Editor::Stl => "S7kafapx.exe",
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Editor::Scl => "SCL editor",
            Editor::Stl => "LAD/STL/FBD editor",
        }
    }

    /// The editor `Compile()` opens for a source file: the SCL editor for `.scl`, LAD/STL/FBD for
    /// any other (`.awl`, a block's source too).
    pub fn for_file(file: &str) -> Editor {
        let lower = file.to_ascii_lowercase();
        if lower.ends_with(".scl") {
            Editor::Scl
        } else {
            Editor::Stl
        }
    }
}

/// A source `add_sources` puts into the Sources folder: its name there and the file it is read from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewSource {
    pub name: String,
    pub file: String,
}

/// A request: its number and what it asks.
/// What `Op::Edit` opens in STEP 7's editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditKind {
    Block,
    Source,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    #[serde(flatten)]
    pub op: Op,
}

/// The commands. Folders (`out`) are the run's scratch: the helper creates them, writes its files
/// there (`s7daemon.log`, `compile-output.txt`, the generated texts) and removes nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// Who answers: [`Hello`]. Touches no COM.
    Hello,
    /// The session's project, by its folder among the projects STEP 7 lists for this Windows
    /// user; `add`: put it into the list when it is missing (`Projects.Add`, never a Remove).
    /// Answer: [`Opened`]. Once a project is open, `open` of the same folder answers again and
    /// another folder is refused.
    Open {
        project: String,
        #[serde(default)]
        add: bool,
    },
    /// Any project folder into the user's STEP 7 list (`Projects.Add` when it is missing): the
    /// original a block is copied back from. Answer: [`Listed`].
    ListProject { project: String },
    /// Every block's and source's properties in one pass, no text: [`Meta`].
    Meta,
    /// The texts of `only` (every block, source and symbol table when `None`) into `out`, a
    /// `progress` per item, the failed ones tried again once after 5 s: [`Generated`].
    Generate {
        out: String,
        #[serde(default)]
        only: Option<Vec<Item>>,
    },
    /// One block from an STL source file (cp1252) through the temporary source `s7sync_<block>`,
    /// removed before and after. `precheck`: refused when STEP 7 gives no text of the block
    /// (open in an editor) or the text says `STANDARD`/`KNOW_HOW_PROTECT`. Answer: text.
    WriteBlock {
        program: Program,
        block: String,
        file: String,
        out: String,
        #[serde(default = "yes")]
        precheck: bool,
    },
    /// The source `name` replaced from `file` and compiled; it stays in Sources. Answer: text.
    WriteSource {
        program: Program,
        name: String,
        file: String,
        out: String,
    },
    /// Sources removed by their exact names (one absent: nothing to do): [`Vec<Outcome>`].
    RemoveSources {
        program: Program,
        names: Vec<String>,
    },
    /// `SymbolTable.Import(file, mode)`; STEP 7's import log copied to `out\sym_imp.txt` and the
    /// Notepad it opens on it closed: [`SymbolsImported`].
    ImportSymbols {
        program: Program,
        file: String,
        mode: SymbolMode,
        out: String,
    },
    /// Blocks copied, in the order given, from the project `from` (only read; the Standard
    /// Library, `S7libs\stdlib30`, when `None`) into the program, each over its block of that
    /// name, which goes first (a copy over a block asks in a dialog). `from_program`: the program
    /// there (default: the one named like the target's, else the only one with blocks; any for
    /// the Standard Library). Answer: [`Vec<Outcome>`].
    CopyBlocks {
        program: Program,
        blocks: Vec<String>,
        #[serde(default)]
        from: Option<String>,
        #[serde(default)]
        from_program: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from_station: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from_cpu: Option<String>,
    },
    /// Sources added to the Sources folder (`Sources.Add`), one of the same name removed first;
    /// nothing compiled: [`Vec<Outcome>`].
    AddSources {
        program: Program,
        sources: Vec<NewSource>,
    },
    /// Sources of the Sources folder compiled in the order given, each with its result and its
    /// own error pane; the blocks folder read after: [`Compiled`].
    CompileSources {
        program: Program,
        names: Vec<String>,
        out: String,
    },
    /// Blocks removed (one absent: nothing to do): [`Vec<Outcome>`].
    RemoveBlocks {
        program: Program,
        names: Vec<String>,
    },
    /// `GenerateSource` of each block into `out\<block>.awl`; an `E_FAIL` is the block's result,
    /// not the command's: [`Vec<GeneratedBlock>`].
    GenerateBlocks {
        program: Program,
        blocks: Vec<String>,
        out: String,
    },
    /// The names in the program's Blocks folder: [`Vec<String>`].
    ListBlocks { program: Program },
    /// Removes every source whose name starts with `s7sync_` from every program's Sources
    /// folder (leftovers of a crashed write); answer: [`Vec<Outcome>`].
    CleanTempSources,
    /// Properties of blocks (all when `None`), from COM: [`Vec<BlockInfo>`]. Type, language and
    /// whether the block has its declarations read faster from the project's files (s7daemon's
    /// `step7_com::block_facts`).
    BlockInfo {
        program: Program,
        #[serde(default)]
        blocks: Option<Vec<String>>,
    },
    /// Every window of the editor's processes with the text of its panes, edits and lists (what
    /// `EditorText` dumps): the errors of a compile that opened no window of its own. Text.
    EditorText { editor: Editor },
    /// The editors of this session stopped by PID, as `ops::import_build`'s `stop_editors`: the
    /// LAD/STL/FBD editor and its loader helper, with `all` the SCL editor too; the LAD/STL/FBD
    /// editor's window state cleared from the registry. Only for a write into a copy that checked
    /// no editor of the user runs. Answer: one line per process.
    StopEditors {
        #[serde(default)]
        all: bool,
    },
    /// Resolves a program by `(station, cpu, name)` against `LogPath` in the open project
    /// (`project` is `None`) or in another project (`project` is `Some`), without writing.
    ResolveProgram {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
        program: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        station: String,
        cpu: String,
    },
    /// Opens a block or source in STEP 7's editor (`S7Block.Edit()` / `S7Source.Edit()`).
    Edit {
        program: Program,
        name: String,
        kind: EditKind,
    },
    /// Stops every PLCSIM process (`s7wsvapx.exe`) of this Windows session by PID; answer:
    /// [`PlcsimStopped`]. No other process is touched.
    PlcsimStop,
    /// Creates `S7wspsmx.S7ProSim` and starts PLCSIM (`StartPLCSim("")`); answer: `started`.
    PlcsimStart,
    /// Connects the S7ProSim object to PLCSIM (`Connect`) and reads its state; answer:
    /// [`PlcsimState`].
    PlcsimConnect,
    /// `SetState(state)` on the PLCSIM object; refused unless the target is PLCSIM.
    PlcsimSetState { state: String },
    /// `GetState()` on the PLCSIM object; answer: [`PlcsimState`].
    PlcsimGetState,
    /// `SetScanMode(mode)`, then `GetScanMode()`; answer: [`PlcsimScanMode`].
    PlcsimSetScanMode { mode: i32 },
    /// Picks `index` in every ComboBox of PLCSIM's main window and posts `CBN_SELCHANGE`;
    /// answer: [`PlcsimCombo`].
    PlcsimCombo { index: i32 },
    /// Starts a fresh `Simatic.Simatic` server for the smoke test.
    PlcsimSimatic,
    /// Opens the project for the smoke test (`Projects.Add` when missing); answer: its name.
    PlcsimOpenProject { project: String },
    /// Chooses the program of the opened project (`program_path` exact LogPath, else the one
    /// with the most blocks) and reads its blocks; answer: [`PlcsimProgram`].
    PlcsimPickProgram { program_path: String },
    /// Copies the picked program's blocks into the first program of the template project,
    /// after removing its code blocks; answer: [`PlcsimTemplate`].
    PlcsimTemplate { template: String },
    /// Recreates the `Simatic.Simatic` server and reopens the online project and program after
    /// a connection error, leaving PLCSIM as it is.
    PlcsimReopen,
    /// Closes and releases the `Simatic.Simatic` server: the step's note (`closed`, or why not).
    PlcsimClose,
    /// The online program's module name (`Program.Module.Name`); answer: [`PlcsimModule`].
    PlcsimModule,
    /// The online program's `ModuleState`; answer: [`PlcsimModuleState`].
    PlcsimModuleState,
    /// The online program's `OnlineBlocks` names; answer: [`PlcsimNames`].
    PlcsimOnlineBlocks,
    /// Downloads every non-code item of the program's Blocks folder (`Download(1)`) — the
    /// program's system data; answer: [`PlcsimCount`].
    PlcsimSysData,
    /// The OB, FC, FB and DB names of the online program, in STEP 7's order; answer:
    /// [`PlcsimNames`].
    PlcsimBlockNames,
    /// `Download(1)` of one block of the online program; refused unless the target is PLCSIM.
    PlcsimDownload { block: String },
    /// Reads a CPU's diagnostic buffer into `out` (`IS7Module6::GetOnlineDiagBuffer`, vtable
    /// slot 69 after slot 7 checks the module's name): the standalone `plcsim-diag`; answer:
    /// [`PlcsimDiag`].
    PlcsimDiag {
        project: String,
        #[serde(default)]
        program_path: String,
        out: String,
    },
    /// The CPU's blocks beside the offline project's, read-only: the list `online compare`
    /// reads, with STEP 7's own compare of each block on both sides unless `no_compare`.
    /// `program`: the S7 program to read (by default the one with the most blocks).
    OnlineList {
        #[serde(default)]
        program: Option<Program>,
        #[serde(default)]
        no_compare: bool,
        /// Only these blocks (names, case ignored): the single-block recheck after a take.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        only: Option<Vec<String>>,
    },
    /// `Upload(1)` of the chosen blocks from the CPU into the copy project `into`: reads the
    /// CPU, writes only the copy (never the opened project). The copy is opened beside it in
    /// the same STEP 7 session (`Projects.Add` when not listed, never a Remove).
    OnlineUpload {
        #[serde(default)]
        program: Option<Program>,
        blocks: Vec<String>,
        into: String,
    },
    /// The end: answered, then the helper exits.
    Quit,
}

fn yes() -> bool {
    true
}

impl Op {
    /// The command's name on the wire.
    pub fn name(&self) -> &'static str {
        match self {
            Op::Hello => "hello",
            Op::Open { .. } => "open",
            Op::ListProject { .. } => "list_project",
            Op::Meta => "meta",
            Op::Generate { .. } => "generate",
            Op::WriteBlock { .. } => "write_block",
            Op::WriteSource { .. } => "write_source",
            Op::RemoveSources { .. } => "remove_sources",
            Op::ImportSymbols { .. } => "import_symbols",
            Op::CopyBlocks { .. } => "copy_blocks",
            Op::AddSources { .. } => "add_sources",
            Op::CompileSources { .. } => "compile_sources",
            Op::RemoveBlocks { .. } => "remove_blocks",
            Op::GenerateBlocks { .. } => "generate_blocks",
            Op::ListBlocks { .. } => "list_blocks",
            Op::CleanTempSources => "clean_temp_sources",
            Op::BlockInfo { .. } => "block_info",
            Op::EditorText { .. } => "editor_text",
            Op::StopEditors { .. } => "stop_editors",
            Op::ResolveProgram { .. } => "resolve_program",
            Op::Edit { .. } => "edit",
            Op::PlcsimStop => "plcsim_stop",
            Op::PlcsimStart => "plcsim_start",
            Op::PlcsimConnect => "plcsim_connect",
            Op::PlcsimSetState { .. } => "plcsim_set_state",
            Op::PlcsimGetState => "plcsim_get_state",
            Op::PlcsimSetScanMode { .. } => "plcsim_set_scan_mode",
            Op::PlcsimCombo { .. } => "plcsim_combo",
            Op::PlcsimSimatic => "plcsim_simatic",
            Op::PlcsimOpenProject { .. } => "plcsim_open_project",
            Op::PlcsimPickProgram { .. } => "plcsim_pick_program",
            Op::PlcsimTemplate { .. } => "plcsim_template",
            Op::PlcsimReopen => "plcsim_reopen",
            Op::PlcsimClose => "plcsim_close",
            Op::PlcsimModule => "plcsim_module",
            Op::PlcsimModuleState => "plcsim_module_state",
            Op::PlcsimOnlineBlocks => "plcsim_online_blocks",
            Op::PlcsimSysData => "plcsim_sys_data",
            Op::PlcsimBlockNames => "plcsim_block_names",
            Op::PlcsimDownload { .. } => "plcsim_download",
            Op::PlcsimDiag { .. } => "plcsim_diag",
            Op::OnlineList { .. } => "online_list",
            Op::OnlineUpload { .. } => "online_upload",
            Op::Quit => "quit",
        }
    }
}

/// A reply line: the request's number and what it says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    pub id: u64,
    #[serde(flatten)]
    pub body: Body,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Body {
    /// The answer; its shape is the command's (the types below).
    Ok(serde_json::Value),
    /// The command failed or was refused: why, in words for the report.
    Err(String),
    /// Still going: how far.
    Progress(Progress),
}

/// What a long command has done so far.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    pub phase: Phase,
    pub done: usize,
    pub total: usize,
    /// The item just done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Generate,
    Compile,
    Copy,
    Template,
    Download,
    Remove,
}

impl Phase {
    /// The phase's name in the protocol and in progress lines.
    pub fn name(self) -> &'static str {
        match self {
            Phase::Generate => "generate",
            Phase::Compile => "compile",
            Phase::Copy => "copy",
            Phase::Template => "template",
            Phase::Download => "download",
            Phase::Remove => "remove",
        }
    }
}

/// The answer to `hello`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub protocol: u32,
    pub version: String,
    /// 32 for the real helper: STEP 7's COM servers are 32-bit.
    pub pointer_bits: u32,
    /// The Windows version the process sees: `6.2` without a manifest, as STEP 7's own programs
    /// do (then SIMATIC Manager shows a change at once, com-probe-1210.md E6).
    pub os: String,
}

/// The answer to `open`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opened {
    pub name: String,
    pub path: String,
    /// Every S7 program, in STEP 7's order.
    pub programs: Vec<Program>,
    /// `Projects.Add` put it into the list now.
    pub added: bool,
}

/// The answer to `list_project`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    pub name: String,
    pub path: String,
    pub added: bool,
}

/// One side's properties of a block as the online listing shows them: the code's
/// "Last modified" as `YYYY-MM-DD HH:MM:SS` (empty when STEP 7 gives none), the work
/// memory size in bytes, and the block's language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineProps {
    #[serde(default)]
    pub modified: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<i64>,
    #[serde(default)]
    pub language: String,
}

/// STEP 7's `CompareOnlineOfflineEx` answer for one block on both sides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnlineCompare {
    Code(i32),
    Error(String),
}

/// One row of an online listing: a block of either side, its CPU and offline properties, and
/// STEP 7's own compare when it ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineRow {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu: Option<OnlineProps>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offline: Option<OnlineProps>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step7: Option<OnlineCompare>,
}

/// The answer to `plcsim_stop`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlcsimStopped {
    pub count: usize,
}

/// The answer to `plcsim_connect` and `plcsim_get_state`: PLCSIM's mode text (`STOP`, `RUN_P`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlcsimState {
    #[serde(default)]
    pub state: String,
}

/// The answer to `plcsim_set_scan_mode`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlcsimScanMode {
    pub mode: i64,
}

/// One ComboBox of PLCSIM's main window, as the combo script listed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlcsimCombo {
    pub lines: Vec<String>,
    /// The selected item's text per ComboBox that had one (the target interface).
    #[serde(default)]
    pub picked: Vec<String>,
}

/// The answer to `plcsim_pick_program`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlcsimProgram {
    pub log_path: String,
    pub blocks: usize,
}

/// The answer to `plcsim_template`: the template program and what the copy did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlcsimTemplate {
    pub program: String,
    pub copied: usize,
    pub failed: usize,
    pub now: usize,
    #[serde(default)]
    pub failures: Vec<String>,
}

/// The answer to `plcsim_module`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlcsimModule {
    pub name: String,
}

/// The answer to `plcsim_module_state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlcsimModuleState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<i64>,
}

/// The answer to `plcsim_online_blocks` and `plcsim_block_names`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlcsimNames {
    pub names: Vec<String>,
}

/// The answer to `plcsim_sys_data`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlcsimCount {
    pub count: usize,
}

/// The answer to `plcsim_diag`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlcsimDiag {
    pub program: String,
    pub module: String,
    /// `ret N`, as the diag script printed it.
    pub result: String,
    pub events: usize,
    pub out: String,
}

/// The answer to `online_list`: the CPU's blocks beside the offline project's, as STEP 7's
/// COM interface shows them. Read-only for the CPU; the helper never writes to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineList {
    pub project: String,
    pub program: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module_state: Option<i64>,
    pub rows: Vec<OnlineRow>,
    /// How many blocks STEP 7 compared (on both sides, when the compare ran).
    pub compared: usize,
}

/// The answer to `online_upload`: what was read from the CPU into the scratch project, per
/// block asked for. `Upload(1)` reads the CPU and writes only into the copy (`into`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineUpload {
    pub project: String,
    pub program: String,
    pub into: String,
    pub blocks: Vec<Outcome>,
}

/// The answer to `meta`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meta {
    pub programs: Vec<Program>,
    pub blocks: Vec<BlockMeta>,
    pub sources: Vec<SourceMeta>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockMeta {
    /// Index into [`Meta::programs`].
    pub program: usize,
    pub name: String,
    pub symbol: String,
    pub language: String,
    /// -1 when STEP 7 gives none.
    pub size: i64,
    /// `Modified`, the OLE DATE's 64 bits as 16 hex digits (exact, for comparing).
    pub modified: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceMeta {
    pub program: usize,
    pub name: String,
    /// `scl`, `awl`, or empty when neither the type nor the file path says.
    pub ext: String,
    pub concrete_type: i64,
    pub size: i64,
    pub modified: String,
}

/// A command's result for one of its items: the file written or the note, or why not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Done {
    Ok(String),
    Error(String),
}

impl Done {
    pub fn result(&self) -> Result<&str, &str> {
        match self {
            Done::Ok(s) => Ok(s),
            Done::Error(e) => Err(e),
        }
    }
}

/// One item of a batch command: its name and its result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub name: String,
    #[serde(flatten)]
    pub done: Done,
}

/// The answer to `generate`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Generated {
    pub programs: Vec<Program>,
    pub blocks: Vec<GenBlock>,
    pub sources: Vec<GenSource>,
    pub symbols: Vec<GenSymbols>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenBlock {
    /// Index into [`Generated::programs`].
    pub program: usize,
    pub name: String,
    pub symbol: String,
    /// The file written, or why none.
    #[serde(flatten)]
    pub done: Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenSource {
    pub program: usize,
    pub name: String,
    /// `scl` or `awl`.
    pub ext: String,
    #[serde(flatten)]
    pub done: Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenSymbols {
    pub program: usize,
    #[serde(flatten)]
    pub done: Done,
}

/// The answer to `import_symbols`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolsImported {
    pub mode: SymbolMode,
    /// What `Import` returned (the count of new rows), -1 when nothing.
    pub returned: i64,
    /// The import log's counts line (`Error: 0, Warning(s): 0, Conflict(s): 0`), or what became
    /// of the log.
    pub summary: String,
}

/// One source of `compile_sources`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceCompiled {
    pub name: String,
    #[serde(flatten)]
    pub done: Done,
    /// The error pane of the editor window holding this source, when one opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane: Option<String>,
    /// Why the error pane could not be read, when it could not (the compile still went on).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane_error: Option<String>,
}

/// The answer to `compile_sources`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Compiled {
    pub sources: Vec<SourceCompiled>,
    /// The program's blocks after the last compile: a source that compiled without writing its
    /// block shows here.
    pub blocks: Vec<String>,
}

/// One block of `generate_blocks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedBlock {
    pub name: String,
    #[serde(flatten)]
    pub done: Done,
    /// `KnowHowProtection`, when STEP 7 gives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub know_how: Option<bool>,
}

/// One block of `block_info`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockInfo {
    pub name: String,
    pub symbol: String,
    pub language: String,
    pub size: i64,
    pub modified: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub know_how: Option<bool>,
}

/// A line that is no message of this protocol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Garbled {
    pub line: String,
    pub why: String,
}

impl fmt::Display for Garbled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut line: String = self.line.chars().take(200).collect();
        if line.len() < self.line.len() {
            line.push('…');
        }
        write!(f, "not a protocol line ({}): {line:?}", self.why)
    }
}

impl std::error::Error for Garbled {}

fn decode<T: DeserializeOwned>(line: &str) -> Result<T, Garbled> {
    serde_json::from_str(line.trim_end_matches(['\r', '\n'])).map_err(|e| Garbled {
        line: line.to_string(),
        why: e.to_string(),
    })
}

fn encode<T: Serialize>(value: &T) -> String {
    // serializing these types cannot fail: no maps with non-string keys, no foreign Serialize impls
    serde_json::to_string(value).unwrap_or_else(|e| format!("{{\"err\":\"unencodable: {e}\"}}"))
}

impl Request {
    /// One line, without its newline (JSON escapes every newline inside a string).
    pub fn encode(&self) -> String {
        encode(self)
    }

    pub fn decode(line: &str) -> Result<Request, Garbled> {
        decode(line)
    }

    /// The `id` of a line that is no request, so the error can still name it (0 when none).
    pub fn id_of(line: &str) -> u64 {
        serde_json::from_str::<serde_json::Value>(line)
            .ok()
            .and_then(|v| v.get("id")?.as_u64())
            .unwrap_or(0)
    }
}

impl Reply {
    pub fn ok<T: Serialize>(id: u64, answer: &T) -> Reply {
        Reply {
            id,
            body: Body::Ok(serde_json::to_value(answer).unwrap_or_default()),
        }
    }

    pub fn err(id: u64, why: impl Into<String>) -> Reply {
        Reply {
            id,
            body: Body::Err(why.into()),
        }
    }

    pub fn progress(id: u64, progress: Progress) -> Reply {
        Reply {
            id,
            body: Body::Progress(progress),
        }
    }

    pub fn encode(&self) -> String {
        encode(self)
    }

    pub fn decode(line: &str) -> Result<Reply, Garbled> {
        decode(line)
    }
}

/// An `ok` answer read as the command's type.
pub fn answer<T: DeserializeOwned>(value: serde_json::Value) -> Result<T, Garbled> {
    serde_json::from_value(value.clone()).map_err(|e| Garbled {
        line: value.to_string(),
        why: e.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plc() -> Program {
        Program {
            name: "S7 Program(1)".into(),
            parent: "CPU 315-2 DP".into(),
            station: String::new(),
            cpu: String::new(),
        }
    }

    /// Each command as it goes on the wire, and back.
    #[test]
    fn requests_on_the_wire() {
        let table: Vec<(Op, &str)> = vec![
            (Op::Hello, r#"{"id":1,"op":"hello"}"#),
            (
                Op::Open {
                    project: r"D:\S7\plant".into(),
                    add: false,
                },
                r#"{"id":1,"op":"open","project":"D:\\S7\\plant","add":false}"#,
            ),
            (
                Op::ListProject {
                    project: r"D:\S7\orig".into(),
                },
                r#"{"id":1,"op":"list_project","project":"D:\\S7\\orig"}"#,
            ),
            (Op::Meta, r#"{"id":1,"op":"meta"}"#),
            (
                Op::Generate {
                    out: r"C:\t\gen".into(),
                    only: Some(vec![
                        Item {
                            program: plc(),
                            kind: ItemKind::Block,
                            name: "FC5".into(),
                        },
                        Item {
                            program: plc(),
                            kind: ItemKind::Symbols,
                            name: String::new(),
                        },
                    ]),
                },
                r#"{"id":1,"op":"generate","out":"C:\\t\\gen","only":[{"program":{"name":"S7 Program(1)","parent":"CPU 315-2 DP"},"kind":"block","name":"FC5"},{"program":{"name":"S7 Program(1)","parent":"CPU 315-2 DP"},"kind":"symbols","name":""}]}"#,
            ),
            (
                Op::WriteBlock {
                    program: plc(),
                    block: "FC5".into(),
                    file: r"C:\t\fc5.awl".into(),
                    out: r"C:\t\w".into(),
                    precheck: false,
                },
                r#"{"id":1,"op":"write_block","program":{"name":"S7 Program(1)","parent":"CPU 315-2 DP"},"block":"FC5","file":"C:\\t\\fc5.awl","out":"C:\\t\\w","precheck":false}"#,
            ),
            (
                Op::ImportSymbols {
                    program: plc(),
                    file: "s.sdf".into(),
                    mode: SymbolMode::AddressLeading,
                    out: "o".into(),
                },
                r#"{"id":1,"op":"import_symbols","program":{"name":"S7 Program(1)","parent":"CPU 315-2 DP"},"file":"s.sdf","mode":"address_leading","out":"o"}"#,
            ),
            (
                Op::CopyBlocks {
                    program: plc(),
                    blocks: vec!["SFC20".into(), "FB4".into()],
                    from: None,
                    from_program: None,
                    from_station: None,
                    from_cpu: None,
                },
                r#"{"id":1,"op":"copy_blocks","program":{"name":"S7 Program(1)","parent":"CPU 315-2 DP"},"blocks":["SFC20","FB4"],"from":null,"from_program":null}"#,
            ),
            (
                Op::AddSources {
                    program: plc(),
                    sources: vec![NewSource {
                        name: "batch001".into(),
                        file: "b.scl".into(),
                    }],
                },
                r#"{"id":1,"op":"add_sources","program":{"name":"S7 Program(1)","parent":"CPU 315-2 DP"},"sources":[{"name":"batch001","file":"b.scl"}]}"#,
            ),
            (
                Op::EditorText {
                    editor: Editor::Scl,
                },
                r#"{"id":1,"op":"editor_text","editor":"scl"}"#,
            ),
            (
                Op::StopEditors { all: true },
                r#"{"id":1,"op":"stop_editors","all":true}"#,
            ),
            (
                Op::Edit {
                    program: Program {
                        name: "S7 Program(1)".into(),
                        parent: "CPU 315-2 DP".into(),
                        station: String::new(),
                        cpu: String::new(),
                    },
                    name: "FC5".into(),
                    kind: EditKind::Block,
                },
                r#"{"id":1,"op":"edit","program":{"name":"S7 Program(1)","parent":"CPU 315-2 DP"},"name":"FC5","kind":"block"}"#,
            ),
            (
                Op::PlcsimSetState {
                    state: "RUN_P".into(),
                },
                r#"{"id":1,"op":"plcsim_set_state","state":"RUN_P"}"#,
            ),
            (
                Op::PlcsimCombo { index: 1 },
                r#"{"id":1,"op":"plcsim_combo","index":1}"#,
            ),
            (
                Op::PlcsimTemplate {
                    template: r"C:\t".into(),
                },
                r#"{"id":1,"op":"plcsim_template","template":"C:\\t"}"#,
            ),
            (
                Op::PlcsimDownload {
                    block: "OB1".into(),
                },
                r#"{"id":1,"op":"plcsim_download","block":"OB1"}"#,
            ),
            (
                Op::PlcsimDiag {
                    project: "P".into(),
                    program_path: String::new(),
                    out: "d.txt".into(),
                },
                r#"{"id":1,"op":"plcsim_diag","project":"P","program_path":"","out":"d.txt"}"#,
            ),
            (
                Op::OnlineList {
                    program: None,
                    no_compare: true,
                    only: None,
                },
                r#"{"id":1,"op":"online_list","program":null,"no_compare":true}"#,
            ),
            (
                Op::OnlineList {
                    program: None,
                    no_compare: false,
                    only: Some(vec!["FC1".into(), "DB5".into()]),
                },
                r#"{"id":1,"op":"online_list","program":null,"no_compare":false,"only":["FC1","DB5"]}"#,
            ),
            (
                Op::OnlineUpload {
                    program: Some(plc()),
                    blocks: vec!["FC12".into(), "DB3".into()],
                    into: r"C:\scratch".into(),
                },
                r#"{"id":1,"op":"online_upload","program":{"name":"S7 Program(1)","parent":"CPU 315-2 DP"},"blocks":["FC12","DB3"],"into":"C:\\scratch"}"#,
            ),
            (
                Op::CleanTempSources,
                r#"{"id":1,"op":"clean_temp_sources"}"#,
            ),
            (Op::Quit, r#"{"id":1,"op":"quit"}"#),
        ];
        for (op, wire) in table {
            let name = op.name();
            let req = Request { id: 1, op };
            assert_eq!(req.encode(), wire, "{name}");
            assert_eq!(Request::decode(wire).unwrap(), req, "{name}");
            assert_eq!(
                wire.split("\"op\":").nth(1).unwrap().split('"').nth(1),
                Some(name)
            );
        }
    }

    /// What a hand-written or older line may leave out.
    #[test]
    fn defaults() {
        let table: Vec<(&str, Op)> = vec![
            (
                r#"{"id":4,"op":"open","project":"P"}"#,
                Op::Open {
                    project: "P".into(),
                    add: false,
                },
            ),
            (
                r#"{"op":"write_block","id":4,"program":{"name":"P1"},"block":"FB1","file":"f","out":"o"}"#,
                Op::WriteBlock {
                    program: Program {
                        name: "P1".into(),
                        parent: String::new(),
                        station: String::new(),
                        cpu: String::new(),
                    },
                    block: "FB1".into(),
                    file: "f".into(),
                    out: "o".into(),
                    precheck: true,
                },
            ),
            (
                r#"{"id":4,"op":"generate","out":"o"}"#,
                Op::Generate {
                    out: "o".into(),
                    only: None,
                },
            ),
            (
                r#"{"id":4,"op":"stop_editors"}"#,
                Op::StopEditors { all: false },
            ),
        ];
        for (wire, op) in table {
            assert_eq!(
                Request::decode(wire).unwrap(),
                Request { id: 4, op },
                "{wire}"
            );
        }
    }

    #[test]
    fn replies_on_the_wire() {
        let table: Vec<(Reply, &str)> = vec![
            (
                Reply::ok(7, &"FC5 compiled (to be verified)"),
                r#"{"id":7,"ok":"FC5 compiled (to be verified)"}"#,
            ),
            (
                Reply::err(7, "the project has no S7 program P1 under CPU1"),
                r#"{"id":7,"err":"the project has no S7 program P1 under CPU1"}"#,
            ),
            (
                Reply::progress(
                    7,
                    Progress {
                        phase: Phase::Generate,
                        done: 3,
                        total: 10,
                        item: Some("FC5".into()),
                    },
                ),
                r#"{"id":7,"progress":{"phase":"generate","done":3,"total":10,"item":"FC5"}}"#,
            ),
            (
                Reply::ok(
                    7,
                    &vec![
                        Outcome {
                            name: "FB4".into(),
                            done: Done::Ok("copied from the Standard Library".into()),
                        },
                        Outcome {
                            name: "FB9".into(),
                            done: Done::Error("FB9 is not in the Standard Library".into()),
                        },
                    ],
                ),
                r#"{"id":7,"ok":[{"name":"FB4","ok":"copied from the Standard Library"},{"name":"FB9","error":"FB9 is not in the Standard Library"}]}"#,
            ),
        ];
        // as values: the keys' order is serde_json's (`preserve_order`, which another crate of the
        // workspace may switch on)
        let value = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
        for (reply, wire) in table {
            assert_eq!(value(&reply.encode()), value(wire), "{wire}");
            assert_eq!(Reply::decode(wire).unwrap(), reply);
        }
    }

    #[test]
    fn answers_read_as_their_types() {
        let wire = r#"{"id":2,"ok":{"programs":[{"name":"P1","parent":""}],"blocks":[{"program":0,"name":"FC5","symbol":"Motor","ok":"C:\\g\\0-FC5.awl"},{"program":0,"name":"OB80","symbol":"","error":"GenerateSource failed: 0x80004005 (E_FAIL)"}],"sources":[],"symbols":[{"program":0,"ok":"C:\\g\\0-symbols.sdf"}]}}"#;
        let Body::Ok(v) = Reply::decode(wire).unwrap().body else {
            panic!("not ok")
        };
        let g: Generated = answer(v).unwrap();
        assert_eq!(g.blocks[0].done.result(), Ok(r"C:\g\0-FC5.awl"));
        assert_eq!(
            g.blocks[1].done.result(),
            Err("GenerateSource failed: 0x80004005 (E_FAIL)")
        );
        assert_eq!(g.symbols[0].done, Done::Ok(r"C:\g\0-symbols.sdf".into()));
        let c = Compiled {
            sources: vec![SourceCompiled {
                name: "batch001".into(),
                done: Done::Error("Compile failed: 0x80004005 (E_FAIL)".into()),
                pane: Some("Translate: x\\batch001\nE: L 00012 C 00003: Invalid".into()),
                pane_error: None,
            }],
            blocks: vec!["FC5".into()],
        };
        let back: Compiled = answer(serde_json::to_value(&c).unwrap()).unwrap();
        assert_eq!(back, c);
        assert!(answer::<Opened>(serde_json::json!({"name": 1})).is_err());
    }

    #[test]
    fn garbled_lines() {
        let table = [
            "",
            "hello",
            r#"{"id":1}"#,
            r#"{"id":1,"op":"fly"}"#,
            r#"{"id":"x","op":"hello"}"#,
            r#"{"id":1,"op":"open"}"#,
        ];
        for line in table {
            let e = Request::decode(line).unwrap_err();
            assert!(
                e.to_string().starts_with("not a protocol line ("),
                "{line}: {e}"
            );
        }
        assert_eq!(Request::id_of(r#"{"id":9,"op":"fly"}"#), 9);
        assert_eq!(Request::id_of("nonsense"), 0);
        assert!(Reply::decode(r#"{"id":1,"maybe":2}"#).is_err());
        let long = "x".repeat(500);
        assert!(
            Request::decode(&long)
                .unwrap_err()
                .to_string()
                .ends_with("…\"")
        );
    }

    #[test]
    fn a_newline_inside_stays_inside_the_line() {
        let r = Reply::err(3, "line one\r\nline two");
        assert!(!r.encode().contains('\n'));
        assert_eq!(Reply::decode(&r.encode()).unwrap(), r);
    }

    #[test]
    fn editors_by_file() {
        assert_eq!(Editor::for_file(r"C:\b\batch001.SCL"), Editor::Scl);
        assert_eq!(Editor::for_file(r"C:\b\fc5.awl"), Editor::Stl);
        assert_eq!(Editor::for_file(""), Editor::Stl);
        assert_eq!(SymbolMode::NameLeading.code(), 1);
        assert_eq!(SymbolMode::AddressLeading.code(), 2);
    }
}
